//! Deployment is separate from Git operations. One confirmation consumes one preview.
mod login;
use super::Gitok;
use crate::settings::DeploymentState;
use crate::{
    components::{button, choice_with_id, primary_button},
    i18n::git_tools as text,
};
use gitok_core::{
    Cancel,
    git_tools::{
        FTP,
        deployment::{Destination, Plan, TransferError, Transport},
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
use login::Login;
pub(super) use login::Logins;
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
    pub(super) confirming: bool,
    login: Login,
    sending: bool,
    pub(super) outcome: Option<String>,
    cancel: Cancel,
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

impl Gitok {
    pub(super) fn can_preview_deployment(&self) -> bool {
        !self.deploying
            && self.navigation.repo().is_some_and(|repo| {
                self.settings.tool(repo, FTP).is_some()
                    && !self.settings.destinations(repo).is_empty()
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
                confirming: false,
                login: Login::default(),
                sending: false,
                outcome: None,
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
        if self.task.is_some() || self.sending || self.result.is_some() || !self.valid(cx) {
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

    pub(super) fn review(&mut self, yes: bool, cx: &mut Context<Self>) {
        self.login = Login::default();
        self.confirming = yes
            && !self.sending
            && self.outcome.is_none()
            && self.valid(cx)
            && matches!(&self.result,Some(Ok(plan)) if plan.previous.as_ref()!=Some(&plan.revision));
        cx.notify();
    }

    pub(super) fn deploy(&mut self, cx: &mut Context<Self>) {
        if !self.confirming || self.sending || self.outcome.is_some() || !self.valid(cx) {
            return;
        }
        let Some(Ok(plan)) = &self.result else {
            return;
        };
        let (credentials, remember) = match self.login_for_send(cx) {
            Ok(login) => login,
            Err(message) => {
                self.login.error = Some(message);
                cx.notify();
                return;
            }
        };
        self.confirming = false;
        self.login = Login::default();
        let dest = self.profiles[self.selected].clone();
        if plan.destination != dest || plan.previous.as_ref() == Some(&plan.revision) {
            return;
        }
        let repo = self.repo.clone();
        let tool = self.tool.clone();
        let revision = plan.revision.clone();
        let ready = self
            .owner
            .update(cx, |app, cx| {
                if app.deploying || app.operations.is_closing() {
                    return Err(text::DEPLOY_STALE.to_owned());
                }
                // Persist a conservative outcome before starting. This survives a
                // closed window or crash and never causes an automatic retry.
                app.settings.record_deployment(
                    &repo,
                    &dest,
                    &revision,
                    DeploymentState::Unconfirmed,
                )?;
                app.deploying = true;
                cx.notify();
                Ok(())
            })
            .unwrap_or_else(|_| Err(text::DEPLOY_STALE.into()));
        if let Err(error) = ready {
            self.outcome = Some(error);
            cx.notify();
            return;
        }
        let plan = plan.clone();
        let owner = self.owner.clone();
        let stop = self.cancel.clone();
        self.sending = true;
        let session = self.session.clone();
        let keep = remember.then(|| credentials.clone());
        let cancel = stop.clone();
        cx.spawn(async move |view, cx| {
            let self_tool = tool.clone();
            let target = dest.clone();
            let path = repo.clone();
            let sent = cx
                .background_spawn(
                    async move { plan.deploy(&path, &tool, &target, &credentials, &stop) },
                )
                .await;
            let (state, mut message) = match sent {
                Ok(()) => (DeploymentState::Completed, text::SENT.to_owned()),
                Err(TransferError::Blocked(error)) => (
                    DeploymentState::Blocked,
                    format!("{} · {error}", text::NOT_SENT),
                ),
                Err(TransferError::PossiblyPartial) => (
                    DeploymentState::Unconfirmed,
                    text::UNKNOWN_DEPLOYMENT.to_owned(),
                ),
            };
            let _ = owner.update(cx, |app, cx| {
                app.deploying = false;
                if Arc::ptr_eq(&app.project.session, &session) {
                    if state != DeploymentState::Completed || cancel.is_requested() {
                        app.project.deploy_logins.forget(&repo, &dest);
                    } else if let Some(credentials) = keep
                        && app.settings.tool(&repo, FTP) == Some(self_tool.as_path())
                        && app.settings.destinations(&repo).contains(&dest)
                        && app
                            .project
                            .workspace()
                            .is_some_and(|ws| ws.find(&repo).is_some())
                    {
                        app.project
                            .deploy_logins
                            .remember(&repo, &dest, credentials);
                    }
                }
                if let Err(error) = app
                    .settings
                    .record_deployment(&repo, &dest, &revision, state)
                {
                    message.push_str(&format!(" · {error}"));
                }
                cx.notify();
            });
            let _ = view.update(cx, |v, cx| {
                v.sending = false;
                v.outcome = Some(message);
                cx.notify();
            });
        })
        .detach();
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
            .child(self.repo.display().to_string());
        if !self.valid(cx) {
            return body.child(text::DEPLOY_STALE);
        }
        let dest = self.profiles[self.selected].clone();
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
                    .on_click(cx.listener(move |v, _, w, cx| {
                        if v.selected != index {
                            v.previous
                                .update(cx, |v, cx| v.set_value(String::new(), w, cx));
                            v.first = false;
                            v.selected = index;
                        }
                        cx.notify();
                    })),
                );
            }
            body = body.child(row);
        } else {
            body = body.child(dest.name().to_owned());
        }
        body = body.child(dest.endpoint().unwrap_or_else(|e| e.to_string()));
        if self.sending {
            return body.child(text::SEND_BUSY);
        }
        if self.task.is_some() {
            return body.child(text::LOADING_PREVIEW);
        }
        if self.result.is_none() {
            if self.remembered(cx).is_some() {
                body = body.child(self.render_login(w, cx));
            }
            if let Ok(Some(record)) = self.owner.read_with(cx, |app, _| {
                app.settings.deployment_result(&self.repo, &dest).cloned()
            }) {
                let status = match record.state {
                    DeploymentState::Completed => text::SENT,
                    DeploymentState::Blocked => text::NOT_SENT,
                    DeploymentState::Unconfirmed => text::UNKNOWN_DEPLOYMENT,
                };
                body = body.child(text::last_deployment(
                    status,
                    &record.revision,
                    &record.timestamp,
                ));
            }
            body = body.child(text::PREVIEW_OFFLINE);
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
                    if let Some(message) = &self.outcome {
                        body = body.child(message.clone());
                    } else if self.confirming {
                        body = body.child(text::CONFIRM_SEND);
                        if plan.previous.is_none() {
                            body = body.child(text::FIRST_WARNING);
                        }
                        if dest.transport() == Transport::PlainFtp {
                            body = body.child(text::FTP_WARNING);
                        }
                        return body.child(self.render_login(w, cx)).child(
                            h_flex()
                                .gap_2()
                                .child(
                                    button("cancel-send", text::CANCEL_SEND, true, cx)
                                        .on_click(cx.listener(|v, _, _, cx| v.review(false, cx))),
                                )
                                .child(
                                    primary_button("confirm-send", text::SEND_FILES, true, cx)
                                        .on_click(cx.listener(|v, _, _, cx| v.deploy(cx))),
                                ),
                        );
                    } else if plan.previous.as_ref() != Some(&plan.revision) {
                        body = body.child(
                            button("review-send", text::REVIEW_SEND, true, cx)
                                .on_click(cx.listener(|v, _, _, cx| v.review(true, cx))),
                        );
                    }
                }
            }
            return body.child(
                button("edit-preview", text::CHANGE_PREVIEW, true, cx).on_click(cx.listener(
                    |v, _, _, cx| {
                        v.result = None;
                        v.outcome = None;
                        v.confirming = false;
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
