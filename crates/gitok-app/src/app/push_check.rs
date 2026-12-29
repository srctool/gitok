//! Check remote membaca tujuan yang gagal. Tidak memasukkan Push ke antrean.
use super::{
    Gitok,
    notice::{BatchFailure, Kind, Notice},
};
use crate::i18n::operations as operations_text;
use gitok_core::{PushReceipt, PushTarget};
use gpui_kit::{AppContext as _, Context, Window};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct PushCheck {
    pub(super) target: PushTarget,
    pending: Option<Arc<()>>,
    result: Option<String>,
}

impl PushCheck {
    pub(super) fn new(target: PushTarget) -> Self {
        Self {
            target,
            pending: None,
            result: None,
        }
    }

    pub(super) fn checking(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn summary(&self) -> String {
        let label = self.target.push_config.label().unwrap_or_default();
        let sha = self.target.commit.chars().take(8).collect::<String>();
        let state = if self.checking() {
            operations_text::CHECKING_REMOTE
        } else {
            self.result
                .as_deref()
                .unwrap_or(operations_text::PUSH_NOT_CONFIRMED)
        };
        format!("{state} · {sha} → {label}")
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
        let token = Arc::new(());
        check.pending = Some(token.clone());
        let target = check.target.clone();
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = cx
                .background_spawn(async move { gitok_core::check_push(&path, &target) })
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
                let confirmed = matches!(result, Ok(PushReceipt::Found));
                let message = match result {
                    Ok(PushReceipt::Found) => {
                        app.confirmed_pushes
                            .insert(repo.clone(), check.target.clone());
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
                    Ok(PushReceipt::Unknown) => operations_text::PUSH_UNKNOWN.into(),
                    Err(error) => gitok_core::redact_diagnostic(&error.to_string()),
                };
                check.result = Some(message);
                if confirmed {
                    app.project
                        .problems
                        .resolved(repo, &super::queue::Action::Push(check.target.clone()));
                }
                cx.notify();
            });
        })
        .detach();
    }
}
