//! An explicitly requested local dry run, separate from Git operations.
use super::Gitok;
use crate::{
    components::{button, choice_with_id, primary_button},
    i18n::git_tools as text,
};
use gitok_core::{
    Cancel,
    git_tools::{
        FTP,
        deployment::{Destination, Plan},
    },
};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{
        WindowExt as _, h_flex,
        input::{Input, InputState},
        v_flex,
    },
    px,
};
use std::{path::PathBuf, sync::Arc};

pub(super) struct Preview {
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
    repo: PathBuf,
    tool: PathBuf,
    profiles: Vec<Destination>,
    selected: usize,
    revision: Entity<InputState>,
    previous: Entity<InputState>,
    first: bool,
    pub(super) result: Option<Result<Plan, String>>,
    task: Option<Task<()>>,
    cancel: Cancel,
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

impl Gitok {
    pub(super) fn can_preview_deployment(&self) -> bool {
        self.navigation.repo().is_some_and(|repo| {
            self.settings.tool(repo, FTP).is_some() && !self.settings.destinations(repo).is_empty()
        })
    }
    pub(super) fn preview_deployment(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Preview>> {
        if w.has_active_dialog(cx) || self.operations.is_closing() || !self.can_preview_deployment()
        {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let tool = self.settings.tool(&repo, FTP)?.to_owned();
        let profiles = self.settings.destinations(&repo).to_vec();
        let revision = cx.new(|cx| InputState::new(w, cx).placeholder("HEAD"));
        let previous = cx.new(|cx| InputState::new(w, cx).placeholder(text::PREVIOUS_DEPLOY));
        let owner = cx.entity();
        let view = cx.new(|cx: &mut Context<Preview>| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            Preview {
                owner: owner.downgrade(),
                session: self.project.session.clone(),
                repo,
                tool,
                profiles,
                selected: 0,
                revision,
                previous,
                first: false,
                result: None,
                task: None,
                cancel: Cancel::default(),
            }
        });
        let content = view.clone();
        w.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(text::PREVIEW_DEPLOYMENT)
                .centered()
                .width(px(600.))
                .child(content.clone())
        });
        Some(view)
    }
}

impl Preview {
    fn valid(&self, cx: &Context<Self>) -> bool {
        self.owner
            .read_with(cx, |app, _| {
                Arc::ptr_eq(&app.project.session, &self.session)
                    && app.navigation.repo() == Some(&self.repo)
                    && app.settings.tool(&self.repo, FTP) == Some(self.tool.as_path())
                    && app.settings.destinations(&self.repo) == self.profiles
            })
            .unwrap_or(false)
    }

    pub(super) fn start(&mut self, cx: &mut Context<Self>) {
        if self.task.is_some() || self.result.is_some() || !self.valid(cx) {
            return;
        }
        let revision = self.revision.read(cx).value().to_string();
        let previous = (!self.first).then(|| self.previous.read(cx).value().trim().to_owned());
        let profile = self.profiles[self.selected].clone();
        let repo = self.repo.clone();
        let tool = self.tool.clone();
        let stop = self.cancel.clone();
        self.task = Some(cx.spawn(async move |view, cx| {
            let result = cx
                .background_spawn(async move {
                    Plan::preview(
                        &repo,
                        &tool,
                        &profile,
                        if revision.is_empty() {
                            "HEAD"
                        } else {
                            &revision
                        },
                        previous.as_deref(),
                        &stop,
                    )
                    .map_err(|err| err.to_string())
                })
                .await;
            let _ = view.update(cx, |v, cx| {
                v.result = Some(result);
                v.task = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn mode(&mut self, first: bool, cx: &mut Context<Self>) {
        self.first = first;
        cx.notify();
    }
}

impl Render for Preview {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .id("deploy-review")
            .max_h(w.viewport_size().height * 0.72)
            .overflow_y_scroll()
            .gap_2()
            .text_sm()
            .child(self.repo.display().to_string())
            .child(text::PREVIEW_OFFLINE);
        if !self.valid(cx) {
            return body.child(text::DEPLOY_STALE);
        }
        let dest = &self.profiles[self.selected];
        if self.result.is_none() && self.task.is_none() {
            let mut row = h_flex().gap_2().flex_wrap();
            for (index, p) in self.profiles.iter().enumerate() {
                row = row.child(
                    choice_with_id(
                        ("destination", index),
                        p.name().to_owned(),
                        self.selected == index,
                        cx,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.selected = index;
                        cx.notify();
                    })),
                );
            }
            body = body.child(row);
        } else {
            body = body.child(dest.name().to_owned());
        }
        body = body.child(dest.endpoint().unwrap_or_else(|e| e.to_string()));
        if self.task.is_some() {
            return body.child(text::LOADING_PREVIEW);
        }
        if let Some(result) = &self.result {
            match result {
                Err(e) => body = body.child(e.clone()),
                Ok(plan) => {
                    body = body.child(text::deploy_commit(&plan.revision)).child(
                        plan.previous
                            .as_deref()
                            .map(text::deploy_base)
                            .unwrap_or_else(|| text::FIRST_UPLOAD.to_owned()),
                    );
                    if plan.previous.as_ref() == Some(&plan.revision) {
                        body = body.child(text::DEPLOY_CURRENT);
                    }
                    body = body
                        .child(text::uploads(plan.uploads.len()))
                        .children(plan.uploads.iter().cloned())
                        .child(text::deletions(plan.deletions.len()))
                        .children(plan.deletions.iter().cloned());
                }
            }
            return body.child(
                button("edit-preview", text::CHANGE_PREVIEW, true, cx).on_click(cx.listener(
                    |v, _, _, cx| {
                        v.result = None;
                        cx.notify();
                    },
                )),
            );
        }
        let mut row = h_flex().gap_2();
        for (first, label) in [(false, text::UPDATE_DEPLOYMENT), (true, text::FIRST_UPLOAD)] {
            row = row.child(
                choice_with_id(label, label, self.first == first, cx)
                    .on_click(cx.listener(move |v, _, _, cx| v.mode(first, cx))),
            );
        }
        body = body
            .child(text::DEPLOY_REF)
            .child(Input::new(&self.revision))
            .child(row);
        if !self.first {
            body = body
                .child(text::PREVIOUS_DEPLOY)
                .child(Input::new(&self.previous));
        }
        body.child(
            primary_button(
                "run-preview",
                text::RUN_PREVIEW,
                dest.endpoint().is_ok(),
                cx,
            )
            .on_click(cx.listener(|v, _, _, cx| v.start(cx))),
        )
    }
}
