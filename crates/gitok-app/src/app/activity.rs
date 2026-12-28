//! Riwayat terbatas di memori. Jangan simpan output perintah, isi file,
//! perintah agent, atau alamat remote.
use super::{
    Gitok,
    navigation::Page,
    queue::{Action, Job, Outcome},
};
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
use std::{collections::VecDeque, path::PathBuf};

#[derive(Default)]
pub(super) struct Activity(VecDeque<Event>);

#[derive(Clone)]
struct Event {
    repo: PathBuf,
    time: String,
    branch: String,
    step: String,
    result: &'static str,
    deleted: Option<Commit>,
    committed: Option<String>,
}

impl Activity {
    #[cfg(not(feature = "production"))]
    pub(super) fn last_failed(&self, repo: &std::path::Path, step: &str) -> bool {
        self.0.front().is_some_and(|event| {
            event.repo == repo && event.step == step && event.result == "Failed"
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
                    SyncStep::CommitPointers { .. } => "commit pointers",
                    SyncStep::Pull { .. } => "pull",
                    SyncStep::CommitStaged { .. } => "commit staged",
                    SyncStep::Push { .. } => "push",
                };
                format!("Smart Sync {}/{} · {label}", i + 1, plan.steps.len())
            }
            Action::DeleteBranch(b) => format!("delete branch {}", b.name),
            action => action.name().into(),
        };
        let state = match result {
            Ok(
                Outcome::PullConflicts(_)
                | Outcome::StashConflicts
                | Outcome::Merge(gitok_core::Merged::Conflicts { .. }),
            ) => "Conflicts",
            Ok(Outcome::NoMessage(_)) => "No message",
            Ok(_) => "Done",
            Err(GitError::Cancelled(_)) => "Stopped",
            Err(_) => "Failed",
        };
        self.0.push_front(Event {
            repo: job.repo.clone(),
            time: jiff::Timestamp::now()
                .strftime("%Y-%m-%d %H:%M:%S UTC")
                .to_string(),
            branch: branch.unwrap_or_else(|| "Unknown branch".into()),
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
        self.0.truncate(200);
    }
}

pub(super) struct ActivityView {
    owner: WeakEntity<Gitok>,
    id: Option<DialogId>,
    repo: PathBuf,
    events: Vec<Event>,
    pub(super) log: Option<Result<Vec<ReflogEntry>, GitError>>,
    pub(super) history: bool,
    pub(super) undo: Option<String>,
}

impl Gitok {
    pub(super) fn show_activity(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<ActivityView>> {
        if window.has_active_dialog(cx) {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let events = self
            .activity
            .0
            .iter()
            .filter(|e| e.repo == repo)
            .cloned()
            .collect::<Vec<_>>();
        let candidate = self.selected_repo().and_then(|node| {
            let branch = &node.status()?.branch;
            let last = events.first()?;
            if last.committed.is_some()
                && last.committed == branch.oid
                && last.branch == super::repositories::branch_label(branch)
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
            ActivityView {
                owner,
                id: None,
                repo,
                history: events.is_empty(),
                events,
                log: None,
                undo: None,
            }
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title("Activity and Recovery")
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
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("New branch name"));
        name.update(cx, |state, cx| state.set_value(default, window, cx));
        let field = name.clone();
        let owner = cx.entity().downgrade();
        window.focus(&name.focus_handle(cx), cx);
        window.open_dialog(cx, move |dialog, _, cx| {
            let owner = owner.clone();
            let path = repo.clone();
            let hash = oid.clone();
            let input = field.clone();
            let description = format!(
                "Create a new branch at {oid}. Your current branch, staged changes and working files will stay in place."
            );
            dialog
                .title("Create recovery branch")
                .centered()
                .width(px(490.))
                .child(description)
                .child(Input::new(&field))
                .child(button("make-recovery", "Create branch", true, cx).on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |app, cx| {
                        app.recover(&path,&hash,&input,window,cx);
                    });
                }))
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
                    event.branch == super::repositories::branch_label(&status.branch)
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
        let mut list = div().id("activity").h(px(212.)).overflow_y_scroll();
        let preview = |i, commit: &Commit| {
            let target = commit.clone();
            button(
                ("preview-reflog", i),
                format!("View {}", commit.short_oid()),
                true,
                cx,
            )
            .on_click(
                cx.listener(move |view, _, window, cx| view.preview(target.clone(), window, cx)),
            )
        };
        if self.history {
            list = match &self.log {
                None => list.child("Reading local reflog…"),
                Some(Err(e)) => list.child(e.to_string()),
                Some(Ok(entries)) if entries.is_empty() => list.child("No local reflog entries."),
                Some(Ok(entries)) => {
                    list.children(entries.iter().enumerate().map(|(i, entry)| {
                        h_flex()
                            .py_1()
                            .gap_2()
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .flex_1()
                                    .child(div().truncate().child(entry.commit.subject.clone()))
                                    .child(div().truncate().text_size(theme::TINY).child(format!(
                                        "{} · {}",
                                        entry.operation, entry.selector
                                    ))),
                            )
                            .child(preview(i, &entry.commit))
                    }))
                }
            };
        } else if self.events.is_empty() {
            list = list.child("No Gitok operations for this repository in this window yet.");
        } else {
            list = list.children(self.events.iter().enumerate().map(|(i, event)| {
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
                                    .child(format!("{} · {}", event.result, event.step)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(theme::TINY)
                                    .child(format!("{} · {}", event.time, event.branch)),
                            ),
                    )
                    .children(event.deleted.as_ref().map(|commit| preview(i, commit)))
                    .children(self.undo.as_ref().filter(|_| i == 0).map(|oid| {
                        button(
                            "review-undo",
                            format!("Review undo {}", &oid[..7]),
                            true,
                            cx,
                        )
                        .on_click(cx.listener(|view, _, window, cx| view.review_undo(window, cx)))
                    }))
            }));
        }
        v_flex().gap_2().text_sm()
            .child(div().truncate().child(super::repositories::short_path(&self.repo)))
            .child(h_flex().gap_2().children([(false,"This window"),(true,"Local reflog")].into_iter().map(|(history,label)|choice(label,self.history==history,cx).on_click(cx.listener(move|view,_,_,cx|{view.history=history;cx.notify();})))))
            .child(list)
            .child(div().text_size(theme::SMALL).child("View a commit to inspect its files and choose Recover. Reflogs expire and cannot guarantee recovery of uncommitted changes."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        } = &history.0[0];
        assert_eq!(recorded, &repo);
        assert!(!time.contains("dummy"));
        assert_eq!(branch, "main");
        assert_eq!(step, "commit");
        assert_eq!(*result, "Failed");
        assert!(deleted.is_none() && committed.is_none());
    }
}
