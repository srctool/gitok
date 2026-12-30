use super::{Gitok, queue::Action};
use crate::{
    components::{button, choice_with_id, primary_button},
    i18n::{bundle as text, controls},
};
use gitok_core::bundle::{self, Bundle, Reference};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    PathPromptOptions, Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity,
    Window,
    component::{WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div,
};
use std::{path::PathBuf, sync::Arc};

pub(super) struct Panel {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    session: Arc<()>,
    id: Option<DialogId>,
    refs: Vec<Reference>,
    selected: Option<usize>,
    import: Option<(PathBuf, Arc<Bundle>)>,
    task: Option<Task<()>>,
    message: Option<String>,
}

impl Gitok {
    pub(super) fn bundle(&self, w: &mut Window, cx: &mut Context<Self>) -> Option<Entity<Panel>> {
        if w.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let owner = cx.weak_entity();
        let panel = cx.new(|_| Panel {
            repo,
            owner,
            session: self.project.session.clone(),
            id: None,
            refs: vec![],
            selected: None,
            import: None,
            task: None,
            message: None,
        });
        let content = panel.clone();
        let id = w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.79)
                .centered()
                .child(content.clone())
        });
        panel.update(cx, |p, cx| {
            p.id = Some(id);
            p.load(None, cx);
        });
        Some(panel)
    }
}

impl Panel {
    fn current(&self, cx: &Context<Self>) -> bool {
        self.owner.upgrade().is_some_and(|owner| {
            let app = owner.read(cx);
            Arc::ptr_eq(&app.project.session, &self.session)
                && app.navigation.repo() == Some(&self.repo)
        })
    }
    pub(super) fn load(&mut self, file: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.task.is_some() {
            return;
        }
        self.selected = None;
        self.message = None;
        self.import = None;
        let repo = self.repo.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    if let Some(path) = file {
                        Bundle::review(&repo, &path)
                            .map(|b| (Vec::new(), Some((path, Arc::new(b)))))
                    } else {
                        bundle::references(&repo).map(|refs| (refs, None))
                    }
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.task = None;
                match result {
                    Ok((refs, import)) => {
                        v.refs = refs;
                        v.import = import;
                    }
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
            prompt: Some(text::LOAD.into()),
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = picker.await;
            let _ = this.update(cx, |v, cx| {
                v.task = None;
                match result {
                    Ok(Ok(Some(mut paths))) => {
                        if let Some(path) = paths.pop() {
                            v.load(Some(path), cx)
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
    fn choose(&mut self, cx: &mut Context<Self>) {
        if self.selected.is_none() || self.task.is_some() {
            return;
        }
        let home = std::env::home_dir().unwrap_or_else(std::env::temp_dir);
        let picker = cx.prompt_for_new_path(&home, Some("history.bundle"));
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = picker.await;
            let _ = this.update(cx, |v, cx| {
                v.task = None;
                match result {
                    Ok(Ok(Some(path))) => v.save(path, cx),
                    Ok(Err(e)) => v.message = Some(e.to_string()),
                    _ => {}
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub(super) fn save(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.task.is_some() || self.import.is_some() {
            return;
        }
        let Some(item) = self.selected.and_then(|i| self.refs.get(i)).cloned() else {
            return;
        };
        if !self.current(cx) {
            self.message = Some(text::MOVED.into());
            cx.notify();
            return;
        }
        let repo = self.repo.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { item.save(&repo, &path) })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.task = None;
                v.message = Some(match result {
                    Ok(()) => text::SAVED.into(),
                    Err(e) => e.to_string(),
                });
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub(super) fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let (Some((_, bundle)), Some(i)) = (&self.import, self.selected) else {
            return;
        };
        if self.task.is_some()
            || bundle.problem().is_some()
            || bundle
                .references()
                .get(i)
                .and_then(Reference::destination)
                .is_none()
        {
            return;
        }
        if !self.current(cx) {
            self.message = Some(text::MOVED.into());
            cx.notify();
            return;
        }
        let Some(id) = self.id.take() else {
            return;
        };
        w.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, cx| {
            app.act(
                self.repo.clone(),
                Action::ImportBundle(bundle.clone(), i),
                w,
                cx,
            )
        });
    }
    pub(super) fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        self.message = None;
        self.selected = Some(i);
        cx.notify();
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn ready(&self) -> Option<bool> {
        self.task
            .is_none()
            .then(|| self.message.as_deref().is_none_or(|s| s == text::SAVED))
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
        let mut actions = h_flex().gap_2().flex_wrap();
        let mut list = v_flex()
            .id("bundle-refs")
            .gap_1()
            .max_h(w.viewport_size().height * 0.40)
            .overflow_y_scroll();
        let (refs, blocked) = if let Some((path, bundle)) = &self.import {
            body = body.child(path.display().to_string());
            actions = actions.child(
                button("back", controls::BACK, true, cx)
                    .on_click(cx.listener(|p, _, _, cx| p.load(None, cx))),
            );
            if let Some(problem) = bundle.problem() {
                body = body.child(text::BLOCKED);
                list = list.child(problem.to_owned());
            } else {
                body = body.child(text::VERIFY);
                if let Some(dest) = self
                    .selected
                    .and_then(|i| bundle.references().get(i))
                    .and_then(Reference::destination)
                {
                    body = body.child(format!("→ {dest}"));
                    actions = actions.child(
                        primary_button("import", text::IMPORT, true, cx)
                            .on_click(cx.listener(|p, _, w, cx| p.submit(w, cx))),
                    );
                }
            }
            (bundle.references(), bundle.problem().is_some())
        } else {
            body = body.child(text::HELP);
            actions = actions
                .child(
                    button("load", text::LOAD, true, cx)
                        .on_click(cx.listener(|p, _, _, cx| p.pick(cx))),
                )
                .child(
                    primary_button("save", text::SAVE, self.selected.is_some(), cx)
                        .on_click(cx.listener(|p, _, _, cx| p.choose(cx))),
                );
            if self.refs.is_empty() {
                list = list.child(text::EMPTY);
            }
            (self.refs.as_slice(), false)
        };
        for (i, item) in refs.iter().enumerate() {
            let selected = self.selected == Some(i);
            let mut row = h_flex().gap_2();
            if !blocked && item.destination().is_some() {
                row = row.child(
                    choice_with_id(
                        ("ref", i),
                        if selected {
                            text::SELECTED
                        } else {
                            text::CHOOSE
                        },
                        selected,
                        cx,
                    )
                    .on_click(cx.listener(move |p, _, _, cx| p.select(i, cx))),
                );
            }
            list = list.child(row.child(div().flex_1().child(format!(
                "{} · {}",
                item.name(),
                item.oid()
            ))));
        }
        body.child(list).child(actions)
    }
}
