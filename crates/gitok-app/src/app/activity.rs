//! Riwayat terbatas di memori. Jangan simpan output perintah, isi file,
//! perintah agent, atau alamat remote.
use super::{
    Gitok,
    navigation::Page,
    queue::{Action, Job, Outcome},
};
use crate::i18n::activity as text;
use crate::{
    components::{button, choice},
    theme,
};
use gitok_core::{Commit, GitError, ReflogEntry, SyncStep};
use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{
        WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div, px,
};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

mod console;
mod diagnostics;
use diagnostics::Report;

const MAX_EVENTS: usize = 200;
const RETENTION: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Default)]
pub(super) struct Activity(VecDeque<Event>, Vec<console::Running>);

// Nilai JSON diagnostik tetap sama meski teks tampilan berubah.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
enum EventResult {
    Conflicts,
    #[serde(rename = "No message")]
    NoMessage,
    Done,
    Stopped,
    Failed,
}

impl EventResult {
    fn label(self) -> &'static str {
        match self {
            Self::Conflicts => crate::i18n::navigation::CONFLICTS,
            Self::NoMessage => crate::i18n::operations::NO_MESSAGE,
            Self::Done => crate::i18n::workspace::DONE,
            Self::Stopped => crate::i18n::workspace::STOPPED,
            Self::Failed => crate::i18n::review::FAILED,
        }
    }
}

#[derive(Clone)]
struct Event {
    id: Arc<()>,
    output: Option<console::Trace>,
    repo: PathBuf,
    time: jiff::Timestamp,
    expires: Instant,
    operation: &'static str,
    duration_ms: u128,
    branch: Option<String>,
    step: String,
    result: EventResult,
    deleted: Option<Commit>,
    committed: Option<String>,
}

