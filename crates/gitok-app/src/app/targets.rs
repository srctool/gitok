//! Pratinjau menyimpan target persis yang ditampilkan. Grup dan favorit
//! hanya memilih baris. Urutan dan keunikan mengikuti daftar dari workspace.
use super::{
    Gitok,
    notice::Batch,
    queue::{Job, Kind},
    repositories::short_path,
};
use crate::i18n::workspace as workspace_text;
use crate::i18n::{controls, operations as messages};
use crate::{
    components::{button, choice, primary_button},
    theme,
};
use gitok_core::PushTarget;
use gpui_kit::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::path::{Path, PathBuf};

#[derive(Clone, PartialEq)]
struct Target {
    repo: PathBuf,
    push: Option<PushTarget>,
    warning: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Review,
    Running,
    Finished,
}

#[derive(Clone)]
enum TargetResult {
    NotSelected,
    Waiting,
    Skipped,
    Done,
    Stopped(String),
}

impl TargetResult {
    fn label(&self) -> String {
        match self {
            Self::NotSelected => workspace_text::NOT_SELECTED.into(),
            Self::Waiting => workspace_text::WAITING.into(),
            Self::Skipped => workspace_text::SKIPPED.into(),
            Self::Done => workspace_text::DONE.into(),
            Self::Stopped(error) => workspace_text::stopped(error),
        }
    }
}

pub(super) struct Targets {
    owner: WeakEntity<Gitok>,
    dialog: Option<DialogId>,
    project: PathBuf,
    batch: Batch,
    targets: Vec<Target>,
    selected: Vec<bool>,
    groups: Vec<(String, Vec<usize>)>,
    results: Vec<TargetResult>,
    phase: Phase,
    error: Option<String>,
}

impl Gitok {
    fn batch_targets(&self, batch: Batch) -> Vec<Target> {
        let warning = |path: &Path| {
            self.identity_difference(
                path,
                self.project
                    .workspace()?
                    .find(path)?
                    .status()?
                    .identity
                    .as_deref()
                    .map(String::as_str),
            )
        };
        match batch {
            Batch::Push => self
                .push_all_targets()
                .into_iter()
                .map(|(repo, target)| Target {
                    warning: match (warning(&repo), self.push_warning(&repo, &target)) {
                        (Some(a), Some(b)) => Some(format!("{a} {b}")),
                        (a, b) => a.or(b),
                    },
                    repo,
                    push: Some(target),
                })
                .collect(),
            Batch::Fetch => self
                .fetch_all_targets()
                .into_iter()
                .map(|repo| Target {
                    warning: warning(&repo),
                    repo,
                    push: None,
                })
                .collect(),
            Batch::Compose => vec![],
        }
    }

    fn start_targets(
        &mut self,
        project: &Path,
        batch: Batch,
        reviewed: &[Target],
        selected: &[bool],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.project.root() != Some(project)
            || self.operations.is_closing()
            || self.batch_targets(batch) != reviewed
        {
            return Err(workspace_text::TARGETS_CHANGED.into());
        }
        let targets = reviewed
            .iter()
            .zip(selected)
            .filter_map(|(t, &yes)| yes.then_some(t));
        let refused = |(path, reason): (&Path, &str)| messages::refused(&short_path(path), reason);
        let next = match batch {
            Batch::Push => {
                let list = targets
                    .filter_map(|t| Some((t.repo.clone(), t.push.clone()?)))
                    .collect::<Vec<_>>();
                if let Some(reason) = self.push_all_refusal(&list) {
                    return Err(refused(reason));
                }
                self.operations.push_all(list)
            }
            Batch::Fetch => {
                let list = targets.map(|t| t.repo.clone()).collect::<Vec<_>>();
                if let Some(reason) = self.fetch_all_refusal(&list) {
                    return Err(refused(reason));
                }
                self.operations.start_fetch_all(list)
            }
            Batch::Compose => return Err(workspace_text::BATCH_ACTION_REQUIRED.into()),
        };
        let (repo, action) = next.ok_or(workspace_text::BATCH_BUSY)?;
        self.clear_news();
        self.forget_batch_failure(project, batch);
        let lane = self.enqueue_job(Job::batch(project, repo, action));
        self.work(lane, window, cx);
        Ok(())
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn run_all(
        &mut self,
        project: &Path,
        batch: Batch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let targets = self.batch_targets(batch);
        let _ = self.start_targets(
            project,
            batch,
            &targets,
            &vec![true; targets.len()],
            window,
            cx,
        );
    }

    pub(super) fn review_targets(
        &mut self,
        project: &Path,
        batch: Batch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.review_selected(project, batch, None, window, cx)
    }

    pub(super) fn review_selected(
        &mut self,
        project: &Path,
        batch: Batch,
        selected: Option<&std::collections::HashSet<PathBuf>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx)
            || self.project.root() != Some(project)
            || self.operations.is_closing()
        {
            return;
        }
        let targets = self.batch_targets(batch);
        if targets.is_empty() {
            return;
        }
        let groups =
            self.target_groups(&targets.iter().map(|t| t.repo.clone()).collect::<Vec<_>>());
        let owner = cx.entity().downgrade();
        let view = cx.new(|_| Targets {
            owner,
            dialog: None,
            project: project.into(),
            batch,
            selected: targets
                .iter()
                .map(|t| selected.is_none_or(|paths| paths.contains(&t.repo)))
                .collect(),
            results: vec![TargetResult::NotSelected; targets.len()],
            phase: Phase::Review,
            error: None,
            groups,
            targets,
        });
        self.target_dialog = Some(view.downgrade());
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, cx| {
            let idle = content.read(cx).phase != Phase::Running;
            dialog
                .title(if batch == Batch::Push {
                    workspace_text::REVIEW_PUSH
                } else {
                    workspace_text::REVIEW_FETCH
                })
                .centered()
                .width(px(600.))
                .keyboard(idle)
                .close_button(idle)
                .overlay_closable(false)
                .child(content.clone())
        });
        view.update(cx, |view, _| view.dialog = Some(id));
    }

    pub(super) fn target_result(
        &mut self,
        job: &Job,
        error: Option<String>,
        more: bool,
        cx: &mut Context<Self>,
    ) {
        if !job.is_batch {
            return;
        }
        let batch = match job.action.kind() {
            Kind::Fetch => Batch::Fetch,
            Kind::Push => Batch::Push,
            _ => return,
        };
        let Some(view) = self.target_dialog.as_ref().and_then(WeakEntity::upgrade) else {
            return;
        };
        view.update(cx, |view, cx| {
            if view.phase != Phase::Running || view.batch != batch || view.project != job.project {
                return;
            }
            if let Some(ix) = view.targets.iter().position(|t| t.repo == job.repo) {
                view.results[ix] = error.map_or(TargetResult::Done, TargetResult::Stopped);
            }
            if !more {
                view.phase = Phase::Finished;
                for result in &mut view.results {
                    if matches!(result, TargetResult::Waiting) {
                        *result = TargetResult::Skipped;
                    }
                }
            }
            cx.notify();
        });
    }
}

