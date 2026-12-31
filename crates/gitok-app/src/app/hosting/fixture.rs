//! Provider tanpa jaringan untuk tes dialog native.
use super::*;
use gitok_core::hosting::{Capabilities, Comment};

pub(in crate::app) struct Fixture;
fn page<T>(items: Vec<T>) -> Page<T> {
    Page {
        account: "test-user".into(),
        items,
        next: None,
    }
}

impl HostingProvider for Fixture {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            changes: "Merge Requests",
            merge_queue: false,
        }
    }
    fn issues(&self, closed: bool, after: Option<&str>) -> Result<Page<Issue>, Error> {
        let mut result = page(vec![Issue {
            number: 1,
            title: "Fix startup".into(),
            labels: vec!["bug".into()],
            assignees: vec!["test-user".into()],
            updated: "2026-12-01".into(),
        }]);
        if closed {
            result.items.clear()
        }
        if after.is_none() {
            result.next = Some("next".into());
        } else {
            result.account = "another".into();
        }
        Ok(result)
    }
    fn discussion(&self, _: u64, _: Option<&str>) -> Result<Discussion, Error> {
        Ok(Discussion {
            body: "Description".into(),
            comments: page(vec![Comment {
                author: "user".into(),
                body: "Comment".into(),
            }]),
        })
    }
    fn changes(&self, _: Option<&str>) -> Result<Page<ChangeRequest>, Error> {
        Ok(page(vec![ChangeRequest {
            number: 2,
            title: "Fix".into(),
            source: "feature".into(),
            head_repository: Some("fork/project".into()),
            head_oid: Some("a".repeat(40)),
            target: "main".into(),
            draft: false,
            author: "user".into(),
            review: Some("APPROVED".into()),
            checks: Some("PENDING".into()),
            requested: vec![],
        }]))
    }
    fn diff(&self, _: u64) -> Result<ChangeDiff, Error> {
        Ok(ChangeDiff {
            account: "test-user".into(),
            patch: "-old\n+new".into(),
        })
    }
    fn queue(&self, _: Option<&str>, _: Option<&str>) -> Result<Page<QueueEntry>, Error> {
        panic!("unsupported queue")
    }
}

impl Panel {
    pub(in crate::app) fn invalidated(&self) -> bool {
        self.stale && self.rows.is_empty() && self.account.is_none() && self.cancel.is_requested()
    }
    pub(in crate::app) fn pull_reviewed(&self) -> bool {
        self.pull.as_ref().is_some_and(|result| {
            result.as_ref().is_ok_and(|plan| {
                plan.branch() == "review/pr-2-aaaaaaaaaaaa" && !plan.path().exists()
            })
        }) && self
            .pull_revision(2)
            .is_some_and(|(source, _, _)| source == "fork/project")
    }
    pub(in crate::app) fn loaded(&self) -> bool {
        self.task.is_none()
    }
    pub(in crate::app) fn check_step(&mut self, step: usize, cx: &mut Context<Self>) -> bool {
        let ok = match step {
            0 => self.rows.len() == 1 && self.rows[0].matches(Filter::Mine, "test-user", "startup"),
            1 => self
                .thread
                .as_ref()
                .is_some_and(|d| d.comments.items.len() == 1),
            2 => {
                (!self.repository.is_gitlab()
                    || (self.item_label(2, "Fix") == "!2 Fix"
                        && self.open_label() == messages::OPEN_ON_GITLAB
                        && self
                            .repository
                            .item_url(true, 2)
                            .ends_with("/-/merge_requests/2")))
                    && self.rows.len() == 1
                    && self.rows[0].matches(Filter::Pending, "", "")
                    && !self.rows[0].matches(Filter::Awaiting, "", "")
            }
            3 => self.diff.as_deref() == Some("-old\n+new"),
            4 => self.next.as_deref() == Some("next"),
            5 => {
                self.rows.is_empty()
                    && self.account.is_none()
                    && self
                        .error
                        .as_ref()
                        .is_some_and(|s| *s == Error::AccountChanged)
            }
            6 => self.rows.len() == 1 && self.error.is_none(),
            7..=12 => self.error.is_some(),
            13 => self.rows.len() == 1 && self.error.is_none() && self.tab == Tab::Changes,
            _ => false,
        };
        match step {
            0 | 2 => {
                self.detail = Some((if step == 2 { 2 } else { 1 }, "Check".into(), step == 2));
                self.load(false, cx);
            }
            1 | 3 => {
                self.tab = if step == 1 { Tab::Changes } else { Tab::Issues };
                self.refresh(cx);
            }
            4 => self.load(true, cx),
            5 => self.refresh(cx),
            6 => {
                self.tab = Tab::Changes;
                self.clear();
                self.accept(Err(Error::MissingCli));
            }
            7 => self.accept(Err(Error::PermissionDenied)),
            8 => self.accept(Err(Error::Authentication)),
            9 => self.accept(Err(Error::AccessAs("test-user".into()))),
            10 => self.accept(Err(Error::Offline)),
            11 => self.accept(Err(Error::RateLimit)),
            12 | 13 => self.refresh(cx),
            _ => {}
        }
        ok
    }
}
