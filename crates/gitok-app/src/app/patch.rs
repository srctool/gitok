use super::{Gitok, queue::Action};
use crate::{
    components::{button, choice_with_id, primary_button},
    i18n::{controls, patch as text},
};
use gitok_core::{
    Area, Change,
    patch::{Patch, Review},
};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    PathPromptOptions, Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity,
    Window,
    component::{WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div,
};
use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

enum Preview {
    Export(Arc<Patch>),
    Import(PathBuf, Arc<Review>),
}

pub(super) struct Panel {
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
    repo: PathBuf,
    id: Option<DialogId>,
    files: [Vec<Change>; 2],
    side: usize,
    selection: BTreeSet<usize>,
    preview: Option<Preview>,
    task: Option<Task<()>>,
    message: Option<String>,
}

impl Gitok {
    pub(super) fn patch(&self, w: &mut Window, cx: &mut Context<Self>) -> Option<Entity<Panel>> {
        if w.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let status = self.selected_repo()?.status()?;
        let files = [status.unstaged.clone(), status.staged.clone()];
        let side = usize::from(files[0].is_empty() && !files[1].is_empty());
        let owner = cx.weak_entity();
        let panel = cx.new(|_| Panel {
            repo,
            owner,
            session: self.project.session.clone(),
            id: None,
            files,
            side,
            selection: BTreeSet::new(),
            preview: None,
            task: None,
            message: None,
        });
        let content = panel.clone();
        let id = w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .centered()
                .width(w.viewport_size().width * 0.8)
                .child(content.clone())
        });
        panel.update(cx, |p, _| p.id = Some(id));
        Some(panel)
    }
}

impl Panel {
    #[cfg(not(feature = "production"))]
    pub(super) fn sample(&self, path: &std::path::Path) -> Option<bool> {
        if self.task.is_some() {
            return None;
        }
        Some(match &self.preview {
            Some(Preview::Import(_, plan)) => plan.conflict().is_none(),
            Some(Preview::Export(patch)) => patch.save(path).is_ok(),
            None => false,
        })
    }

