use super::{Gitok, compare_files::compare_text, queue::Action};
use crate::{
    components::{button, primary_button},
    i18n::{controls, local_history as text},
    platform::folders,
};
use gitok_core::{
    WorktreeGuard,
    local_history::{self, Restore, Version},
};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{
        WindowExt as _,
        dialog::DialogId,
        diff::{Diff, DiffMode, DiffState},
        h_flex, v_flex,
    },
    div, px,
};
use std::{path::PathBuf, sync::Arc};

pub(super) struct History {
    owner: WeakEntity<Gitok>,
    id: Option<DialogId>,
    session: Arc<()>,
    repo: PathBuf,
    guard: Arc<WorktreeGuard>,
    path: Option<PathBuf>,
    versions: Vec<Version>,
    loading: Option<Task<()>>,
    note: Option<String>,
    remove: Option<usize>,
    comparison: Option<(usize, Arc<Restore>)>,
    view: Entity<DiffState>,
}

enum Request {
    List,
    Save(PathBuf),
    Delete(Version),
}

impl Gitok {
    pub(super) fn local_history(
        &self,
        path: Option<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<History>> {
        if w.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let guard = WorktreeGuard::capture(&repo)?.into();
        let owner = cx.weak_entity();
        let view = cx.new(|cx| DiffState::new([], cx).with_mode(DiffMode::Split));
        let panel = cx.new(|_| History {
            owner,
            id: None,
            session: self.project.session.clone(),
            repo,
            guard,
            path,
            versions: vec![],
            loading: None,
            note: None,
            remove: None,
            comparison: None,
            view,
        });
        let content = panel.clone();
        let id = w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .centered()
                .width(w.viewport_size().width * 0.88)
                .child(content.clone())
        });
        panel.update(cx, |p, cx| {
            p.id = Some(id);
            p.load(Request::List, cx);
        });
        Some(panel)
    }
}

