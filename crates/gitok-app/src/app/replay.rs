//! Tindakan yang mengubah riwayat selalu memakai pratinjau dari repo terpilih.
use super::{
    Gitok,
    queue::{Action, Kind},
};
use crate::components::{button, choice, primary_button};
use crate::i18n::controls;
use crate::i18n::operations as operations_text;
use gitok_core::{Ongoing, Operation, Replay};
use gpui_kit::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{ActiveTheme as _, WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::{path::PathBuf, sync::Arc};

pub(super) struct Preview {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    target: Option<String>,
    op: Operation,
    pub(super) plan: Option<Arc<Replay>>,
    pub(super) order: Vec<usize>,
    dialog: Option<DialogId>,
    problem: Option<String>,
    load: Option<Task<()>>,
    accepted: bool,
}

impl Gitok {
    pub(super) fn preview_history(
        &mut self,
        op: Operation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return;
        }
        let Some(repo) = self.selected_repo() else {
            return;
        };
        let title = format!("History · {}", repo.name());
        let target = match op {
            Operation::Continue | Operation::Abort => None,
            _ => {
                let Some(opened) = &self.navigation.tab().commit else {
                    return;
                };
                if opened.stash.is_some() {
                    return;
                }
                Some(opened.commit.oid.clone())
            }
        };
        let owner = cx.entity();
        let view = cx.new(|cx: &mut Context<Preview>| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            Preview {
                owner: owner.downgrade(),
                repo: repo.path.clone(),
                target,
                op,
                plan: None,
                order: vec![],
                dialog: None,
                problem: None,
                load: None,
                accepted: false,
            }
        });
        self.replay_dialog = Some(view.downgrade());
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .width(px(640.))
                .title(title.clone())
                .centered()
                .child(content.clone())
        });
        view.update(cx, |view, cx| {
            view.dialog = Some(id);
            view.choose(op, cx);
        });
    }
}

