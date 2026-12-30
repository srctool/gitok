use super::{Gitok, queue::Action};
use crate::{
    components::{choice_with_id, primary_button},
    i18n::{controls, ignore as text},
};
use gitok_core::{IgnoreAction, IgnorePlan, IgnoreScope, IgnoreTarget};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{WindowExt as _, dialog::DialogId, h_flex, v_flex},
    px,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) struct Review {
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
    repo: PathBuf,
    path: PathBuf,
    id: Option<DialogId>,
    target: IgnoreTarget,
    scope: IgnoreScope,
    plan: Option<Result<Arc<IgnorePlan>, String>>,
    loading: Option<gpui_kit::Task<()>>,
}

impl Gitok {
    pub(super) fn ignore_file(
        &self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Review>> {
        if window.has_active_dialog(cx) {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let owner = cx.entity().downgrade();
        let view = cx.new(|_| Review {
            owner,
            session: self.project.session.clone(),
            repo,
            path: path.into(),
            id: None,
            target: IgnoreTarget::Team,
            scope: IgnoreScope::File,
            plan: None,
            loading: None,
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .width(px(590.))
                .centered()
                .title(text::TITLE)
                .child(content.clone())
        });
        view.update(cx, |v, cx| {
            v.id = Some(id);
            v.preview(cx);
        });
        Some(view)
    }
}

impl Review {
    fn preview(&mut self, cx: &mut Context<Self>) {
        self.plan = None;
        let (repo, path, target, scope) = (
            self.repo.clone(),
            self.path.clone(),
            self.target,
            self.scope,
        );
        self.loading = Some(cx.spawn(async move |this, cx| {
            let plan = cx
                .background_spawn(async move { IgnorePlan::review(&repo, &path, target, scope) })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.plan = Some(plan.map(Arc::new).map_err(|e| e.to_string()));
                cx.notify();
            });
        }));
        cx.notify();
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn reviewed(&self) -> Option<&Result<Arc<IgnorePlan>, String>> {
        self.plan.as_ref()
    }

    pub(super) fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok(plan)) = self.plan.as_ref() else {
            return;
        };
        let Some(id) = self.id.take() else { return };
        w.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, cx| {
            if Arc::ptr_eq(&app.project.session, &self.session)
                && app.navigation.repo() == Some(&self.repo)
            {
                app.act(self.repo.clone(), Action::Ignore(plan.clone()), w, cx);
            }
        });
    }
}

impl Render for Review {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut locations = h_flex().gap_2();
        for (value, label) in [
            (IgnoreTarget::Team, text::TEAM),
            (IgnoreTarget::Local, text::LOCAL),
        ] {
            locations = locations.child(
                choice_with_id(label, label, self.target == value, cx).on_click(cx.listener(
                    move |v, _, _, cx| {
                        v.target = value;
                        v.preview(cx);
                    },
                )),
            );
        }
        let mut scopes = h_flex().gap_2();
        for (value, label) in [
            (IgnoreScope::File, text::FILE),
            (IgnoreScope::Folder, text::FOLDER),
            (IgnoreScope::Extension, text::EXTENSION),
        ] {
            if value == IgnoreScope::Folder && self.path.components().count() < 2
                || value == IgnoreScope::Extension && self.path.extension().is_none()
            {
                continue;
            }
            scopes = scopes.child(
                choice_with_id(label, label, self.scope == value, cx).on_click(cx.listener(
                    move |v, _, _, cx| {
                        v.scope = value;
                        v.preview(cx);
                    },
                )),
            );
        }
        let mut body = v_flex()
            .gap_2()
            .text_sm()
            .child(self.repo.join(&self.path).display().to_string())
            .child(locations)
            .child(scopes);
        match self.plan.as_ref() {
            None => body.child(controls::LOADING),
            Some(Err(e)) => body.child(e.clone()),
            Some(Ok(plan)) => {
                let label = match plan.action() {
                    IgnoreAction::Ignore => text::CONFIRM,
                    IgnoreAction::Unstage => {
                        body = body.child(text::UNSTAGE);
                        text::CONFIRM_UNSTAGE
                    }
                    IgnoreAction::StopTracking => {
                        body = body.child(text::DELETE);
                        text::CONFIRM_DELETE
                    }
                };
                body.child(if self.target == IgnoreTarget::Team {
                    text::SHARE
                } else {
                    text::KEEP
                })
                .children(plan.existing().map(text::existing))
                .child(format!("+ {}", plan.pattern()))
                .child(text::REVIEW)
                .child(
                    v_flex()
                        .id("ignore-files")
                        .max_h(w.viewport_size().height * 0.23)
                        .overflow_y_scroll()
                        .children(plan.affected().iter().cloned()),
                )
                .child(
                    primary_button("confirm-ignore", label, true, cx)
                        .on_click(cx.listener(|v, _, w, cx| v.submit(w, cx))),
                )
            }
        }
    }
}
