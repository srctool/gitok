//! Tindakan yang mengubah riwayat selalu memakai pratinjau dari repo terpilih.
use super::{
    Gitok,
    queue::{Action, Kind},
};
use crate::components::{button, choice, choice_with_id, primary_button};
use crate::i18n::controls;
use crate::i18n::operations as operations_text;
use crate::i18n::replay as messages;
use gitok_core::{Ongoing, Operation, RebaseAction as Step, Replay};
use gpui_kit::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{ActiveTheme as _, WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};
use gpui_kit::{
    Entity,
    component::input::{Textarea, TextareaState},
};
use std::{path::PathBuf, sync::Arc};

pub(super) struct Preview {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    target: Option<String>,
    op: Operation,
    pub(super) plan: Option<Arc<Replay>>,
    pub(super) order: Vec<usize>,
    actions: Vec<Step>,
    edits: std::collections::HashMap<usize, Entity<TextareaState>>,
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
        self.open_history_preview(op, None, window, cx);
    }

    pub(super) fn open_history_preview(
        &mut self,
        op: Operation,
        autosquash: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return;
        }
        let Some(repo) = self.selected_repo() else {
            return;
        };
        let title = messages::history(&repo.name());
        let auto = autosquash.is_some();
        let target = match op {
            Operation::Rebase if auto => autosquash,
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
                actions: vec![],
                edits: Default::default(),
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
            view.load_plan(op, auto, cx);
        });
    }
}

impl Preview {
    pub(super) fn choose(&mut self, op: Operation, cx: &mut Context<Self>) {
        self.load_plan(op, false, cx);
    }

    fn load_plan(&mut self, op: Operation, auto: bool, cx: &mut Context<Self>) {
        self.op = op;
        self.plan = None;
        self.accepted = false;
        self.problem = None;
        self.order.clear();
        self.actions.clear();
        self.edits.clear();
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
                        if auto {
                            (view.order, view.actions) = plan.autosquash();
                        } else {
                            view.order = (0..plan.commits().len()).collect();
                            view.actions = vec![Step::Pick; view.order.len()];
                        }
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

    pub(super) fn set_step(
        &mut self,
        ix: usize,
        step: Step,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(plan) = &self.plan else { return };
        if ix >= self.actions.len() || self.op != Operation::Rebase {
            return;
        }
        if matches!(step, Step::Reword(_)) && !self.edits.contains_key(&ix) {
            let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6));
            input.update(cx, |field, cx| {
                field.set_value(plan.messages()[ix].clone(), window, cx)
            });
            cx.observe(&input, |view, _, cx| {
                view.accepted = false;
                cx.notify()
            })
            .detach();
            self.edits.insert(ix, input);
        }
        self.actions[ix] = step;
        self.accepted = false;
        cx.notify();
    }

    fn steps(&self, cx: &Context<Self>) -> Vec<Step> {
        self.actions
            .iter()
            .enumerate()
            .map(|(ix, step)| match step {
                Step::Reword(_) => Step::Reword(self.edits[&ix].read(cx).value().to_string()),
                _ => step.clone(),
            })
            .collect()
    }

    fn blocked(&self, cx: &Context<Self>) -> Option<&'static str> {
        let plan = self.plan.as_ref()?;
        if self.op == Operation::Rebase {
            if self.order.is_empty() {
                return Some(operations_text::KEEP_ONE_COMMIT);
            }
            if self.actions[self.order[0]].folds() {
                return Some(messages::FIRST);
            }
            let steps = self.steps(cx);
            if self
                .order
                .iter()
                .any(|&i| matches!(&steps[i],Step::Reword(text) if text.trim().is_empty()))
            {
                return Some(messages::REQUIRED);
            }
            if self.order.iter().copied().eq(0..plan.commits().len())
                && steps.iter().enumerate().all(|(i, step)| {
                    *step == Step::Pick
                        || matches!(step,Step::Reword(msg) if msg==&plan.messages()[i])
                })
            {
                return Some(messages::NO_CHANGES);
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
        let steps = self.steps(cx);
        self.close(window, cx);
        let _ = self.owner.update(cx, |app, cx| {
            app.act(
                self.repo.clone(),
                Action::Replay(plan, self.order.clone(), steps),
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
                    choice_with_id(op.label(), messages::label(op), op == self.op, cx)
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
                .unwrap_or(messages::UNBORN);
            let name = match state.ongoing {
                Some(Ongoing::CherryPick { .. }) => messages::CHERRY_PICK,
                Some(Ongoing::Revert { .. }) => messages::REVERT,
                _ => messages::REBASE,
            };
            let text = match self.op {
                Operation::CherryPick => messages::cherry_pick(&branch, tip),
                Operation::Revert => messages::revert(&branch, tip),
                Operation::Rebase => messages::rebase(&branch, tip),
                Operation::Continue => messages::continue_operation(name, tip, state.staged.len()),
                Operation::Abort => messages::abort(name, tip),
            };
            body = body.child(text);
            if self.op == Operation::Rebase {
                let auto = button("autosquash", messages::AUTOSQUASH, true, cx).on_click(
                    cx.listener(|view, _, _, cx| {
                        if let Some(plan) = &view.plan {
                            (view.order, view.actions) = plan.autosquash();
                            view.accepted = false;
                            cx.notify();
                        }
                    }),
                );
                body = body.child(crate::components::hint(auto, messages::AUTO_HINT));
            }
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
                if self.op == Operation::Rebase {
                    let choices = [
                        Step::Pick,
                        Step::Squash,
                        Step::Fixup,
                        Step::Reword(String::new()),
                        Step::Edit,
                    ];
                    rows = rows.child(h_flex().flex_wrap().gap_1().children(
                        choices.into_iter().enumerate().map(|(n, step)| {
                            let selected = std::mem::discriminant(&self.actions[ix])
                                == std::mem::discriminant(&step);
                            choice_with_id(
                                ("replay-action", ix * 5 + n),
                                messages::ACTIONS[n],
                                selected,
                                cx,
                            )
                            .on_click(cx.listener(
                                move |view, _, window, cx| {
                                    view.set_step(ix, step.clone(), window, cx)
                                },
                            ))
                        }),
                    ));
                    rows = match &self.actions[ix] {
                        Step::Reword(_) => rows.child(
                            Textarea::new(&self.edits[&ix])
                                .aria_label(messages::REWORD)
                                .text_sm(),
                        ),
                        Step::Edit => rows.child(messages::EDIT_HINT),
                        Step::Fixup => rows.child(messages::FIXUP_HINT),
                        Step::Squash => rows
                            .child(messages::SQUASH_HINT)
                            .child(plan.messages()[ix].clone()),
                        Step::Pick => rows.children(
                            plan.messages()[ix]
                                .split_once('\n')
                                .map(|(_, body)| body.trim().to_owned()),
                        ),
                    };
                }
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
                                .child(messages::drop_commit(&commit.subject)),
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
                    primary_button("apply-history", messages::label(self.op), enabled, cx)
                        .when(enabled, |b| {
                            b.on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
                        }),
                ),
        )
    }
}
