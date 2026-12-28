//! Satu pratinjau untuk pohon repo yang dipilih. Sesudah gagal atau berhenti,
//! pengguna harus meninjau rencana baru dari keadaan Git yang terbaru.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gitok_core::{GitError, RepoKind, RepoState, SyncPlan, SyncStep, Workspace};
use gpui_kit::{
    AppContext as _, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    component::{ActiveTheme as _, WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    Gitok,
    queue::{Action, Job, Kind},
    remotes::visible,
    repositories::short_path,
};
use crate::{
    components::{button, hint, primary_button},
    theme,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Reading,
    Review,
    Running,
    Stopped,
    Complete,
}

pub(super) struct SyncDialog {
    owner: WeakEntity<Gitok>,
    dialog: Option<DialogId>,
    root: PathBuf,
    plan: Option<Arc<SyncPlan>>,
    skipped: usize,
    phase: Phase,
    completed: usize,
    problem: Option<String>,
    load: Option<Task<()>>,
}

impl Gitok {
    pub(super) fn sync_root(&self) -> Option<&Path> {
        let all = self.project.workspace()?;
        let root = all.root_for(self.navigation.repo()?)?;
        all.repos
            .iter()
            .any(|repo| matches!(&repo.kind, RepoKind::Submodule { parent, .. } if parent == root))
            .then_some(root)
    }

    pub(super) fn review_sync(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_covered()
            || self.operations.is_closing()
            || window.has_active_dialog(cx)
            || self.sync_root() != Some(root)
        {
            return;
        }
        let owner = cx.entity();
        let view = cx.new(|cx: &mut Context<SyncDialog>| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            SyncDialog {
                owner: owner.downgrade(),
                dialog: None,
                root: root.to_owned(),
                plan: None,
                skipped: 0,
                phase: Phase::Reading,
                completed: 0,
                problem: None,
                load: None,
            }
        });
        self.sync_dialog = Some(view.downgrade());
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, cx| {
            let idle = content.read(cx).phase != Phase::Running;
            dialog
                .width(px(620.))
                .centered()
                .title("Smart Submodule Sync")
                .keyboard(idle)
                .close_button(idle)
                .overlay_closable(false)
                .child(content.clone())
        });
        view.update(cx, |dialog, cx| {
            dialog.dialog = Some(id);
            dialog.read_plan(cx);
        });
    }

    fn sync_refusal(&self, root: &Path, plan: &SyncPlan) -> Option<&'static str> {
        if self.is_covered()
            || self.sync_root() != Some(root)
            || plan.repos().iter().any(|path| !self.project.contains(path))
        {
            return Some("The project changed. Refresh and reopen Smart Submodule Sync.");
        }
        plan.repos()
            .iter()
            .find_map(|path| self.refusal(path, Kind::SmartSync))
    }

    pub(super) fn sync_progress(
        &mut self,
        plan: &Arc<SyncPlan>,
        index: usize,
        error: Option<GitError>,
        more: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(view) = self.sync_dialog.as_ref().and_then(WeakEntity::upgrade) {
            view.update(cx, |dialog, cx| {
                if !dialog
                    .plan
                    .as_ref()
                    .is_some_and(|shown| Arc::ptr_eq(shown, plan))
                {
                    return;
                }
                dialog.completed = index + usize::from(error.is_none());
                dialog.problem = error.map(|error| error.to_string());
                dialog.phase = if more {
                    Phase::Running
                } else if dialog.completed == plan.steps.len() {
                    Phase::Complete
                } else {
                    Phase::Stopped
                };
                cx.notify();
            });
        }
    }
}