impl Activity {
    fn expire(&mut self, now: Instant) -> Option<Duration> {
        while self.0.back().is_some_and(|event| event.expires <= now) {
            self.0.pop_back();
        }
        self.0.back().map(|event| event.expires - now)
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn diagnostic_preview(&self) -> String {
        Report::new(&self.0.iter().cloned().collect::<Vec<_>>())
            .text
            .to_string()
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn last_failed(&self, repo: &std::path::Path, step: &str) -> bool {
        self.0.front().is_some_and(|event| {
            event.repo == repo && event.operation == step && event.result == EventResult::Failed
        })
    }

    pub(super) fn record(
        &mut self,
        job: &Job,
        branch: Option<String>,
        result: &Result<Outcome, GitError>,
    ) {
        let step = match &job.action {
            Action::SmartSync(plan, i) => {
                let label = match plan.steps[*i] {
                    SyncStep::CommitPointers { .. } => text::COMMIT_POINTERS,
                    SyncStep::Pull { .. } => text::PULL,
                    SyncStep::CommitStaged { .. } => text::COMMIT_STAGED,
                    SyncStep::Push { .. } => text::PUSH,
                };
                text::sync_step(i + 1, plan.steps.len(), label)
            }
            Action::Cleanup(row) => text::delete_branch(&row.branch.name),
            Action::DeleteBranch(b) => text::delete_branch(&b.name),
            action => action.label().into(),
        };
        let state = match result {
            Ok(
                Outcome::PullConflicts(_)
                | Outcome::StashConflicts
                | Outcome::Merge(gitok_core::Merged::Conflicts { .. }),
            ) => EventResult::Conflicts,
            Ok(Outcome::NoMessage(_)) => EventResult::NoMessage,
            Ok(_) => EventResult::Done,
            Err(GitError::Cancelled(_)) => EventResult::Stopped,
            Err(_) => EventResult::Failed,
        };
        let output = self.finish_log(job, result);
        self.0.push_front(Event {
            id: Arc::new(()),
            output,
            repo: job.repo.clone(),
            operation: job.action.name(),
            duration_ms: job.elapsed().as_millis(),
            expires: Instant::now() + RETENTION,
            time: jiff::Timestamp::now(),
            branch,
            step,
            result: state,
            committed: match (&job.action, result) {
                (Action::Commit { during: None, .. }, Ok(Outcome::Committed(oid))) => oid.clone(),
                _ => None,
            },
            deleted: if result.is_ok() {
                job.deleted.get().cloned()
            } else {
                None
            },
        });
        self.0.truncate(MAX_EVENTS);
    }
}

pub(super) struct ActivityView {
    owner: WeakEntity<Gitok>,
    id: Option<DialogId>,
    repo: PathBuf,
    events: Vec<Event>,
    focus: Option<Arc<()>>,
    _expiry: Option<gpui_kit::Task<()>>,
    pub(super) report: Option<Report>,
    feedback: Option<String>,
    pub(super) log: Option<Result<Vec<ReflogEntry>, GitError>>,
    pub(super) history: bool,
    pub(super) undo: Option<String>,
}

impl Gitok {
    pub(super) fn record_activity(
        &mut self,
        job: &Job,
        branch: Option<String>,
        result: &Result<Outcome, GitError>,
        cx: &mut Context<Self>,
    ) {
        let empty = self.activity.0.is_empty();
        self.activity.record(job, branch, result);
        if empty {
            // Satu timer untuk seluruh jendela, termasuk ketika tidak ada operasi baru.
            cx.spawn(async move |owner, cx| {
                let mut delay = RETENTION;
                loop {
                    cx.background_executor().timer(delay).await;
                    let Ok(Some(next)) = owner.update(cx, |app, cx| {
                        let next = app.activity.expire(Instant::now());
                        cx.notify();
                        next
                    }) else {
                        break;
                    };
                    delay = next;
                }
            })
            .detach();
        }
    }

    pub(super) fn show_activity(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<ActivityView>> {
        if window.has_active_dialog(cx) {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let now = Instant::now();
        let events = self
            .activity
            .0
            .iter()
            .filter(|e| e.repo == repo && e.expires > now)
            .map(|e| Event {
                output: None,
                ..e.clone()
            })
            .collect::<Vec<_>>();
        let candidate = self.selected_repo().and_then(|node| {
            let branch = &node.status()?.branch;
            let last = events.first()?;
            if last.committed.is_some()
                && last.committed == branch.oid
                && last
                    .branch
                    .as_ref()
                    .is_some_and(|name| *name == super::repositories::branch_label(branch))
            {
                Some(branch.clone())
            } else {
                None
            }
        });
        let owner = cx.entity().downgrade();
        let view = cx.new(|cx: &mut Context<ActivityView>| {
            let path = repo.clone();
            let read = cx.background_spawn(async move {
                let undo = candidate.and_then(|branch| {
                    let revision = gitok_core::Revision::read(&path, &branch).ok()?;
                    (revision.can_undo() && !revision.published())
                        .then(|| revision.oid().to_owned())
                });
                (gitok_core::reflog(&path), undo)
            });
            cx.spawn(async move |this, cx| {
                let (result, undo) = read.await;
                let _ = this.update(cx, |view, cx| {
                    view.log = Some(result);
                    view.undo = undo;
                    cx.notify();
                });
            })
            .detach();
            // Dialog menyimpan salinan sendiri. Hentikan timer saat dialog ditutup.
            let expiry = events.last().map(|last| {
                let mut deadline = last.expires;
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(deadline.saturating_duration_since(Instant::now()))
                            .await;
                        let Ok(Some(next)) = this.update(cx, |view, cx| {
                            let now = Instant::now();
                            let count = view.events.len();
                            view.events.retain(|event| event.expires > now);
                            if view.focus.as_ref().is_some_and(|id| {
                                !view.events.iter().any(|e| Arc::ptr_eq(&e.id, id))
                            }) {
                                view.focus = None;
                            }
                            if view.events.len() != count {
                                view.report = None;
                                view.feedback = None;
                                if view.events.is_empty() {
                                    view.undo = None;
                                    view.history = true;
                                }
                                cx.notify();
                            }
                            view.events.last().map(|event| event.expires)
                        }) else {
                            break;
                        };
                        deadline = next;
                    }
                })
            });
            ActivityView {
                _expiry: expiry,
                owner,
                id: None,
                repo,
                history: events.is_empty(),
                report: None,
                feedback: None,
                events,
                focus: None,
                log: None,
                undo: None,
            }
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(crate::i18n::navigation::ACTIVITY_AND_RECOVERY)
                .centered()
                .width(px(665.))
                .child(content.clone())
        });
        view.update(cx, |view, _| view.id = Some(id));
        Some(view)
    }

    pub(super) fn recover(
        &mut self,
        path: &std::path::Path,
        hash: &str,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = input.read(cx).value().trim().to_owned();
        if name.is_empty() {
            return;
        }
        window.close_dialog(cx);
        if self.reviewing(path, hash) {
            self.act(
                path.to_owned(),
                Action::RecoverBranch {
                    oid: hash.to_owned(),
                    name,
                },
                window,
                cx,
            );
        }
    }

    pub(super) fn recovery_dialog(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<InputState>> {
        if window.has_active_dialog(cx) {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let opened = self.navigation.tab().commit.as_ref()?;
        let oid = opened.commit.oid.clone();
        let default = format!("recovered-{}", opened.commit.short_oid());
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(text::NEW_BRANCH_NAME));
        name.update(cx, |state, cx| state.set_value(default, window, cx));
        let field = name.clone();
        let owner = cx.entity().downgrade();
        window.focus(&name.focus_handle(cx), cx);
        window.open_dialog(cx, move |dialog, _, cx| {
            let owner = owner.clone();
            let path = repo.clone();
            let hash = oid.clone();
            let input = field.clone();
            let description = text::recovery_description(&oid);
            dialog
                .title(text::CREATE_RECOVERY_BRANCH)
                .centered()
                .width(px(490.))
                .child(description)
                .child(Input::new(&field))
                .child(
                    button(
                        "make-recovery",
                        crate::i18n::navigation::CREATE_BRANCH,
                        true,
                        cx,
                    )
                    .on_click(move |_, window, cx| {
                        let _ = owner.update(cx, |app, cx| {
                            app.recover(&path, &hash, &input, window, cx);
                        });
                    }),
                )
        });
        Some(name)
    }
}

impl ActivityView {
    #[cfg(not(feature = "production"))]
    pub(super) fn deleted_tip(&self) -> Option<Commit> {
        self.events.iter().find_map(|e| e.deleted.clone())
    }

    pub(super) fn review_undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(oid) = &self.undo else { return };
        let Some(id) = self.id.take() else { return };
        window.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, cx| {
            if let Some(node) = app.selected_repo()
                && node.path == self.repo
                && let Some(status) = node.status()
                && status.branch.oid.as_ref() == Some(oid)
                && self.events.first().is_some_and(|event| {
                    event.branch.as_ref().is_some_and(|name| {
                        *name == super::repositories::branch_label(&status.branch)
                    })
                })
            {
                app.review_local_undo(window, cx);
            }
        });
    }

