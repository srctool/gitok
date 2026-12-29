use super::*;
use crate::{components::choice_with_id, i18n::workspace_branch as text};
use gitok_core::{BranchIntent, BranchPlan, Head};
use std::sync::{Arc, OnceLock};

enum State {
    Pick(bool),
    Blocked(String),
    Ready(Arc<BranchPlan>),
    Submitted(Arc<OnceLock<Result<(), String>>>),
}

impl State {
    fn unfinished(&self) -> bool {
        match self {
            Self::Pick(selected) => *selected,
            Self::Submitted(result) => matches!(result.get(), Some(Err(_))),
            _ => true,
        }
    }
    fn label(&self) -> &str {
        match self {
            Self::Pick(_) => "",
            Self::Blocked(e) => e,
            Self::Ready(plan) if plan.already_current() => text::CURRENT,
            Self::Ready(_) => text::READY,
            Self::Submitted(result) => match result.get() {
                None => text::RUNNING,
                Some(Ok(())) => text::DONE,
                Some(Err(e)) => e,
            },
        }
    }
}

struct Row {
    path: PathBuf,
    source: String,
    state: State,
}

fn source(status: &gitok_core::RepoStatus) -> String {
    let head = match &status.branch.head {
        Head::Branch(name) => name,
        Head::Detached => history_text::DETACHED,
    };
    text::source(head, status.changed_path_count())
}

pub(in crate::app) struct Review {
    owner: WeakEntity<Gitok>,
    rows: Vec<Row>,
    input: Entity<InputState>,
    intent: BranchIntent,
    destination: Option<String>,
    loading: bool,
    submitted: bool,
}

impl Gitok {
    pub(in crate::app) fn workspace_branch(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Review>> {
        if window.has_active_dialog(cx) {
            return None;
        }
        let rows = self
            .project
            .workspace()?
            .repos
            .iter()
            .filter_map(|repo| {
                Some(Row {
                    path: repo.path.clone(),
                    source: source(repo.status()?),
                    state: State::Pick(self.navigation.repo() == Some(&repo.path)),
                })
            })
            .collect();
        let owner = cx.entity();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(review_text::BRANCH_NAME));
        let view = cx.new(|cx| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            cx.observe(&input, |_, _, cx| cx.notify()).detach();
            Review {
                owner: owner.downgrade(),
                rows,
                input,
                intent: BranchIntent::Create,
                destination: None,
                loading: false,
                submitted: false,
            }
        });
        let content = view.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(text::TITLE)
                .centered()
                .width(px(650.))
                .child(content.clone())
        });
        Some(view)
    }
}

impl Review {
    fn running(&self) -> bool {
        self.rows
            .iter()
            .any(|r| matches!(&r.state, State::Submitted(result) if result.get().is_none()))
    }

