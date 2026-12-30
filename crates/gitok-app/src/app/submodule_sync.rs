//! Satu pratinjau untuk pohon repo yang dipilih. Sesudah gagal atau berhenti,
//! pengguna harus meninjau rencana baru dari keadaan Git yang terbaru.

use crate::i18n::controls;
use crate::i18n::review as review_text;
use crate::i18n::workspace as workspace_text;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gitok_core::{
    GitError, PushReceipt, PushTarget, RepoKind, RepoState, SyncPlan, SyncStep, Workspace,
};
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
    Selecting,
    Reading,
    Review,
    Running,
    Stopped,
    Complete,
}

struct Pick {
    path: PathBuf,
    label: String,
    destinations: String,
    selected: bool,
    staged: bool,
    commit: bool,
}

pub(super) struct SyncDialog {
    picks: Option<Vec<Pick>>,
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
        if self.sync_root() == Some(root) {
            self.open_sync(root, None, window, cx);
        }
    }

    pub(super) fn workspace_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(all) = self.project.workspace() else {
            return;
        };
        let Some(current) = self.navigation.repo().cloned() else {
            return;
        };
        let picks = all
            .repos
            .iter()
            .filter_map(|repo| {
                let status = repo.status()?;
                let role = if repo.depth > 0 {
                    workspace_text::SUBMODULE
                } else {
                    review_text::REPOSITORY
                };
                Some(Pick {
                    path: repo.path.clone(),
                    label: workspace_text::sync_member(
                        role,
                        &status.branch.label(),
                        &short_path(&repo.path),
                    ),
                    destinations: workspace_text::destinations(
                        status.branch.upstream.as_deref().unwrap_or("—"),
                        status.branch.push_config.label().as_deref().unwrap_or("—"),
                        status.staged.len(),
                    ),
                    selected: repo.path == current,
                    staged: !status.staged.is_empty(),
                    commit: false,
                })
            })
            .collect();
        self.open_sync(&current, Some(picks), window, cx);
    }

    fn open_sync(
        &mut self,
        root: &Path,
        picks: Option<Vec<Pick>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_covered() || self.operations.is_closing() || window.has_active_dialog(cx) {
            return;
        }
        let title = if picks.is_some() {
            crate::i18n::navigation::SMART_WORKSPACE_SYNC
        } else {
            crate::i18n::navigation::SMART_SUBMODULE_SYNC
        };
        let owner = cx.entity();
        let view = cx.new(|cx: &mut Context<SyncDialog>| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            SyncDialog {
                picks,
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
                .title(title)
                .keyboard(idle)
                .close_button(idle)
                .overlay_closable(false)
                .child(content.clone())
        });
        view.update(cx, |dialog, cx| {
            dialog.dialog = Some(id);
            if dialog.picks.is_some() {
                dialog.phase = Phase::Selecting;
            } else {
                dialog.read_plan(cx);
            }
        });
    }

    fn sync_refusal(
        &self,
        root: &Path,
        plan: &SyncPlan,
        picks: Option<&[Pick]>,
    ) -> Option<&'static str> {
        if self.is_covered()
            || match picks {
                None => self.sync_root() != Some(root),
                Some(picks) => picks
                    .iter()
                    .any(|p| p.selected && !self.project.contains(&p.path)),
            }
            || plan.repos().iter().any(|path| !self.project.contains(path))
        {
            return Some(workspace_text::PROJECT_CHANGED);
        }
        plan.repos()
            .iter()
            .find_map(|path| self.refusal(path, Kind::SmartSync))
    }

    fn record_sync_receipt(&mut self, repo: PathBuf, target: PushTarget, receipt: PushReceipt) {
        if !self.project.contains(&repo) {
            return;
        }
        if receipt == PushReceipt::Found {
            self.project
                .problems
                .resolved(&repo, &Action::Push(target.clone()));
            if let Some(super::notice::Kind::Operation {
                repo: shown,
                push: Some(check),
                ..
            }) = self.notice.as_ref().map(|n| &n.kind)
                && shown == &repo
                && check.matches(&target)
            {
                self.notice = None;
            }
            self.confirmed_pushes.insert(repo, target);
        } else if self.confirmed_pushes.get(&repo) == Some(&target) {
            self.confirmed_pushes.remove(&repo);
        }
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
                if error.is_none()
                    && let SyncStep::CommitStaged { repo, .. } = &plan.steps[index]
                    && let Some(pick) = dialog
                        .picks
                        .as_mut()
                        .and_then(|picks| picks.iter_mut().find(|p| &p.path == repo))
                {
                    pick.commit = false;
                    pick.staged = false;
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
    pub(super) fn toggle(&mut self, ix: usize, commit: bool, cx: &mut Context<Self>) {
        if self.phase != Phase::Selecting {
            return;
        }
        if let Some(pick) = self.picks.as_mut().and_then(|p| p.get_mut(ix)) {
            if commit && pick.staged && pick.selected {
                pick.commit = !pick.commit;
            } else if !commit {
                pick.selected = !pick.selected;
                pick.commit = false;
            }
            cx.notify();
        }
    }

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
        let choices = self.picks.as_ref().map(|picks| {
            let selected = picks.iter().filter(|p| p.selected);
            let paths = selected.clone().map(|p| p.path.clone()).collect::<Vec<_>>();
            let commits = selected
                .filter(|p| p.commit)
                .map(|p| p.path.clone())
                .collect::<Vec<_>>();
            (paths, commits)
        });
        let owner = self.owner.clone();
        self.load = Some(cx.spawn(async move |view, cx| {
            let Ok((mut pending, confirmed)) = owner.read_with(cx, |app, _| {
                let mut pending = app.project.problems.pending_pushes();
                if let Some(failure) = &app.batch_failure
                    && let Some(saved) = failure.push.as_ref().and_then(|check| check.checkpoint())
                {
                    pending.entry(failure.repo.clone()).or_insert(saved);
                }
                (pending, app.confirmed_pushes.clone())
            }) else {
                return;
            };
            let result = cx
                .background_spawn(async move {
                    let (mut plan, skipped) = if let Some((paths, commits)) = choices {
                        (gitok_core::plan_workspace_sync(&paths, &commits)?, 0)
                    } else {
                        let all = Workspace::open_many(&[root])?;
                        let skipped = all
                            .repos
                            .iter()
                            .filter(|repo| repo.state == RepoState::Uninitialized)
                            .count();
                        (gitok_core::plan_submodule_sync(&all)?, skipped)
                    };
                    // Push All bisa sudah memverifikasi target sementara tracking ref masih lama.
                    for step in &plan.steps {
                        if let Some(target) = step.push_target()
                            && confirmed.get(step.repo()) == Some(&target)
                            && let Some(saved) = gitok_core::PushCheckpoint::capture(&target)
                        {
                            pending.entry(step.repo().to_owned()).or_insert(saved);
                        }
                    }
                    let mut verified = Vec::new();
                    for (path, saved) in pending {
                        if plan.repos().contains(&path)
                            && let Some((target, receipt)) = plan.recheck_push(&path, &saved)?
                        {
                            verified.push((path, target, receipt));
                        }
                    }
                    Ok::<_, GitError>((plan, skipped, verified))
                })
                .await;
            let _ = view.update(cx, |dialog, cx| {
                match result {
                    Ok((plan, skipped, verified)) => {
                        if !verified.is_empty() {
                            let _ = dialog.owner.update(cx, |app, cx| {
                                for (repo, target, receipt) in verified {
                                    app.record_sync_receipt(repo, target, receipt);
                                }
                                cx.notify();
                            });
                        }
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
            if app
                .sync_refusal(&self.root, &plan, self.picks.as_deref())
                .is_some()
            {
                return false;
            }
            let repo = plan.steps[0].repo().to_owned();
            app.clear_news();
            let lane = app.enqueue_job(Job::batch(&self.root, repo, Action::SmartSync(plan, 0)));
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
            (workspace_text::DONE, cx.theme().success)
        } else if index == self.completed && self.phase == Phase::Running {
            (review_text::RUNNING, cx.theme().info)
        } else if index == self.completed && self.phase == Phase::Stopped && self.problem.is_some()
        {
            (workspace_text::STOPPED, cx.theme().danger)
        } else {
            (workspace_text::PENDING, dim)
        };
        let name = if self.picks.is_some() {
            short_path(step.repo())
        } else {
            match step.repo().strip_prefix(&self.root) {
                Ok(path) if !path.as_os_str().is_empty() => path.display().to_string(),
                _ => super::chooser::project_name(&self.root),
            }
        };
        let review = step.review();
        let branch = review.branch();
        let mut details = Vec::new();
        if let Some(app) = self.owner.upgrade()
            && let Some(warning) = app
                .read(cx)
                .identity_difference(step.repo(), review.identity())
        {
            details.push(warning);
        }
        if let Some(owner) = self.owner.upgrade() {
            let app = owner.read(cx);
            let warning = match step {
                SyncStep::Push { target, .. } => app.push_warning(step.repo(), target),
                SyncStep::CommitPointers { .. } | SyncStep::CommitStaged { .. } => {
                    app.commit_warning(step.repo())
                }
                SyncStep::Pull { .. } => None,
            };
            details.extend(warning);
        }
        let mut comparisons = Vec::new();
        let title = match step {
            SyncStep::Pull { upstream, tip, .. } => {
                details.push(workspace_text::pull_detail(upstream, short(tip)));
                workspace_text::pull_step(&name, branch)
            }
            SyncStep::CommitStaged { plan, group, .. } => {
                details.push(workspace_text::push_target(
                    &group.message,
                    &review.remote().name,
                    review.remote_branch(),
                ));
                details.extend(plan.changes().iter().map(super::changes::describe));
                workspace_text::staged_step(&name, branch)
            }
            SyncStep::CommitPointers {
                message, pointers, ..
            } => {
                details.push(message.clone());
                for (line, pointer) in pointers.iter().enumerate() {
                    if self.phase == Phase::Review && !pointer.follows_commit() {
                        comparisons.push(
                            button(
                                format!("sync-compare-{index}-{line}"),
                                workspace_text::compare_pointer(pointer.path.display()),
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
                    if pointer.child().needs_fetch() {
                        details.push(workspace_text::fetch_confirmed(
                            pointer.path.display(),
                            &pointer.child().remote().name,
                            pointer.child().remote_branch(),
                        ));
                    }
                    let target = match pointer.child().created() {
                        Some(oid) => short(oid),
                        None if pointer.follows_commit() => workspace_text::NEW_POINTER,
                        None => short(&pointer.oid),
                    };
                    details.push(workspace_text::pointer_change(
                        &pointer.path,
                        pointer.child().branch(),
                        short(&pointer.recorded),
                        target,
                    ));
                }
                workspace_text::pointer_step(&name, branch)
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
                    None if *after_commit => workspace_text::NEW_POINTER,
                    None => short(&target.commit),
                };
                details.push(workspace_text::push_detail(tip, address));
                details.extend(review.outgoing().iter().cloned());
                let more = (review.ahead() as usize).saturating_sub(review.outgoing().len());
                if more > 0 {
                    details.push(workspace_text::earlier_commits(more));
                }
                workspace_text::push_step(&name, branch, &remote.name, review.remote_branch())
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
                    .child(
                        div()
                            .text_color(dim)
                            .child(workspace_text::step_number(index + 1)),
                    )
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
        let path = if let Some(picks) = &self.picks {
            workspace_text::sync_selection(picks.iter().filter(|p| p.selected).count())
        } else {
            short_path(&self.root)
        };
        let dim = cx.theme().muted_foreground;
        let mut body = v_flex().gap_2().text_sm().child(hint(
            div().id("sync-root").truncate().child(path.clone()),
            path,
        ));
        let mut footer = h_flex().gap_2();
        let mut summary = String::new();
        if self.phase == Phase::Selecting
            && let Some(picks) = &self.picks
        {
            let enabled = picks.iter().any(|p| p.selected);
            let help = workspace_text::FETCH_FIRST;
            let rows = picks.iter().enumerate().map(|(ix, p)| {
                let pick = button(
                    ("pick-sync", ix),
                    if p.selected {
                        review_text::SELECTED
                    } else {
                        review_text::SELECT
                    },
                    true,
                    cx,
                )
                .aria_selected(p.selected)
                .on_click(cx.listener(move |d, _, _, cx| d.toggle(ix, false, cx)));
                let paths = v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(hint(
                        div()
                            .id(("pick-path", ix))
                            .truncate()
                            .child(p.label.clone()),
                        p.label.clone(),
                    ))
                    .child(hint(
                        div()
                            .id(("pick-targets", ix))
                            .text_color(dim)
                            .truncate()
                            .child(p.destinations.clone()),
                        p.destinations.clone(),
                    ));
                let mut row = h_flex().flex_none().gap_2().child(pick).child(paths);
                if p.staged && p.selected {
                    let label = if p.commit {
                        workspace_text::STAGED_INCLUDED
                    } else {
                        workspace_text::INCLUDE_STAGED
                    };
                    row = row.child(
                        button(("pick-staged", ix), label, true, cx)
                            .aria_selected(p.commit)
                            .on_click(cx.listener(move |d, _, _, cx| d.toggle(ix, true, cx))),
                    );
                }
                row
            });
            body = body.child(help).child(
                v_flex()
                    .id("sync-picks")
                    .max_h(px(270.))
                    .overflow_y_scroll()
                    .gap_2()
                    .children(rows),
            );
            footer = footer.justify_end().child(
                button(
                    "cancel-workspace-sync",
                    crate::i18n::navigation::CANCEL,
                    true,
                    cx,
                )
                .on_click(cx.listener(|d, _, w, cx| d.close(w, cx))),
            );
            let preview = primary_button(
                "preview-workspace-sync",
                controls::PREVIEW_PLAN,
                enabled,
                cx,
            );
            let preview = if enabled {
                preview.on_click(cx.listener(|d, _, _, cx| d.read_plan(cx)))
            } else {
                preview
            };
            return body.child(footer.child(preview));
        }
        let mut next_phase = false;
        if let Some(plan) = &self.plan {
            let count = plan.steps.len();
            next_phase = matches!(
                plan.steps.first(),
                Some(SyncStep::Pull { .. } | SyncStep::CommitStaged { .. })
            );
            let mut help = if next_phase {
                workspace_text::PLAN_SCOPE.to_owned()
            } else if plan.is_empty() {
                workspace_text::NO_PENDING_STEPS.to_owned()
            } else {
                workspace_text::REVIEW_SYNC_HINT.to_owned()
            };
            if self.skipped > 0 {
                help.push_str(&workspace_text::skipped_submodules(self.skipped));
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
                    Phase::Review => workspace_text::review_steps(count),
                    Phase::Running => workspace_text::step(self.completed + 1, count),
                    Phase::Complete => workspace_text::completed_steps(count),
                    _ => workspace_text::remaining_steps(self.completed, count - self.completed),
                };
            }
        } else if self.phase == Phase::Reading {
            body = body.child(controls::READING_PUSH_TARGETS);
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
                SyncStep::CommitPointers { .. } | SyncStep::CommitStaged { .. } => {
                    workspace_text::STOP_AFTER_COMMIT
                }
                SyncStep::Pull { .. } => workspace_text::STOP_AFTER_PULL,
                SyncStep::Push { .. } => crate::i18n::controls::STOP,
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
                crate::i18n::navigation::CANCEL
            } else {
                crate::i18n::preferences::CLOSE
            };
            footer = footer.child(
                button("close-sync", label, true, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            );
            if self.picks.is_some() && self.phase != Phase::Reading {
                footer = footer.child(button("edit-sync", controls::SELECTION, true, cx).on_click(
                    cx.listener(|d, _, _, cx| {
                        d.plan = None;
                        d.problem = None;
                        d.phase = Phase::Selecting;
                        cx.notify();
                    }),
                ));
            }
            if self.phase == Phase::Stopped || (self.phase == Phase::Complete && next_phase) {
                let label = if self.phase == Phase::Complete {
                    workspace_text::REVIEW_NEXT_PHASE
                } else if self.plan.is_none() {
                    workspace_text::READ_AGAIN
                } else {
                    workspace_text::REVIEW_REMAINING_STEPS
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
                    .read_with(cx, |app, _| {
                        app.sync_refusal(&self.root, plan, self.picks.as_deref())
                    })
                    .unwrap_or(Some(review_text::REPOSITORY_UNAVAILABLE));
                if let Some(reason) = blocked {
                    body = body.child(
                        div()
                            .text_size(theme::MEDIUM)
                            .text_color(cx.theme().warning)
                            .child(reason),
                    );
                }
                let label = if matches!(plan.steps.first(), Some(SyncStep::Pull { .. })) {
                    workspace_text::PULL_REVIEWED_COMMITS
                } else if matches!(plan.steps.first(), Some(SyncStep::CommitStaged { .. })) {
                    workspace_text::COMMIT_STAGED_FILES
                } else if plan
                    .steps
                    .iter()
                    .any(|step| matches!(step, SyncStep::CommitPointers { .. }))
                {
                    workspace_text::COMMIT_POINTERS_AND_PUSH
                } else {
                    workspace_text::PUSH_COMMITS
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