impl SyncDialog {
    pub(super) fn read_plan(&mut self, cx: &mut Context<Self>) {
        if self.phase == Phase::Running || self.dialog.is_none() {
            return;
        }
        self.phase = Phase::Reading;
        self.plan = None;
        self.problem = None;
        self.completed = 0;
        self.skipped = 0;
        let root = self.root.clone();
        self.load = Some(cx.spawn(async move |view, cx| {
            let result = cx
                .background_spawn(async move {
                    // Jangan biarkan Git naik ke repo lain bila .git hilang.
                    let all = Workspace::open_many(&[root])?;
                    let skipped = all
                        .repos
                        .iter()
                        .filter(|repo| repo.state == RepoState::Uninitialized)
                        .count();
                    gitok_core::plan_submodule_sync(&all).map(|plan| (plan, skipped))
                })
                .await;
            let _ = view.update(cx, |dialog, cx| {
                match result {
                    Ok((plan, skipped)) => {
                        dialog.plan = Some(Arc::new(plan));
                        dialog.skipped = skipped;
                        dialog.phase = Phase::Review;
                    }
                    Err(error) => {
                        dialog.phase = Phase::Stopped;
                        dialog.problem = Some(error.to_string());
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.plan.clone() else {
            return;
        };
        if self.dialog.is_none() || self.phase != Phase::Review || plan.is_empty() {
            return;
        }
        let started = self.owner.update(cx, |app, cx| {
            if app.sync_refusal(&self.root, &plan).is_some() {
                return false;
            }
            let repo = plan.steps[0].repo().to_owned();
            app.clear_news();
            let lane =
                app.operations
                    .enqueue(Job::batch(&self.root, repo, Action::SmartSync(plan, 0)));
            app.work(lane, window, cx);
            true
        });
        if started.unwrap_or(false) {
            self.phase = Phase::Running;
        }
        cx.notify();
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.phase != Phase::Running
            && let Some(id) = self.dialog.take()
        {
            window.close_dialog_by_id(id, cx);
        }
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn report(&self) -> Option<(usize, usize, Option<&str>)> {
        if self.phase == Phase::Reading {
            return None;
        }
        Some((
            self.completed,
            self.plan.as_ref().map_or(0, |plan| plan.steps.len()),
            self.problem.as_deref(),
        ))
    }

    pub(super) fn compare_pointer(
        &mut self,
        index: usize,
        line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.phase != Phase::Review || self.dialog.is_none() {
            return;
        }
        let Some(step @ SyncStep::CommitPointers { pointers, .. }) =
            self.plan.as_ref().and_then(|plan| plan.steps.get(index))
        else {
            return;
        };
        let Some(pointer) = pointers.get(line) else {
            return;
        };
        if pointer.follows_commit() {
            return;
        }
        let repo = step.repo().join(&pointer.path);
        let (from, to) = (pointer.recorded.clone(), pointer.oid.clone());
        self.phase = Phase::Reading;
        self.problem = None;
        self.load = Some(cx.spawn_in(window, async move |view, cx| {
            let child = repo.clone();
            let result = cx
                .background_spawn(async move { gitok_core::Comparison::read(&child, &from, &to) })
                .await;
            let _ = view.update_in(cx, |dialog, window, cx| {
                if dialog.dialog.is_none() {
                    return;
                }
                dialog.phase = Phase::Review;
                match result {
                    Ok(pair) => {
                        dialog.close(window, cx);
                        let _ = dialog.owner.update(cx, |app, cx| {
                            app.compare_child(repo, Arc::new(pair), window, cx)
                        });
                    }
                    Err(err) => dialog.problem = Some(err.to_string()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn row(&self, index: usize, step: &SyncStep, cx: &Context<Self>) -> Div {
        let dim = cx.theme().muted_foreground;
        let (state, color) = if index < self.completed {
            ("Done", cx.theme().success)
        } else if index == self.completed && self.phase == Phase::Running {
            ("Running", cx.theme().info)
        } else if index == self.completed && self.phase == Phase::Stopped && self.problem.is_some()
        {
            ("Stopped", cx.theme().danger)
        } else {
            ("Pending", dim)
        };
        let name = match step.repo().strip_prefix(&self.root) {
            Ok(path) if !path.as_os_str().is_empty() => path.display().to_string(),
            _ => super::chooser::project_name(&self.root),
        };
        let review = step.review();
        let branch = review.branch();
        let mut details = Vec::new();
        if let Some(app) = self.owner.upgrade()
            && let Some(warning) = app.read(cx).identity_difference(review.identity())
        {
            details.push(warning);
        }
        let mut comparisons = Vec::new();
        let title = match step {
            SyncStep::CommitPointers {
                message, pointers, ..
            } => {
                details.push(message.clone());
                for (line, pointer) in pointers.iter().enumerate() {
                    if self.phase == Phase::Review && !pointer.follows_commit() {
                        comparisons.push(
                            button(
                                format!("sync-compare-{index}-{line}"),
                                format!("Compare {}", pointer.path.display()),
                                true,
                                cx,
                            )
                            .on_click(cx.listener(
                                move |dialog, _, window, cx| {
                                    dialog.compare_pointer(index, line, window, cx)
                                },
                            )),
                        );
                    }
                    let target = match pointer.child().created() {
                        Some(oid) => short(oid),
                        None if pointer.follows_commit() => "new pointer commit",
                        None => short(&pointer.oid),
                    };
                    details.push(format!(
                        "{} ({})   {} → {target}",
                        pointer.path.display(),
                        pointer.child().branch(),
                        short(&pointer.recorded)
                    ));
                }
                format!("Commit pointers · {name} · {branch}")
            }
            SyncStep::Push {
                target,
                after_commit,
                ..
            } => {
                let remote = review.remote();
                let address = visible(remote.push.as_deref().unwrap_or(&remote.fetch));
                let tip = match review.created() {
                    Some(oid) => short(oid),
                    None if *after_commit => "new pointer commit",
                    None => short(&target.commit),
                };
                details.push(format!("{tip} → {address}"));
                details.extend(review.outgoing().iter().cloned());
                let more = (review.ahead() as usize).saturating_sub(review.outgoing().len());
                if more > 0 {
                    details.push(format!("… and {more} earlier commits"));
                }
                format!(
                    "Push · {name} · {branch} → {}/{}",
                    remote.name,
                    review.remote_branch()
                )
            }
        };
        v_flex()
            .flex_none()
            .gap_1()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_2()
                    .child(div().text_color(dim).child(format!("{}.", index + 1)))
                    .child(hint(
                        div()
                            .id(("sync-title", index))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(title.clone()),
                        title,
                    ))
                    .child(
                        div()
                            .flex_none()
                            .text_size(theme::SMALL)
                            .text_color(color)
                            .child(state),
                    ),
            )
            .child(
                v_flex()
                    .pl_5()
                    .text_color(dim)
                    .text_size(theme::MEDIUM)
                    .children(details.into_iter().enumerate().map(|(line, text)| {
                        hint(
                            div()
                                .id(format!("sync-{index}-{line}"))
                                .truncate()
                                .child(text.clone()),
                            text,
                        )
                    }))
                    .children(comparisons),
            )
    }
}

fn short(oid: &str) -> &str {
    oid.get(..8).unwrap_or(oid)
}

impl Render for SyncDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let path = short_path(&self.root);
        let dim = cx.theme().muted_foreground;
        let mut body = v_flex().gap_2().text_sm().child(hint(
            div().id("sync-root").truncate().child(path.clone()),
            path,
        ));
        let mut footer = h_flex().gap_2();
        let mut summary = String::new();
        if let Some(plan) = &self.plan {
            let count = plan.steps.len();
            let mut help = if plan.is_empty() {
                "No pending pointer updates or pushes. Commit file changes separately.".to_owned()
            } else {
                "Review each branch, push address and change. Only submodule pointers will be committed. Other staged files and local edits stay in place.".to_owned()
            };
            if self.skipped > 0 {
                help.push_str(&format!(
                    " Uninitialized submodules skipped: {}.",
                    self.skipped
                ));
            }
            body = body.child(div().text_size(theme::MEDIUM).text_color(dim).child(help));
            if !plan.is_empty() {
                body = body.child(
                    div()
                        .id("sync-steps")
                        .max_h(px(284.))
                        .overflow_y_scroll()
                        .pr(theme::GUTTER)
                        .children(
                            plan.steps
                                .iter()
                                .enumerate()
                                .map(|(index, step)| self.row(index, step, cx)),
                        ),
                );
                summary = match self.phase {
                    Phase::Review if count == 1 => "1 step to review".to_owned(),
                    Phase::Review => format!("{count} steps to review"),
                    Phase::Running => format!("Step {} of {count}", self.completed + 1),
                    Phase::Complete if count == 1 => "1 step completed".to_owned(),
                    Phase::Complete => format!("All {count} steps completed"),
                    _ => format!(
                        "{} completed · {} remaining",
                        self.completed,
                        count - self.completed
                    ),
                };
            }
        } else if self.phase == Phase::Reading {
            body = body.child("Reading repositories and push destinations…");
        }
        if let Some(problem) = &self.problem {
            body = body.child(
                div()
                    .id("sync-error")
                    .max_h(px(82.))
                    .overflow_y_scroll()
                    .text_color(cx.theme().danger)
                    .text_size(theme::MEDIUM)
                    .child(problem.clone()),
            );
        }
        footer = footer.child(
            div()
                .flex_1()
                .text_size(theme::MEDIUM)
                .text_color(dim)
                .child(summary),
        );
        if self.phase == Phase::Running {
            let step = &self.plan.as_ref().unwrap().steps[self.completed];
            let path = step.repo().to_owned();
            let can_stop = self
                .owner
                .read_with(cx, |app, _| {
                    app.operations
                        .active()
                        .any(|job| job.repo == path && job.can_cancel())
                })
                .unwrap_or(false);
            let label = match step {
                SyncStep::CommitPointers { .. } => "Stop after commit",
                SyncStep::Push { .. } => "Stop",
            };
            footer = footer.child(button("stop-sync", label, can_stop, cx).when(
                can_stop,
                |item| {
                    item.on_click(cx.listener(move |this, _, _, cx| {
                        let _ = this.owner.update(cx, |app, cx| {
                            app.operations.cancel(&path);
                            cx.notify();
                        });
                    }))
                },
            ));
        } else {
            let label = if self.phase == Phase::Review
                && self.plan.as_ref().is_some_and(|plan| !plan.is_empty())
            {
                "Cancel"
            } else {
                "Close"
            };
            footer = footer.child(
                button("close-sync", label, true, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            );
            if self.phase == Phase::Stopped {
                let label = if self.plan.is_none() {
                    "Read again"
                } else {
                    "Review remaining steps"
                };
                footer = footer.child(
                    primary_button("review-sync", label, true, cx)
                        .on_click(cx.listener(|this, _, _, cx| this.read_plan(cx))),
                );
            } else if self.phase == Phase::Review
                && let Some(plan) = &self.plan
                && !plan.is_empty()
            {
                let blocked = self
                    .owner
                    .read_with(cx, |app, _| app.sync_refusal(&self.root, plan))
                    .unwrap_or(Some("Repository unavailable"));
                if let Some(reason) = blocked {
                    body = body.child(
                        div()
                            .text_size(theme::MEDIUM)
                            .text_color(cx.theme().warning)
                            .child(reason),
                    );
                }
                let label = if plan
                    .steps
                    .iter()
                    .any(|step| matches!(step, SyncStep::CommitPointers { .. }))
                {
                    "Commit pointers and push"
                } else {
                    "Push commits"
                };
                footer = footer.child(
                    primary_button("run-sync", label, blocked.is_none(), cx).when(
                        blocked.is_none(),
                        |item| {
                            item.on_click(
                                cx.listener(|this, _, window, cx| this.submit(window, cx)),
                            )
                        },
                    ),
                );
            }
        }
        body.child(footer)
    }
}