    pub(in crate::app) fn review(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.running() {
            return;
        }
        let name = self
            .destination
            .clone()
            .unwrap_or_else(|| typed(&self.input, cx));
        let paths: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.state.unfinished())
            .map(|(i, r)| (i, r.path.clone()))
            .collect();
        if name.is_empty() || paths.is_empty() {
            return;
        }
        self.destination = Some(name.clone());
        self.loading = true;
        let intent = self.intent;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let plans = cx
                .background_spawn(async move {
                    paths
                        .into_iter()
                        .map(|(i, path)| (i, BranchPlan::review(&path, &name, intent)))
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                for (i, plan) in plans {
                    let row = &mut view.rows[i];
                    row.state = match plan {
                        Ok(plan) => {
                            row.source = source(plan.source());
                            State::Ready(Arc::new(plan))
                        }
                        Err(e) => State::Blocked(e.to_string()),
                    };
                }
                view.loading = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.running() {
            return;
        }
        let _ = self.owner.update(cx, |app, cx| {
            for row in &mut self.rows {
                let State::Ready(plan) = &row.state else {
                    continue;
                };
                let result = Arc::new(OnceLock::new());
                let action = Action::WorkspaceBranch(plan.clone(), result.clone());
                if app
                    .project
                    .workspace()
                    .and_then(|w| w.root_for(&row.path))
                    .is_none()
                {
                    row.state = State::Blocked(text::MOVED.into());
                } else if let Some(reason) = app.refusal_of(&row.path, &action) {
                    row.state = State::Blocked(reason.into());
                } else {
                    row.state = State::Submitted(result);
                    app.act(row.path.clone(), action, window, cx);
                }
            }
        });
        self.submitted = true;
        cx.notify();
    }
}

impl Render for Review {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().gap_2().text_sm();
        if self.loading {
            return body.child(controls::LOADING);
        }
        let mut list = v_flex()
            .id("workspace-branch-list")
            .gap_2()
            .max_h(window.viewport_size().height * 0.48)
            .overflow_y_scroll();
        let creating = self.intent == BranchIntent::Create;
        if let Some(name) = &self.destination {
            body = body.child(format!(
                "{} → {name}",
                if creating { text::CREATE } else { text::SWITCH }
            ));
        } else {
            body = body.child(Input::new(&self.input)).child(
                h_flex()
                    .gap_2()
                    .child(
                        choice_with_id("create", text::CREATE, creating, cx).on_click(cx.listener(
                            |v, _, _, cx| {
                                v.intent = BranchIntent::Create;
                                cx.notify()
                            },
                        )),
                    )
                    .child(
                        choice_with_id("switch", text::SWITCH, !creating, cx).on_click(
                            cx.listener(|v, _, _, cx| {
                                v.intent = BranchIntent::Switch;
                                cx.notify()
                            }),
                        ),
                    ),
            );
        }
        for (i, row) in self.rows.iter().enumerate() {
            let path = row.path.display().to_string();
            if self.destination.is_none() {
                list = list.child(h_flex().child(
                    choice_with_id(("repo", i), path, row.state.unfinished(), cx).on_click(
                        cx.listener(move |v, _, _, cx| {
                            let state = &mut v.rows[i].state;
                            *state = State::Pick(!state.unfinished());
                            cx.notify();
                        }),
                    ),
                ));
            } else if !matches!(row.state, State::Pick(false)) {
                list = list
                    .child(path)
                    .child(format!("{} · {}", row.source, row.state.label()));
            }
        }
        let pending = self.rows.iter().any(|r| r.state.unfinished());
        let ready = self.rows.iter().any(|r| matches!(r.state, State::Ready(_)));
        let mut buttons = h_flex().justify_end().gap_2();
        if self.destination.is_some() && !self.submitted {
            buttons = buttons.child(button("edit", text::EDIT, true, cx).on_click(cx.listener(
                |v, _, _, cx| {
                    for row in &mut v.rows {
                        row.state = State::Pick(row.state.unfinished());
                    }
                    v.destination = None;
                    cx.notify();
                },
            )));
        }
        if ready {
            buttons = buttons.child(
                primary_button("apply", text::APPLY, true, cx)
                    .on_click(cx.listener(|v, _, w, cx| v.submit(w, cx))),
            );
        } else if pending && !self.running() {
            let label = if self.destination.is_some() {
                text::RETRY
            } else {
                text::REVIEW
            };
            buttons = buttons.child(
                primary_button("review", label, !typed(&self.input, cx).is_empty(), cx)
                    .on_click(cx.listener(|v, _, _, cx| v.review(cx))),
            );
        }
        body.child(list).child(buttons)
    }
}

#[cfg(not(feature = "production"))]
impl Review {
    pub(in crate::app) fn select_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value("topic", window, cx));
        for row in &mut self.rows {
            row.state = State::Pick(true);
        }
    }
    pub(in crate::app) fn ready_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| matches!(r.state, State::Ready(_)))
            .count()
    }
}