impl History {
    fn load(&mut self, request: Request, cx: &mut Context<Self>) {
        if self.loading.is_some() {
            return;
        }
        let (guard, repo, path) = (self.guard.clone(), self.repo.clone(), self.path.clone());
        self.note = None;
        self.remove = None;
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let folder = folders::settings().ok_or(text::NO_FOLDER)?;
                    if !guard.matches(&repo) {
                        return Err(text::MOVED.to_owned());
                    }
                    let mut note = None;
                    match request {
                        Request::List => {}
                        Request::Save(file) => {
                            local_history::record(&folder, &repo, &file)
                                .map_err(|e| e.to_string())?;
                            note = Some(text::SAVED.to_owned());
                        }
                        Request::Delete(v) => {
                            local_history::remove(&folder, &repo, &v).map_err(|e| e.to_string())?
                        }
                    }
                    let mut versions =
                        local_history::list(&folder, &repo).map_err(|e| e.to_string())?;
                    if let Some(path) = path {
                        versions.retain(|v| v.path() == path);
                    }
                    Ok((versions, note))
                })
                .await;
            let _ = this.update(cx, |p, cx| {
                p.loading = None;
                match result {
                    Ok((versions, note)) => {
                        p.versions = versions;
                        p.note = note;
                    }
                    Err(e) => p.note = Some(e),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.path.clone() {
            self.load(Request::Save(path), cx);
        }
    }

    pub(super) fn compare(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.loading.is_some() {
            return;
        }
        let Some(version) = self.versions.get(index).cloned() else {
            return;
        };
        let (guard, repo) = (self.guard.clone(), self.repo.clone());
        self.remove = None;
        self.note = None;
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    if !guard.matches(&repo) {
                        return Err(text::MOVED.to_owned());
                    }
                    let folder = folders::settings().ok_or(text::NO_FOLDER)?;
                    let plan =
                        Restore::review(&folder, &repo, &version).map_err(|e| e.to_string())?;
                    let diff = if plan.current() == Some(plan.saved()) {
                        vec![]
                    } else {
                        compare_text(
                            plan.current().unwrap_or_default(),
                            plan.saved(),
                            version.path(),
                            version.path(),
                        )?
                    };
                    Ok((plan, diff))
                })
                .await;
            let _ = this.update(cx, |p, cx| {
                p.loading = None;
                match result {
                    Ok((plan, files)) => {
                        p.view.update(cx, |view, cx| view.set_files(files, cx));
                        p.comparison = Some((index, plan.into()));
                    }
                    Err(e) => p.note = Some(e),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn restore(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some((_, plan)) = &self.comparison else {
            return;
        };
        if plan.current() == Some(plan.saved()) {
            return;
        }
        let Some(id) = self.id.take() else { return };
        w.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, cx| {
            if Arc::ptr_eq(&app.project.session, &self.session)
                && app.navigation.repo() == Some(&self.repo)
            {
                app.act(self.repo.clone(), Action::RestoreLocal(plan.clone()), w, cx);
            }
        });
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn state(&self) -> Option<(usize, bool)> {
        self.loading
            .is_none()
            .then_some((self.versions.len(), self.comparison.is_some()))
    }
}

impl Render for History {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let path = self
            .path
            .as_ref()
            .map_or_else(|| self.repo.clone(), |path| self.repo.join(path));
        let mut body = v_flex()
            .gap_2()
            .text_sm()
            .child(path.display().to_string())
            .children(self.note.clone());
        if self.loading.is_some() {
            return body.child(controls::LOADING);
        }
        if let Some((i, plan)) = &self.comparison {
            let v = &self.versions[*i];
            let same = plan.current() == Some(plan.saved());
            let description = if same {
                text::SAME
            } else if plan.current().is_none() {
                text::MISSING
            } else {
                text::PREVIEW
            };
            let mut buttons =
                h_flex()
                    .gap_2()
                    .child(button("back", text::BACK, true, cx).on_click(cx.listener(
                        |p, _, _, cx| {
                            p.comparison = None;
                            p.view.update(cx, |v, cx| v.set_files([], cx));
                            cx.notify();
                        },
                    )));
            if !same {
                buttons = buttons.child(
                    primary_button("restore", text::RESTORE, true, cx)
                        .on_click(cx.listener(|p, _, w, cx| p.restore(w, cx))),
                );
                body = body.child(
                    div().h(w.viewport_size().height * 0.48).w_full().child(
                        Diff::new(&self.view)
                            .header_visible(false)
                            .soft_wrap(true)
                            .size_full(),
                    ),
                );
            }
            return body
                .child(format!("{} · {}", v.path().display(), text::version(v)))
                .child(description)
                .child(buttons);
        }
        body = body.child(text::NOTE);
        if self.path.is_some() {
            body = body.child(
                h_flex().child(
                    primary_button("save", text::SAVE, true, cx)
                        .on_click(cx.listener(|p, _, _, cx| p.save(cx))),
                ),
            );
        }
        if self.versions.is_empty() {
            return body.child(text::EMPTY);
        }
        let mut list = v_flex()
            .id("local-versions")
            .gap_2()
            .max_h(w.viewport_size().height * 0.5)
            .overflow_y_scroll();
        for (i, v) in self.versions.iter().enumerate() {
            let label = if self.remove == Some(i) {
                text::CONFIRM
            } else {
                text::REMOVE
            };
            if self.path.is_none() {
                list = list.child(v.path().display().to_string());
            }
            list = list.child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().min_w(px(0.)).child(text::version(v)))
                    .child(
                        button(("compare", i), text::COMPARE, true, cx)
                            .on_click(cx.listener(move |p, _, _, cx| p.compare(i, cx))),
                    )
                    .child(button(("remove", i), label, true, cx).on_click(cx.listener(
                        move |p, _, _, cx| {
                            if p.remove == Some(i) {
                                p.load(Request::Delete(p.versions[i].clone()), cx);
                            } else {
                                p.remove = Some(i);
                                cx.notify();
                            }
                        },
                    ))),
            );
        }
        body.child(list)
    }
}
