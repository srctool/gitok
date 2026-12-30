//! Check remote membaca tujuan yang gagal. Tidak memasukkan Push ke antrean.
use super::{
    Gitok,
    notice::{BatchFailure, Kind, Notice},
};
use crate::i18n::operations as operations_text;
use gitok_core::{PushCheckpoint, PushReceipt, PushTarget};
use gpui_kit::{AppContext as _, Context, Window};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Debug, PartialEq)]
enum Source {
    Live(PushTarget),
    Interrupted {
        saved: PushCheckpoint,
        checked: Option<PushTarget>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct PushCheck {
    source: Source,
    worktree: Option<Arc<gitok_core::WorktreeGuard>>,
    pending: Option<Arc<()>>,
    result: Option<String>,
}

impl PushCheck {
    pub(super) fn new(job: &super::queue::Job, target: PushTarget) -> Self {
        Self {
            worktree: job.worktree(),
            source: Source::Live(target),
            pending: None,
            result: None,
        }
    }

    pub(super) fn interrupted(repo: &std::path::Path, saved: PushCheckpoint) -> Self {
        Self {
            worktree: gitok_core::WorktreeGuard::capture(repo).map(Arc::new),
            source: Source::Interrupted {
                saved,
                checked: None,
            },
            pending: None,
            result: None,
        }
    }

    pub(super) fn recovered(&self) -> bool {
        matches!(self.source, Source::Interrupted { .. })
    }

    pub(super) fn target(&self) -> Option<&PushTarget> {
        match &self.source {
            Source::Live(target) => Some(target),
            Source::Interrupted { checked, .. } => checked.as_ref(),
        }
    }

    pub(super) fn checkpoint(&self) -> Option<PushCheckpoint> {
        match &self.source {
            Source::Live(target) => PushCheckpoint::capture(target),
            Source::Interrupted { saved, .. } => Some(saved.clone()),
        }
    }

    pub(super) fn matches(&self, target: &PushTarget) -> bool {
        match &self.source {
            Source::Live(original) => original == target,
            Source::Interrupted { saved, .. } => {
                PushCheckpoint::capture(target).as_ref() == Some(saved)
            }
        }
    }

    pub(super) fn checking(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn summary(&self) -> String {
        let (commit, label) = match &self.source {
            Source::Live(target) => (
                target.commit.as_str(),
                target.push_config.label().unwrap_or_default(),
            ),
            Source::Interrupted { saved, .. } => (saved.commit(), saved.label()),
        };
        let state = if self.checking() {
            operations_text::CHECKING_REMOTE
        } else {
            self.result
                .as_deref()
                .unwrap_or(operations_text::PUSH_NOT_CONFIRMED)
        };
        crate::i18n::remotes::push_check(state, commit, &label)
    }
}

impl Gitok {
    pub(super) fn check_remote(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_remote_check(false, window, cx);
    }

    pub(super) fn check_batch_remote(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_remote_check(true, window, cx);
    }

    fn receipt_source<'a>(
        batch: bool,
        failure: &'a mut Option<BatchFailure>,
        notice: &'a mut Option<Notice>,
    ) -> Option<(&'a PathBuf, &'a mut PushCheck)> {
        if batch {
            let failure = failure.as_mut()?;
            return Some((&failure.repo, failure.push.as_deref_mut()?));
        }
        let Notice {
            kind:
                Kind::Operation {
                    repo,
                    push: Some(check),
                    ..
                },
            ..
        } = notice.as_mut()?
        else {
            return None;
        };
        Some((repo, check))
    }

    fn start_remote_check(&mut self, batch: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.git_ready()
            || (batch
                && !self
                    .batch_failure
                    .as_ref()
                    .is_some_and(|f| self.is_open_now(&f.project)))
        {
            return;
        }
        let Some((repo, check)) =
            Self::receipt_source(batch, &mut self.batch_failure, &mut self.notice)
        else {
            return;
        };
        if check.checking() {
            return;
        }
        let path = repo.clone();
        if !self.project.contains(&path) {
            return;
        }
        let session = self.project.session.clone();
        let token = Arc::new(());
        check.pending = Some(token.clone());
        let mut source = check.source.clone();
        let worktree = check.worktree.clone();
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let (source, result) = cx
                .background_spawn(async move {
                    if !worktree.is_some_and(|guard| guard.matches(&path)) {
                        return (
                            source,
                            Err(gitok_core::GitError::Failed(
                                operations_text::PUSH_TARGET_UNKNOWN.into(),
                            )),
                        );
                    }
                    let result = match &mut source {
                        Source::Live(target) => gitok_core::check_push(&path, target),
                        Source::Interrupted { saved, checked } => match saved.check(&path) {
                            Some((target, receipt)) => {
                                *checked = Some(target);
                                Ok(receipt)
                            }
                            None => {
                                *checked = None;
                                Ok(PushReceipt::Unknown)
                            }
                        },
                    };
                    (source, result)
                })
                .await;
            let _ = owner.update(cx, |app, cx| {
                let Some((repo, check)) =
                    Self::receipt_source(batch, &mut app.batch_failure, &mut app.notice)
                else {
                    return;
                };
                if !check
                    .pending
                    .as_ref()
                    .is_some_and(|id| Arc::ptr_eq(id, &token))
                {
                    return;
                }
                check.pending = None;
                if !Arc::ptr_eq(&session, &app.project.session) {
                    cx.notify();
                    return;
                }
                check.source = source;
                let message = match &result {
                    Ok(PushReceipt::Found) => {
                        let target = check.target().expect("receipt for a verified target");
                        app.confirmed_pushes.insert(repo.clone(), target.clone());
                        app.project
                            .problems
                            .resolved(repo, &super::queue::Action::Push(target.clone()));
                        operations_text::COMMIT_FOUND_ON_REMOTE.into()
                    }
                    Ok(PushReceipt::BranchMissing) => {
                        app.confirmed_pushes.remove(repo);
                        operations_text::REMOTE_BRANCH_NOT_FOUND.into()
                    }
                    Ok(PushReceipt::Missing) => {
                        app.confirmed_pushes.remove(repo);
                        operations_text::COMMIT_NOT_FOUND.into()
                    }
                    Ok(PushReceipt::Unknown) if check.target().is_none() => {
                        operations_text::PUSH_TARGET_UNKNOWN.into()
                    }
                    Ok(PushReceipt::Unknown) => operations_text::PUSH_UNKNOWN.into(),
                    Err(error) => gitok_core::redact_diagnostic(&error.to_string()),
                };
                check.result = Some(message);
                if !batch
                    && !matches!(result, Ok(PushReceipt::Found))
                    && let Some(notice) = &app.notice
                {
                    app.project.problems.remember(notice);
                }
                cx.notify();
            });
        })
        .detach();
    }
}
