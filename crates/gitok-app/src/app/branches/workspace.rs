use super::*;
use crate::settings::BranchSet;
use crate::{components::choice_with_id, i18n::workspace_branch as text};
use gitok_core::{BranchIntent, BranchPlan, Head};
use std::collections::BTreeMap;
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
    current: Option<String>,
    target: Option<String>,
    state: State,
}

fn source(status: &gitok_core::RepoStatus) -> String {
    let head = match &status.branch.head {
        Head::Branch(name) => name,
        Head::Detached => history_text::DETACHED,
    };
    text::source(head, status.changed_path_count())
}

fn current(status: &gitok_core::RepoStatus) -> Option<String> {
    match &status.branch.head {
        Head::Branch(name) if status.branch.oid.is_some() => Some(name.clone()),
        _ => None,
    }
}

fn selection(app: &Gitok) -> Vec<Row> {
    app.project
        .workspace()
        .into_iter()
        .flat_map(|w| &w.repos)
        .filter_map(|repo| {
            let status = repo.status()?;
            Some(Row {
                path: repo.path.clone(),
                source: source(status),
                current: current(status),
                target: None,
                state: State::Pick(app.navigation.repo() == Some(&repo.path)),
            })
        })
        .collect()
}

pub(in crate::app) struct Review {
    owner: WeakEntity<Gitok>,
    rows: Vec<Row>,
    input: Entity<InputState>,
    task: Entity<InputState>,
    session: Arc<()>,
    scope: Option<String>,
    sets: BTreeMap<String, BranchSet>,
    choosing_set: bool,
    remove: Option<String>,
    notice: Option<String>,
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
        self.project.workspace()?;
        let rows = selection(self);
        let scope = self.settings_scope();
        let sets = scope
            .as_deref()
            .and_then(|s| self.settings.branch_sets(s))
            .cloned()
            .unwrap_or_default();
        let task = cx.new(|cx| InputState::new(window, cx).placeholder(text::TASK));
        let owner = cx.entity();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(review_text::BRANCH_NAME));
        let view = cx.new(|cx| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            cx.observe(&input, |_, _, cx| cx.notify()).detach();
            cx.observe(&task, |_, _, cx| cx.notify()).detach();
            Review {
                session: self.project.session.clone(),
                scope,
                sets,
                task,
                choosing_set: false,
                remove: None,
                notice: None,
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
    fn same_workspace(&self, app: &Gitok) -> bool {
        Arc::ptr_eq(&self.session, &app.project.session) && self.scope == app.settings_scope()
    }

    pub(in crate::app) fn save_set(&mut self, cx: &mut Context<Self>) {
        let name = typed(&self.task, cx);
        let result = self.owner.update(cx, |app, _| {
            let scope = self
                .scope
                .as_deref()
                .filter(|_| self.same_workspace(app))
                .ok_or(text::MOVED)?;
            let branches = self
                .rows
                .iter()
                .filter(|row| row.state.unfinished())
                .map(|row| {
                    let branch = row.current.clone().ok_or(text::INVALID)?;
                    let status = app
                        .project
                        .workspace()
                        .and_then(|w| w.find(&row.path))
                        .and_then(|repo| repo.status())
                        .ok_or(text::MOVED)?;
                    if current(status).as_ref() != Some(&branch) {
                        return Err(text::STALE);
                    }
                    Ok((row.path.clone(), branch))
                })
                .collect::<Result<BranchSet, _>>()?;
            app.settings
                .save_branch_set(scope, &name, branches.clone())?;
            Ok::<_, String>(branches)
        });
        self.notice = Some(match result {
            Ok(Ok(branches)) => {
                self.sets.insert(name, branches);
                text::SAVED.into()
            }
            Ok(Err(e)) => e,
            Err(_) => text::MOVED.into(),
        });
        self.remove = None;
        cx.notify();
    }

    fn remove_set(&mut self, name: &str, cx: &mut Context<Self>) {
        self.notice = None;
        if self.remove.as_deref() == Some(name) {
            let result = self.owner.update(cx, |app, _| {
                let scope = self
                    .scope
                    .as_deref()
                    .filter(|_| self.same_workspace(app))
                    .ok_or(text::MOVED)?;
                app.settings.remove_branch_set(scope, name)
            });
            match result {
                Ok(Ok(())) => {
                    self.sets.remove(name);
                }
                Ok(Err(e)) => self.notice = Some(e),
                Err(_) => self.notice = Some(text::MOVED.into()),
            }
            self.remove = None;
        } else {
            self.remove = Some(name.into());
        }
        cx.notify();
    }

    pub(in crate::app) fn review_set(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(branches) = self.sets.get(name).filter(|b| !b.is_empty()) else {
            return;
        };
        if self.loading || self.running() || self.destination.is_some() {
            return;
        }
        self.rows = branches
            .iter()
            .map(|(path, branch)| Row {
                path: path.clone(),
                source: String::new(),
                current: None,
                target: Some(branch.clone()),
                state: State::Pick(true),
            })
            .collect();
        self.remove = None;
        self.notice = None;
        self.choosing_set = true;
        self.destination = Some(name.to_owned());
        self.review(cx);
    }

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
        if name.is_empty() {
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let app = owner.read(cx);
        let same = self.same_workspace(app);
        let mut paths = Vec::new();
        for (i, row) in self
            .rows
            .iter_mut()
            .enumerate()
            .filter(|(_, r)| r.state.unfinished())
        {
            let status = app
                .project
                .workspace()
                .and_then(|w| w.find(&row.path))
                .and_then(|repo| repo.status());
            if let Some(status) = status.filter(|_| same) {
                row.source = source(status);
                paths.push((
                    i,
                    row.path.clone(),
                    row.target.clone().unwrap_or_else(|| name.clone()),
                ));
            } else {
                row.state = State::Blocked(text::MOVED.into());
            }
        }
        self.destination = Some(name);
        if paths.is_empty() {
            cx.notify();
            return;
        }
        self.loading = true;
        let intent = if self.choosing_set {
            BranchIntent::Switch
        } else {
            self.intent
        };
        cx.notify();
        cx.spawn(async move |this, cx| {
            let plans = cx
                .background_spawn(async move {
                    paths
                        .into_iter()
                        .map(|(i, path, name)| (i, BranchPlan::review(&path, &name, intent)))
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
        let _ = self.owner.clone().update(cx, |app, cx| {
            let same = self.same_workspace(app);
            for row in &mut self.rows {
                let State::Ready(plan) = &row.state else {
                    continue;
                };
                let result = Arc::new(OnceLock::new());
                let action = Action::WorkspaceBranch(plan.clone(), result.clone());
                if !same
                    || app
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
        let sets = self.choosing_set;
        if let Some(name) = &self.destination {
            let label = if sets {
                text::SETS
            } else if self.intent == BranchIntent::Create {
                text::CREATE
            } else {
                text::SWITCH
            };
            body = body.child(format!("{label} → {name}"));
        } else {
            let mut tabs = h_flex().gap_2();
            for (label, intent) in [
                (text::CREATE, Some(BranchIntent::Create)),
                (text::SWITCH, Some(BranchIntent::Switch)),
                (text::SETS, None),
            ] {
                let active = intent == (!sets).then_some(self.intent);
                tabs = tabs.child(
                    choice_with_id(label, label, active, cx).on_click(cx.listener(
                        move |v, _, _, cx| {
                            v.choosing_set = intent.is_none();
                            if let Some(intent) = intent {
                                v.intent = intent;
                            }
                            v.remove = None;
                            v.notice = None;
                            cx.notify();
                        },
                    )),
                );
            }
            body = body.child(tabs);
            if sets {
                if !self.sets.is_empty() {
                    list = list.child(text::REVIEW_SETS);
                }
                for (i, name) in self.sets.keys().enumerate() {
                    let task = name.clone();
                    let remove = name.clone();
                    let label = if self.remove.as_ref() == Some(name) {
                        text::CONFIRM
                    } else {
                        text::REMOVE
                    };
                    list =
                        list.child(
                            h_flex()
                                .gap_2()
                                .child(button(("task", i), name.clone(), true, cx).on_click(
                                    cx.listener(move |v, _, _, cx| v.review_set(&task, cx)),
                                ))
                                .child(button(("remove-task", i), label, true, cx).on_click(
                                    cx.listener(move |v, _, _, cx| v.remove_set(&remove, cx)),
                                )),
                        );
                }
                list = list.child(text::SELECT).child(Input::new(&self.task));
            } else {
                body = body.child(Input::new(&self.input));
            }
        }
        for (i, row) in self.rows.iter().enumerate() {
            let path = row.path.display().to_string();
            if self.destination.is_none() {
                let path = if sets {
                    format!("{path} · {}", row.source)
                } else {
                    path
                };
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
                let detail = match &row.target {
                    Some(target) => format!("{} → {target} · {}", row.source, row.state.label()),
                    None => format!("{} · {}", row.source, row.state.label()),
                };
                list = list.child(path).child(detail);
            }
        }
        let pending = self.rows.iter().any(|r| r.state.unfinished());
        let ready = self.rows.iter().any(|r| matches!(r.state, State::Ready(_)));
        let mut buttons = h_flex().justify_end().gap_2();
        if sets && self.destination.is_none() {
            if let Some(notice) = &self.notice {
                body = body.child(notice.clone());
            }
            let enabled = pending && !typed(&self.task, cx).is_empty();
            return body.child(list).child(
                buttons.child(
                    primary_button("save-set", text::SAVE, enabled, cx)
                        .on_click(cx.listener(|v, _, _, cx| v.save_set(cx))),
                ),
            );
        }
        if sets && !self.running() {
            buttons = buttons.child(button("back", text::BACK, true, cx).on_click(cx.listener(
                |v, _, _, cx| {
                    if let Some(owner) = v.owner.upgrade() {
                        v.rows = selection(owner.read(cx));
                        v.destination = None;
                        v.submitted = false;
                        cx.notify();
                    }
                },
            )));
        } else if !sets && self.destination.is_some() && !self.submitted {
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
            let label = if !sets {
                text::APPLY
            } else if self
                .rows
                .iter()
                .any(|r| matches!(r.state, State::Blocked(_)))
            {
                text::PARTIAL
            } else {
                text::ACTIVATE
            };
            buttons = buttons.child(
                primary_button("apply", label, true, cx)
                    .on_click(cx.listener(|v, _, w, cx| v.submit(w, cx))),
            );
        } else if pending && !self.running() {
            let label = if self.destination.is_some() {
                text::RETRY
            } else {
                text::REVIEW
            };
            buttons = buttons.child(
                primary_button(
                    "review",
                    label,
                    sets || !typed(&self.input, cx).is_empty(),
                    cx,
                )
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
    pub(in crate::app) fn save_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choosing_set = true;
        self.select_all(window, cx);
        self.task
            .update(cx, |input, cx| input.set_value("Login", window, cx));
        self.save_set(cx);
        assert_eq!(self.notice.as_deref(), Some(text::SAVED));
    }

    pub(in crate::app) fn blocked(&self, path: &std::path::Path) -> bool {
        self.rows
            .iter()
            .any(|r| r.path == path && matches!(r.state, State::Blocked(_)))
    }

    pub(in crate::app) fn ready_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| matches!(r.state, State::Ready(_)))
            .count()
    }
}