impl Preview {
    pub(super) fn choose(&mut self, op: Operation, cx: &mut Context<Self>) {
        self.op = op;
        self.plan = None;
        self.accepted = false;
        self.problem = None;
        self.order.clear();
        let repo = self.repo.clone();
        let target = self.target.clone();
        self.load = Some(cx.spawn(async move |view, cx| {
            let result = cx
                .background_spawn(async move { Replay::read(&repo, op, target.as_deref()) })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.load = None;
                match result {
                    Ok(plan) => {
                        view.order = (0..plan.commits().len()).collect();
                        view.plan = Some(Arc::new(plan));
                    }
                    Err(error) => view.problem = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn blocked(&self, cx: &Context<Self>) -> Option<&'static str> {
        let plan = self.plan.as_ref()?;
        if self.op == Operation::Rebase {
            if self.order.is_empty() {
                return Some(operations_text::KEEP_ONE_COMMIT);
            }
            if self.order.iter().copied().eq(0..plan.commits().len()) {
                return Some(operations_text::REORDER_HINT);
            }
            if plan.published() && !self.accepted {
                return Some(operations_text::ACKNOWLEDGE_HISTORY);
            }
        }
        self.owner
            .read_with(cx, |app, _| {
                if app.navigation.repo() != Some(&self.repo) {
                    return Some(crate::i18n::review::SELECTED_REPOSITORY_CHANGED);
                }
                app.refusal(&self.repo, Kind::Replay)
            })
            .unwrap_or(Some(operations_text::REPOSITORY_MISSING))
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.plan.clone() else {
            return;
        };
        if self.dialog.is_none() || self.blocked(cx).is_some() {
            return;
        }
        self.close(window, cx);
        let _ = self.owner.update(cx, |app, cx| {
            app.act(
                self.repo.clone(),
                Action::Replay(plan, self.order.clone()),
                window,
                cx,
            )
        });
    }
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().gap_2().text_sm();
        if self.target.is_some() {
            body = body.child(h_flex().gap_1().children(
                [Operation::CherryPick, Operation::Revert, Operation::Rebase].map(|op| {
                    choice(op.label(), op == self.op, cx)
                        .on_click(cx.listener(move |this, _, _, cx| this.choose(op, cx)))
                }),
            ));
        }
        if let Some(plan) = &self.plan {
            let state = plan.status();
            let branch = state.branch.label();
            let tip = state
                .branch
                .oid
                .as_deref()
                .and_then(|s| s.get(..7))
                .unwrap_or("unborn");
            let name = match state.ongoing {
                Some(Ongoing::CherryPick { .. }) => "cherry-pick",
                Some(Ongoing::Revert { .. }) => "revert",
                _ => "rebase",
            };
            let text = match self.op {
                Operation::CherryPick => {
                    format!("Apply this commit to {branch} ({tip}) as a new commit.")
                }
                Operation::Revert => {
                    format!("Create a new commit on {branch} ({tip}) reversing this change.")
                }
                Operation::Rebase => format!(
                    "Rewrite {branch} ({tip}) starting at the selected commit. The proposed order runs from top to bottom."
                ),
                Operation::Continue => format!(
                    "Continue the {name} at {tip} with {} staged files.",
                    state.staged.len()
                ),
                Operation::Abort => format!(
                    "Abort the {name} at {tip} and restore the previous state. Staged changes and conflict resolutions can be lost."
                ),
            };
            body = body.child(text);
            let mut rows = v_flex()
                .id("history-preview")
                .max_h(px(270.))
                .overflow_y_scroll()
                .gap_1();
            for (pos, &ix) in self.order.iter().enumerate() {
                let commit = &plan.commits()[ix];
                let mut row = h_flex()
                    .gap_2()
                    .child(crate::components::short_hash(&commit.oid, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(commit.subject.clone()),
                    );
                if self.op == Operation::Rebase {
                    for (label, other) in [
                        ("↑", pos.checked_sub(1)),
                        ("↓", (pos + 1 < self.order.len()).then_some(pos + 1)),
                    ] {
                        row = row.child(button((label, ix), label, other.is_some(), cx).when_some(
                            other,
                            |b, other| {
                                b.on_click(cx.listener(move |this, _, _, cx| {
                                    this.order.swap(pos, other);
                                    this.accepted = false;
                                    cx.notify();
                                }))
                            },
                        ));
                    }
                    row = row.child(
                        button(("drop", ix), operations_text::DROP, true, cx).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.order.retain(|&item| item != ix);
                                this.accepted = false;
                                cx.notify();
                            }),
                        ),
                    );
                }
                rows = rows.child(row);
            }
            for (ix, commit) in plan
                .commits()
                .iter()
                .enumerate()
                .filter(|(ix, _)| !self.order.contains(ix))
            {
                rows = rows.child(
                    h_flex()
                        .gap_2()
                        .child(crate::components::short_hash(&commit.oid, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(cx.theme().danger)
                                .child(format!("Drop {}", commit.subject)),
                        )
                        .child(
                            button(("restore", ix), operations_text::RESTORE, true, cx).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    if !this.order.contains(&ix) {
                                        this.order.push(ix);
                                    }
                                    this.accepted = false;
                                    cx.notify();
                                }),
                            ),
                        ),
                );
            }
            for change in state.conflicts.iter().chain(&state.staged) {
                rows = rows.child(super::changes::describe(change));
            }
            body = body.child(rows);
            if plan.published() {
                let warning = operations_text::PUBLISHED_HISTORY;
                body = body
                    .child(div().text_color(cx.theme().warning).child(warning))
                    .child(h_flex().child(
                        choice(controls::I_UNDERSTAND_THE_RISK, self.accepted, cx).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.accepted = !this.accepted;
                                cx.notify();
                            }),
                        ),
                    ));
            }
        } else {
            body = body.child(
                self.problem
                    .clone()
                    .unwrap_or_else(|| operations_text::CHECKING_HISTORY.into()),
            );
        }
        let reason = self.blocked(cx);
        let enabled = self.plan.is_some() && reason.is_none();
        body.children(reason).child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(
                    button("cancel-history", crate::i18n::navigation::CANCEL, true, cx)
                        .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                )
                .child(
                    primary_button("apply-history", self.op.label(), enabled, cx)
                        .when(enabled, |b| {
                            b.on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
                        }),
                ),
        )
    }
}