impl Targets {
    pub(super) fn select_group(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.phase != Phase::Review {
            return;
        }
        let Some((_, members)) = self.groups.get(index) else {
            return;
        };
        self.selected.fill(false);
        for &i in members {
            self.selected[i] = true;
        }
        cx.notify();
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.phase != Phase::Review || self.dialog.is_none() || !self.selected.contains(&true) {
            return;
        }
        let started = self.owner.update(cx, |app, cx| {
            app.start_targets(
                &self.project,
                self.batch,
                &self.targets,
                &self.selected,
                window,
                cx,
            )
        });
        match started {
            Ok(Ok(())) => {
                self.phase = Phase::Running;
                self.error = None;
                for (selected, result) in self.selected.iter().zip(&mut self.results) {
                    *result = if *selected {
                        TargetResult::Waiting
                    } else {
                        TargetResult::NotSelected
                    };
                }
            }
            Ok(Err(reason)) => self.error = Some(reason),
            Err(_) => return,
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
    pub(super) fn warning_for(&self, path: &Path) -> Option<&str> {
        self.targets
            .iter()
            .find(|t| t.repo == path)?
            .warning
            .as_deref()
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn report(&self) -> Vec<String> {
        self.results.iter().map(TargetResult::label).collect()
    }
}

impl Render for Targets {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let review = self.phase == Phase::Review;
        let count = self.selected.iter().filter(|&&yes| yes).count();
        let mut body = v_flex().gap_2().text_sm();
        if review {
            body =
                body.child(controls::BATCH_STOP_HINT).child(
                    h_flex()
                        .gap_1()
                        .flex_wrap()
                        .child(button("all-targets", controls::ALL, true, cx).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.selected.fill(true);
                                cx.notify();
                            }),
                        ))
                        .child(button("no-targets", controls::NONE, true, cx).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.selected.fill(false);
                                cx.notify();
                            }),
                        ))
                        .children(self.groups.iter().enumerate().map(|(i, (name, _))| {
                            button(("target-group", i), name.clone(), true, cx).on_click(
                                cx.listener(move |this, _, _, cx| this.select_group(i, cx)),
                            )
                        })),
                );
        }
        body = body.child(
            div()
                .id("targets")
                .max_h(px(230.))
                .overflow_y_scroll()
                .children(self.targets.iter().enumerate().map(|(i, target)| {
                    let path = short_path(&target.repo);
                    let mut line = h_flex().gap_2().py_1();
                    if review {
                        line = line.child(
                            choice(
                                messages::target_choice(self.selected[i], i + 1),
                                self.selected[i],
                                cx,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.selected[i] = !this.selected[i];
                                    cx.notify();
                                },
                            )),
                        );
                    }
                    let details = target.push.as_ref().map(|p| {
                        messages::target_details(
                            &p.branch,
                            &p.commit,
                            &p.push_config.summary(),
                            p.push_config.sets_upstream(),
                        )
                    });
                    line.child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(path)
                            .children(details)
                            .children(target.warning.clone())
                            .when(!review, |row| {
                                row.child(
                                    div().text_size(theme::SMALL).child(self.results[i].label()),
                                )
                            }),
                    )
                })),
        );
        let mut footer = h_flex().gap_2().justify_end();
        if self.phase == Phase::Running {
            footer = footer.child(button("stop-selected", controls::STOP, true, cx).on_click(
                cx.listener(|this, _, _, cx| {
                    let _ = this.owner.update(cx, |app, cx| {
                        if this.batch == Batch::Push {
                            app.operations.stop_push_all()
                        } else {
                            app.operations.stop_fetch_all()
                        }
                        cx.notify();
                    });
                }),
            ));
        } else {
            footer = footer.child(
                button("close-selected", crate::i18n::preferences::CLOSE, true, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            );
            if review {
                let action = if self.batch == Batch::Push {
                    crate::i18n::navigation::PUSH
                } else {
                    crate::i18n::navigation::FETCH
                };
                footer = footer.child(
                    primary_button(
                        "run-selected",
                        messages::run_selected(action, count),
                        count > 0,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                );
            }
        }
        body.children(self.error.clone()).child(footer)
    }
}
