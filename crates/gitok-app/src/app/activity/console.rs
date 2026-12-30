//! Output stays with the window that started the operation. The Activity
//! dialog receives metadata only, so it cannot extend output retention.
use super::{Action, Activity, DialogId, GitError, Gitok, Job, Outcome, button};
use crate::i18n::console as text;
use gitok_core::CommandLog;
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{
        WindowExt as _, h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

#[derive(Clone)]
pub(super) struct Trace {
    log: CommandLog,
    start: jiff::Timestamp,
    failure: Option<String>,
    cleared: bool,
}

pub(super) struct Running {
    job: Weak<Job>,
    trace: Trace,
}
struct Row {
    header: String,
    output: String,
    id: Option<Arc<()>>,
}

impl Activity {
    pub(in crate::app) fn begin_log(&mut self, job: &Arc<Job>) -> CommandLog {
        let log = CommandLog::default();
        self.1.retain(|r| r.job.strong_count() > 0);
        self.1.push(Running {
            job: Arc::downgrade(job),
            trace: Trace {
                log: log.clone(),
                start: jiff::Timestamp::now(),
                failure: None,
                cleared: false,
            },
        });
        log
    }
    pub(super) fn finish_log(
        &mut self,
        job: &Job,
        result: &Result<Outcome, GitError>,
    ) -> Option<Trace> {
        let index = self
            .1
            .iter()
            .position(|r| std::ptr::eq(r.job.as_ptr(), job))?;
        let mut trace = self.1.remove(index).trace;
        if trace.cleared {
            // The error can quote output emitted before Clear.
            return (!trace.log.lines().is_empty()).then_some(trace);
        }
        if let Err(error) = result {
            trace.failure = Some(
                if matches!(job.action, Action::Compose { .. })
                    || matches!(error, GitError::Unexpected(_))
                {
                    text::FAILURE.to_owned()
                } else {
                    gitok_core::redact_diagnostic(&error.to_string())
                        .lines()
                        .next()
                        .unwrap_or(text::FAILURE)
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(512)
                        .collect()
                },
            );
        }
        Some(trace)
    }

    #[cfg(any(test, not(feature = "production")))]
    pub(in crate::app) fn console_text(&self, repo: &Path) -> String {
        self.rows(repo)
            .into_iter()
            .map(|row| format!("{}\n{}", row.header, row.output))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn clear_logs(&mut self, repo: &Path) {
        for event in self.0.iter_mut().filter(|e| e.repo == repo) {
            event.output = None;
        }
        for running in &mut self.1 {
            if running.job.upgrade().is_some_and(|job| job.repo == repo) {
                running.trace.cleared = true;
                running.trace.log.clear();
            }
        }
    }

    fn rows(&self, repo: &Path) -> Vec<Row> {
        let now = Instant::now();
        let running = self.1.iter().rev().filter_map(|r| {
            let job = r.job.upgrade()?;
            if job.repo != repo {
                return None;
            }
            let lines = r.trace.log.lines();
            if r.trace.cleared && lines.is_empty() {
                return None;
            }
            Some(Row {
                header: text::header(
                    job.action.label(),
                    text::RUNNING,
                    r.trace.start,
                    job.elapsed().as_millis(),
                ),
                output: lines.join("\n"),
                id: None,
            })
        });
        let finished = self
            .0
            .iter()
            .filter(|e| e.repo == repo && e.expires > now)
            .filter_map(|e| {
                let trace = e.output.as_ref()?;
                let mut lines = trace.log.lines();
                lines.extend(trace.failure.clone());
                Some(Row {
                    header: text::header(
                        crate::i18n::jobs::label(e.operation),
                        e.result.label(),
                        trace.start,
                        e.duration_ms,
                    ),
                    output: lines.join("\n"),
                    id: Some(e.id.clone()),
                })
            });
        running.chain(finished).collect()
    }
}

pub(in crate::app) struct Panel {
    query: Entity<InputState>,
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    session: Arc<()>,
    id: Option<DialogId>,
}

impl Gitok {
    pub(in crate::app) fn show_console(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Panel>> {
        if w.has_active_dialog(cx) {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let owner = cx.entity();
        let panel = cx.new(|cx: &mut Context<Panel>| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(150))
                        .await;
                    if this
                        .update(cx, |panel, cx| {
                            if panel
                                .owner
                                .upgrade()
                                .is_some_and(|a| !a.read(cx).activity.1.is_empty())
                            {
                                cx.notify();
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
            let query = cx.new(|cx| InputState::new(w, cx).placeholder(text::SEARCH));
            cx.observe(&query, |_, _, cx| cx.notify()).detach();
            Panel {
                query,
                owner: owner.downgrade(),
                repo,
                session: self.project.session.clone(),
                id: None,
            }
        });
        let content = panel.clone();
        let id = w.open_dialog(cx, move |d, w, _| {
            d.title(text::TITLE)
                .width(w.viewport_size().width * 0.85)
                .centered()
                .child(content.clone())
        });
        panel.update(cx, |p, _| p.id = Some(id));
        Some(panel)
    }
}

impl Panel {
    pub(in crate::app) fn clear(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if !self.current(owner.read(cx)) {
            return;
        }
        owner.update(cx, |app, cx| {
            app.activity.clear_logs(&self.repo);
            cx.notify();
        });
        self.query
            .update(cx, |field, cx| field.set_value("", w, cx));
        cx.notify();
    }
    #[cfg(not(feature = "production"))]
    pub(in crate::app) fn empty_query(&self, cx: &gpui_kit::App) -> bool {
        self.query.read(cx).value().is_empty()
    }

    fn filtered(&self, app: &Gitok, cx: &Context<Self>) -> Vec<Row> {
        let needle = crate::app::operations::typed(&self.query, cx).to_lowercase();
        let mut rows = app.activity.rows(&self.repo);
        if !needle.is_empty() {
            rows.retain(|r| {
                r.header.to_lowercase().contains(&needle)
                    || r.output.to_lowercase().contains(&needle)
            });
        }
        rows
    }

    #[cfg(not(feature = "production"))]
    pub(in crate::app) fn search(&self, q: &str, w: &mut Window, cx: &mut Context<Self>) -> usize {
        self.query
            .update(cx, |field, cx| field.set_value(q.to_string(), w, cx));
        let owner = self.owner.upgrade().unwrap();
        self.filtered(owner.read(cx), cx).len()
    }

    fn current(&self, app: &Gitok) -> bool {
        Arc::ptr_eq(&self.session, &app.project.session)
            && app.navigation.repo() == Some(&self.repo)
    }

    #[cfg(not(feature = "production"))]
    pub(in crate::app) fn latest(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let id = self.owner.upgrade().and_then(|owner| {
            owner
                .read(cx)
                .activity
                .rows(&self.repo)
                .into_iter()
                .find_map(|row| row.id)
        });
        if let Some(id) = id {
            self.open(&id, w, cx);
        }
    }

    fn open(&mut self, id: &Arc<()>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if !self.current(owner.read(cx)) {
            return;
        }
        let Some(dialog) = self.id.take() else { return };
        w.close_dialog_by_id(dialog, cx);
        owner.update(cx, |app, cx| {
            if let Some(view) = app.show_activity(w, cx) {
                view.update(cx, |v, cx| {
                    if v.events.iter().any(|e| Arc::ptr_eq(&e.id, id)) {
                        v.focus = Some(id.clone());
                    }
                    cx.notify();
                });
            }
        });
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().gap_2().text_sm();
        let Some(owner) = self.owner.upgrade() else {
            return body;
        };
        let app = owner.read(cx);
        if !self.current(app) {
            return body.child(text::INVALID);
        }
        body = body
            .child(gitok_core::redact_diagnostic(
                &self.repo.display().to_string(),
            ))
            .child(text::HELP)
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.query)))
                    .child(
                        button("clear", text::CLEAR, true, cx)
                            .on_click(cx.listener(|p, _, w, cx| p.clear(w, cx))),
                    ),
            );
        let rows = self.filtered(app, cx);
        if rows.is_empty() {
            return body.child(if self.query.read(cx).value().trim().is_empty() {
                text::EMPTY
            } else {
                text::NO_MATCH
            });
        }
        let mut list = v_flex()
            .id("terminal-log")
            .max_h(w.viewport_size().height * 0.58)
            .overflow_y_scroll()
            .gap_3();
        for (i, row) in rows.into_iter().enumerate() {
            let mut header = h_flex().gap_2().child(div().flex_1().child(row.header));
            if let Some(id) = row.id {
                header = header.child(
                    button(("activity", i), text::ACTIVITY, true, cx)
                        .on_click(cx.listener(move |p, _, w, cx| p.open(&id, w, cx))),
                );
            }
            list = list.child(
                v_flex()
                    .gap_1()
                    .child(header)
                    .child(div().text_xs().child(row.output)),
            );
        }
        body.child(list)
    }
}