    pub(super) fn preview(&mut self, commit: Commit, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.id.take() else { return };
        window.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, cx| {
            if app.navigation.repo() == Some(&self.repo) {
                app.show_page(Page::History, cx);
                app.open_details(commit, None, cx);
            }
        });
    }
}

impl Render for ActivityView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div()
            .id(if self.report.is_some() {
                "diagnostic-report"
            } else {
                "activity"
            })
            .h(px(212.))
            .overflow_y_scroll();
        let preview = |i, commit: &Commit| {
            let target = commit.clone();
            button(
                ("preview-reflog", i),
                text::view_commit(commit.short_oid()),
                true,
                cx,
            )
            .on_click(
                cx.listener(move |view, _, window, cx| view.preview(target.clone(), window, cx)),
            )
        };
        if let Some(report) = &self.report {
            list = list.child(report.text.clone());
        } else if self.history {
            list = match &self.log {
                None => list.child(text::READING_REFLOG),
                Some(Err(e)) => list.child(e.to_string()),
                Some(Ok(entries)) if entries.is_empty() => list.child(text::EMPTY_REFLOG),
                Some(Ok(entries)) => list.children(entries.iter().enumerate().map(|(i, entry)| {
                    h_flex()
                        .py_1()
                        .gap_2()
                        .child(
                            v_flex()
                                .min_w_0()
                                .flex_1()
                                .child(div().truncate().child(entry.commit.subject.clone()))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(theme::TINY)
                                        .child(text::reflog(entry.operation, &entry.selector)),
                                ),
                        )
                        .child(preview(i, &entry.commit))
                })),
            };
        } else if self.events.is_empty() {
            list = list.child(text::EMPTY_WINDOW);
        } else {
            list = list.children(
                self.events
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| self.focus.as_ref().is_none_or(|id| Arc::ptr_eq(id, &e.id)))
                    .map(|(i, event)| {
                        h_flex()
                            .py_1()
                            .gap_2()
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        div()
                                            .truncate()
                                            .child(text::result(event.result.label(), &event.step)),
                                    )
                                    .child(div().truncate().text_size(theme::TINY).child(
                                        text::details(
                                            event.time,
                                            event.duration_ms,
                                            event.branch.as_deref(),
                                        ),
                                    )),
                            )
                            .children(event.deleted.as_ref().map(|commit| preview(i, commit)))
                            .children(self.undo.as_ref().filter(|_| i == 0).map(|oid| {
                                button("review-undo", text::review_undo(&oid[..7]), true, cx)
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.review_undo(window, cx)
                                    }))
                            }))
                    }),
            );
        }
        let mut tabs = h_flex().gap_2().children(
            [(false, text::THIS_WINDOW), (true, text::LOCAL_REFLOG)]
                .into_iter()
                .map(|(history, label)| {
                    choice(label, self.report.is_none() && self.history == history, cx).on_click(
                        cx.listener(move |view, _, _, cx| {
                            view.report = None;
                            view.feedback = None;
                            view.history = history;
                            view.focus = None;
                            cx.notify();
                        }),
                    )
                }),
        );
        let help = if self.report.is_some() {
            tabs = tabs.children(self.export_buttons(cx));
            text::PREVIEW_HELP
        } else {
            if !self.events.is_empty() {
                let preview = button("diagnostics", text::PREVIEW_DIAGNOSTICS, true, cx).on_click(
                    cx.listener(|view, _, _, cx| {
                        view.report = Some(Report::new(&view.events));
                        view.feedback = None;
                        cx.notify();
                    }),
                );
                #[cfg(not(feature = "production"))]
                let preview = super::flows::measure(preview, super::flows::DIAGNOSTICS);
                tabs = tabs.child(preview);
            }
            text::RECOVERY_HELP
        };
        v_flex()
            .gap_2()
            .text_sm()
            .child(
                div()
                    .truncate()
                    .child(super::repositories::short_path(&self.repo)),
            )
            .child(tabs)
            .child(list)
            .child(
                div()
                    .text_size(theme::SMALL)
                    .child(self.feedback.clone().unwrap_or_else(|| help.into())),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_result_values_are_stable() {
        let states = [
            EventResult::Conflicts,
            EventResult::NoMessage,
            EventResult::Done,
            EventResult::Stopped,
            EventResult::Failed,
        ];
        assert_eq!(
            serde_json::json!(states),
            serde_json::json!(["Conflicts", "No message", "Done", "Stopped", "Failed"])
        );
    }

    #[test]
    fn failures_never_store_hook_output_or_the_commit_draft_in_activity() {
        let mut history = Activity::default();
        let repo = PathBuf::from("example");
        let job = Job::new(
            &repo,
            repo.clone(),
            Action::Commit {
                message: "draft with dummy_secret".into(),
                during: None,
            },
        );
        history.record(
            &job,
            Some("main".into()),
            &Err(GitError::Failed("hook refused GH_TOKEN=dummy_token".into())),
        );
        let Event {
            repo: recorded,
            time,
            branch,
            step,
            result,
            deleted,
            committed,
            ..
        } = &history.0[0];
        assert_eq!(recorded, &repo);
        assert!(crate::i18n::utc_date_time(*time).ends_with(" UTC"));
        assert_eq!(branch.as_deref(), Some("main"));
        assert_eq!(step, "commit");
        assert_eq!(*result, EventResult::Failed);
        assert!(deleted.is_none() && committed.is_none());

        history.0[0].step = "delete branch private".into();
        let report = Report::new(history.0.make_contiguous());
        let rows: serde_json::Value = serde_json::from_str(&report.text).unwrap();
        assert_eq!(
            rows,
            serde_json::json!([{
                "time": history.0[0].time.strftime("%Y-%m-%d %H:%M:%S UTC").to_string(), "operation": "commit", "duration_ms": 0, "result": "Failed"
            }])
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("report.json");
        std::fs::write(&path, "original").unwrap();
        assert_eq!(
            report.save(&path).unwrap_err().kind(),
            std::io::ErrorKind::AlreadyExists
        );
        assert_eq!(std::fs::read_to_string(path).unwrap(), "original");
    }

    #[test]
    fn activity_keeps_the_newest_events_until_their_deadline() {
        let mut history = Activity::default();
        let repo = PathBuf::from("example");
        let job = Arc::new(Job::new(&repo, repo.clone(), Action::Fetch));
        for i in 0..=MAX_EVENTS {
            history.begin_log(&job);
            history.record(&job, Some(i.to_string()), &Ok(Outcome::Done));
        }
        assert_eq!(history.0.len(), 200);
        assert_eq!(history.0.iter().filter(|e| e.output.is_some()).count(), 200);
        assert!(!history.console_text(&repo).is_empty());
        assert!(
            history
                .console_text(std::path::Path::new("other"))
                .is_empty()
        );
        assert_eq!(history.0[0].branch.as_deref(), Some("200"));
        assert_eq!(history.0.back().unwrap().branch.as_deref(), Some("1"));
        let now = Instant::now();
        history.0.back_mut().unwrap().expires = now;
        let next = history.0[MAX_EVENTS - 2].expires;
        assert_eq!(history.expire(now), Some(next - now));
        assert_eq!(history.0.len(), 199);
        assert_eq!(history.expire(now + Duration::from_secs(86400)), None);
        assert!(history.0.is_empty());
        assert!(history.console_text(&repo).is_empty());
    }
}
