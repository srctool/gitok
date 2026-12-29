//! Dialog review memegang task sendiri. Menutup dialog membatalkan agent.
use super::Gitok;
use crate::i18n::controls;
use crate::i18n::review as review_text;
use crate::{
    components::{button, primary_button},
    theme,
};
use gitok_core::{Agent, Cancel, Review, Scope};
use gpui_kit::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{ActiveTheme as _, WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div, px,
};
use std::path::PathBuf;

pub(super) struct CodeReview {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    agent: Agent,
    program: Option<PathBuf>,
    scope: Scope,
    dialog: Option<DialogId>,
    cancel: Cancel,
    task: Option<Task<()>>,
    pub(super) result: Option<Result<Review, String>>,
}

impl Drop for CodeReview {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

impl Gitok {
    pub(super) fn code_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return;
        }
        let Some(agent) = self.settings.agent() else {
            self.open_settings(cx);
            return;
        };
        let Some(repo) = self.selected_repo() else {
            return;
        };
        let Some(scope) = repo.status().and_then(|s| Scope::of(s).ok()) else {
            return;
        };
        let title = format!("Code review · {}", repo.name());
        let owner = cx.entity().downgrade();
        let view = cx.new(|_| CodeReview {
            owner,
            repo: repo.path.clone(),
            agent,
            program: self.settings.messages().program(agent),
            scope,
            dialog: None,
            cancel: Cancel::default(),
            task: None,
            result: None,
        });
        self.code_review_dialog = Some(view.downgrade());
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .width(px(580.))
                .centered()
                .title(title.clone())
                .child(content.clone())
        });
        view.update(cx, |view, _| view.dialog = Some(id));
    }
}

impl CodeReview {
    pub(super) fn start(&mut self, cx: &mut Context<Self>) {
        if self.task.is_some() || self.dialog.is_none() {
            return;
        }
        let (repo, agent, scope, cancel) = (
            self.repo.clone(),
            self.agent,
            self.scope,
            self.cancel.clone(),
        );
        let program = self.program.clone();
        self.result = None;
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let program = agent
                        .check_program(program.as_deref(), &cancel)
                        .map_err(|error| format!("{} is unavailable. {error}", agent.name()))?;
                    gitok_core::review(&repo, agent, &program, scope, &cancel)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.task = None;
                view.result = Some(result);
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel.request();
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }
}

impl Render for CodeReview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.task.is_some();
        let scope = match self.scope {
            Scope::Staged => "staged changes only",
            Scope::Tracked => "tracked changes only, excluding new files and submodules",
        };
        let mut body = v_flex()
            .id("review-results")
            .gap_3()
            .max_h(px(310.))
            .overflow_y_scroll();
        match &self.result {
            None if busy => body = body.child(controls::REVIEWING_CHANGES),
            None => body = body.child(controls::REVIEW_DISCLOSURE),
            Some(Err(error)) => {
                body = body.child(div().text_color(cx.theme().danger).child(error.clone()))
            }
            Some(Ok(review)) => {
                if review.partial {
                    body = body.child(
                        div()
                            .text_color(cx.theme().warning)
                            .child(controls::REVIEW_TRUNCATED),
                    );
                }
                if review.findings.is_empty() {
                    body = body.child(controls::NO_FINDINGS);
                }
                for finding in &review.findings {
                    let side = if finding.removed { "removed" } else { "added" };
                    body = body.child(
                        v_flex()
                            .gap_1()
                            .child(div().text_color(cx.theme().info).child(format!(
                                "{}:{} · {side}",
                                finding.path.display(),
                                finding.line
                            )))
                            .child(finding.message.clone()),
                    );
                }
            }
        }
        let mut actions = h_flex().justify_end().gap_2().child(
            button(
                "close-review",
                if busy {
                    crate::i18n::navigation::CANCEL
                } else {
                    crate::i18n::preferences::CLOSE
                },
                true,
                cx,
            )
            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
        );
        if !busy && matches!(self.result, Some(Err(_))) {
            actions = actions.child(
                button("agent-settings", controls::AGENT_SETTINGS, true, cx).on_click(cx.listener(
                    |view, _, window, cx| {
                        view.close(window, cx);
                        let _ = view.owner.update(cx, |app, cx| app.agent_settings(cx));
                    },
                )),
            );
        }
        if !busy {
            actions = actions.child(
                primary_button(
                    "start-review",
                    if self.result.is_some() {
                        review_text::REVIEW_AGAIN
                    } else {
                        review_text::REVIEW
                    },
                    true,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.start(cx))),
            );
        }
        v_flex()
            .gap_3()
            .text_sm()
            .child(
                div()
                    .text_size(theme::SMALL)
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("{} · {scope}", self.agent.name())),
            )
            .child(body)
            .child(actions)
    }
}