    pub(super) fn toggle(&mut self, i: usize, cx: &mut Context<Self>) {
        if !self.selection.insert(i) {
            self.selection.remove(&i);
        }
        self.message = None;
        cx.notify();
    }
    pub(super) fn preview(&mut self, file: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.task.is_some() || (file.is_none() && self.selection.is_empty()) {
            return;
        }
        let repo = self.repo.clone();
        let area = [Area::Unstaged, Area::Staged][self.side];
        let changes = self
            .selection
            .iter()
            .map(|&i| self.files[self.side][i].clone())
            .collect::<Vec<_>>();
        self.message = None;
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    match file {
                        Some(path) => Patch::read(&path)
                            .and_then(|patch| patch.review(&repo))
                            .map(|r| Preview::Import(path, Arc::new(r))),
                        None => Patch::export(&repo, area, &changes)
                            .map(|p| Preview::Export(Arc::new(p))),
                    }
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.task = None;
                match result {
                    Ok(view) => v.preview = Some(view),
                    Err(e) => v.message = Some(e.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn pick(&mut self, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(text::IMPORT.into()),
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = picker.await;
            let _ = this.update(cx, |v, cx| {
                v.task = None;
                match result {
                    Ok(Ok(Some(mut paths))) => {
                        if let Some(path) = paths.pop() {
                            v.preview(Some(path), cx)
                        }
                    }
                    Ok(Err(e)) => v.message = Some(e.to_string()),
                    _ => {}
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(Preview::Export(patch)) = &self.preview else {
            return;
        };
        let patch = patch.clone();
        let home = std::env::home_dir().unwrap_or_else(std::env::temp_dir);
        let picker = cx.prompt_for_new_path(&home, Some("changes.patch"));
        self.task = Some(cx.spawn(async move |this, cx| {
            let message = match picker.await {
                Ok(Ok(Some(path))) => Some(
                    match cx.background_spawn(async move { patch.save(&path) }).await {
                        Ok(()) => text::SAVED.into(),
                        Err(e) => e.to_string(),
                    },
                ),
                Ok(Err(e)) => Some(e.to_string()),
                _ => None,
            };
            let _ = this.update(cx, |v, cx| {
                v.task = None;
                v.message = message;
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub(super) fn apply(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Preview::Import(_, review)) = &self.preview else {
            return;
        };
        if review.conflict().is_some() || self.task.is_some() {
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let app = owner.read(cx);
        if app.navigation.repo() != Some(&self.repo)
            || !Arc::ptr_eq(&app.project.session, &self.session)
        {
            self.message = Some(text::MOVED.into());
            cx.notify();
            return;
        }
        let Some(id) = self.id.take() else {
            return;
        };
        w.close_dialog_by_id(id, cx);
        owner.update(cx, |app, cx| {
            app.act(self.repo.clone(), Action::ApplyPatch(review.clone()), w, cx)
        });
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .gap_2()
            .text_sm()
            .child(self.repo.display().to_string())
            .children(self.message.clone());
        if self.task.is_some() {
            return body.child(controls::LOADING);
        }
        let mut list = v_flex()
            .id("patch-list")
            .gap_1()
            .max_h(w.viewport_size().height * 0.42)
            .overflow_y_scroll();
        if let Some(preview) = &self.preview {
            let mut actions = h_flex().flex_wrap().gap_2().child(
                button("back", controls::BACK, true, cx).on_click(cx.listener(|v, _, _, cx| {
                    v.preview = None;
                    v.message = None;
                    cx.notify();
                })),
            );
            let patch = match preview {
                Preview::Export(patch) => {
                    actions = actions.child(
                        primary_button("save", text::SAVE, true, cx)
                            .on_click(cx.listener(|v, _, _, cx| v.save(cx))),
                    );
                    patch.as_ref()
                }
                Preview::Import(path, review) => {
                    body = body.child(path.display().to_string());
                    if let Some(reason) = review.conflict() {
                        body = body.child(text::BLOCKED);
                        list = list.child(reason.to_owned());
                    } else {
                        body = body.child(text::CLEAN);
                        actions = actions.child(
                            primary_button("apply", text::APPLY, true, cx)
                                .on_click(cx.listener(|v, _, w, cx| v.apply(w, cx))),
                        );
                    }
                    list = list.child(review.summary().to_owned());
                    review.patch()
                }
            };
            let bytes = patch.bytes();
            let n = bytes.len().min(16384);
            let snippet = String::from_utf8_lossy(&bytes[..n]);
            body = body.child(text::size(bytes.len()));
            if n < bytes.len() {
                body = body.child(text::SHORT);
            }
            return body.child(list.child(snippet.into_owned())).child(actions);
        }
        let mut tabs = h_flex().gap_2().flex_wrap();
        for (i, label) in [text::UNSTAGED, text::STAGED].into_iter().enumerate() {
            tabs = tabs.child(
                choice_with_id(("area", i), label, self.side == i, cx).on_click(cx.listener(
                    move |v, _, _, cx| {
                        if i != v.side {
                            v.side = i;
                            v.selection.clear();
                            v.message = None;
                            cx.notify();
                        }
                    },
                )),
            );
        }
        tabs = tabs.child(
            button("import", text::IMPORT, true, cx)
                .on_click(cx.listener(|v, _, _, cx| v.pick(cx))),
        );
        if self.files[self.side].is_empty() {
            list = list.child(text::EMPTY);
        }
        for (i, file) in self.files[self.side].iter().enumerate() {
            let selected = self.selection.contains(&i);
            list = list.child(
                h_flex()
                    .gap_2()
                    .child(
                        choice_with_id(
                            ("file", i),
                            if selected {
                                text::INCLUDED
                            } else {
                                text::INCLUDE
                            },
                            selected,
                            cx,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| v.toggle(i, cx))),
                    )
                    .child(div().flex_1().child(file.path.display().to_string())),
            );
        }
        body.child(tabs).child(list).child(
            primary_button("export", text::EXPORT, !self.selection.is_empty(), cx)
                .on_click(cx.listener(|v, _, _, cx| v.preview(None, cx))),
        )
    }
}
