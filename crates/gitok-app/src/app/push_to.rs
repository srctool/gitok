//! Tujuan sekali kirim. Input dibekukan selama memeriksa dan meninjau target.
use super::{Gitok, operations::typed, queue::Action};
use crate::components::{button, primary_button};
use crate::i18n::controls;
use crate::i18n::operations as operations_text;
use gitok_core::{PushTarget, RemoteEntry};
use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{
        WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    prelude::FluentBuilder as _,
    px,
};
use std::path::PathBuf;

pub(super) struct PushTo {
    owner: WeakEntity<Gitok>,
    id: Option<DialogId>,
    repo: PathBuf,
    source: PushTarget,
    remote: RemoteEntry,
    pub(super) name: Entity<InputState>,
    pub(super) pending: bool,
    pub(super) checked: Option<String>,
    preview: Option<(PushTarget, Option<u32>)>,
    pub(super) error: Option<String>,
}

impl Gitok {
    pub(super) fn push_to(
        &self,
        repo: PathBuf,
        remote: RemoteEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<PushTo>> {
        if window.has_active_dialog(cx)
            || self.navigation.repo() != Some(&repo)
            || !self.git_ready()
        {
            return None;
        }
        let source = self.selected_repo()?.status()?.branch.push_target()?;
        let name =
            cx.new(|cx| InputState::new(window, cx).placeholder(controls::DESTINATION_BRANCH));
        name.update(cx, |input, cx| {
            input.set_value(source.branch.clone(), window, cx)
        });
        let owner = cx.entity().downgrade();
        let content = cx.new(|_| PushTo {
            owner,
            id: None,
            repo,
            source,
            remote,
            name: name.clone(),
            pending: false,
            checked: None,
            preview: None,
            error: None,
        });
        let view = content.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(controls::PUSH_TO)
                .centered()
                .width(px(560.))
                .child(view.clone())
        });
        content.update(cx, |view, _| view.id = Some(id));
        window.focus(&name.focus_handle(cx), cx);
        Some(content)
    }
}

impl PushTo {
    pub(super) fn review(&mut self, cx: &mut Context<Self>) {
        if self.pending || self.preview.is_some() {
            return;
        }
        let branch = typed(&self.name, cx);
        let (repo, source, remote) = (self.repo.clone(), self.source.clone(), self.remote.clone());
        self.pending = true;
        self.error = None;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_spawn(async move { source.for_remote(&repo, &remote, &branch) })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.pending = false;
                match result {
                    Ok(preview) => this.preview = Some(preview),
                    Err(error) => {
                        this.error = Some(gitok_core::redact_diagnostic(&error.to_string()))
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn check_branch(&mut self, cx: &mut Context<Self>) {
        let Some((target, None)) = self.preview.clone() else {
            return;
        };
        if self.pending {
            return;
        }
        self.pending = true;
        let repo = self.repo.clone();
        cx.notify();
        cx.spawn(async move |view, cx| {
            use gitok_core::PushReceipt;
            let result = cx
                .background_spawn(async move { gitok_core::check_push(&repo, &target) })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.pending = false;
                this.checked = Some(match result {
                    Ok(PushReceipt::BranchMissing) => operations_text::NEW_DESTINATION.into(),
                    Ok(PushReceipt::Found) => {
                        if let Some((_, count)) = &mut this.preview {
                            *count = Some(0)
                        }
                        operations_text::REMOTE_CONTAINS_COMMIT.into()
                    }
                    Ok(PushReceipt::Missing) => operations_text::REMOTE_DIVERGED.into(),
                    Ok(PushReceipt::Unknown) => operations_text::UNVERIFIED_DESTINATION.into(),
                    Err(error) => {
                        this.preview = None;
                        this.error = Some(gitok_core::redact_diagnostic(&error.to_string()));
                        cx.notify();
                        return;
                    }
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((target, count)) = self.preview.as_ref() else {
            return;
        };
        if self.pending || *count == Some(0) {
            return;
        }
        self.submit(Action::Push(target.clone()), window, cx);
    }

    fn submit(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.id.take() else { return };
        window.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, cx| {
            if app.navigation.repo() == Some(&self.repo) {
                app.act(self.repo.clone(), action, window, cx);
            }
        });
    }
}

impl Render for PushTo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut endpoint = self.remote.clone();
        if let Some(url) = endpoint.push.take() {
            endpoint.fetch = url
        }
        let owner = endpoint
            .github_repository()
            .map(|slug| format!(" · {slug}"))
            .unwrap_or_default();
        let address = endpoint
            .fetch
            .lines()
            .map(super::remotes::visible)
            .collect::<Vec<_>>()
            .join(", ");
        let mut panel = v_flex()
            .gap_3()
            .child(format!(
                "From {} · {}",
                self.source.branch,
                self.source.commit.chars().take(10).collect::<String>()
            ))
            .child(format!(
                "To {}{owner} · {}",
                self.remote.name,
                gitok_core::redact_diagnostic(&address)
            ))
            .child(controls::PUSH_DESTINATION_HELP);
        if self.source.push_config.remembered() {
            panel = panel
                .child(format!(
                    "Saved destination · {}",
                    self.source.push_config.summary()
                ))
                .child(
                    button("forget-push", controls::RESTORE_GIT_DEFAULT, true, cx).on_click(
                        cx.listener(|view, _, window, cx| {
                            view.submit(Action::PushChoice(view.source.clone(), false), window, cx)
                        }),
                    ),
                );
        }
        if self.pending {
            return panel.child(controls::CHECKING_DESTINATION);
        }
        if let Some((target, count)) = &self.preview {
            let message = match count {
                Some(0) => operations_text::ALREADY_UP_TO_DATE.into(),
                Some(1) => "1 outgoing commit".into(),
                Some(n) => format!("{n} outgoing commits"),
                None => operations_text::NO_RELIABLE_COUNT.into(),
            };
            let enabled = *count != Some(0);
            panel = panel
                .child(target.push_config.summary())
                .child(self.checked.clone().unwrap_or(message))
                .when(count.is_none(), |panel| {
                    panel.child(
                        button("check-branch", controls::CHECK_REMOTE_BRANCH, true, cx)
                            .on_click(cx.listener(|view, _, _, cx| view.check_branch(cx))),
                    )
                })
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            button("push-back", controls::BACK, true, cx).on_click(cx.listener(
                                |view, _, _, cx| {
                                    view.preview = None;
                                    view.checked = None;
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            button(
                                "remember-push",
                                controls::REMEMBER_FOR_THIS_BRANCH,
                                true,
                                cx,
                            )
                            .on_click(cx.listener(
                                |view, _, window, cx| {
                                    if let Some((target, _)) = &view.preview {
                                        view.submit(
                                            Action::PushChoice(target.clone(), true),
                                            window,
                                            cx,
                                        );
                                    }
                                },
                            )),
                        )
                        .child(
                            primary_button("push-once", controls::PUSH_ONCE, enabled, cx).when(
                                enabled,
                                |b| {
                                    b.on_click(
                                        cx.listener(|view, _, window, cx| view.send(window, cx)),
                                    )
                                },
                            ),
                        ),
                );
        } else {
            panel = panel
                .child(Input::new(&self.name))
                .children(self.error.clone())
                .child(
                    button("review-push", controls::REVIEW_PUSH, true, cx)
                        .on_click(cx.listener(|view, _, _, cx| view.review(cx))),
                );
        }
        panel
    }
}
