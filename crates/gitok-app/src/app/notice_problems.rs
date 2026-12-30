//! Masalah operasi selama proyek terbuka. Pesan di halaman boleh ditutup
//! tanpa kehilangan langkah yang perlu diperiksa dari sidebar.
use super::{
    Gitok,
    notice::{Kind, Notice},
    queue::Action,
};
use gpui_kit::{Context, Window};
use std::{
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Default)]
pub(super) struct Problems(Vec<(Instant, Notice)>);

impl Problems {
    pub(super) fn remember(&mut self, notice: &Notice) {
        let Kind::Operation { repo, step, .. } = &notice.kind else {
            return;
        };
        self.0.retain(|(_, old)| !same_step(old, repo, step));
        self.0.push((Instant::now(), notice.clone()));
    }

    pub(super) fn resolved(&mut self, repo: &Path, action: &Action) -> bool {
        let before = self.0.len();
        self.0.retain(|(_, notice)| {
            if !same_step(notice, repo, action.name()) {
                return true;
            }
            if let (
                Kind::Operation {
                    push: Some(check), ..
                },
                Action::Push(target),
            ) = (&notice.kind, action)
            {
                return !check.matches(target);
            }
            false
        });
        before != self.0.len()
    }

    pub(super) fn for_repo(&self, path: &Path) -> impl Iterator<Item = &Notice> {
        self.0.iter().rev().map(|(_, notice)| notice).filter(
            move |notice| matches!(&notice.kind, Kind::Operation {repo, ..} if repo == path),
        )
    }

    pub(super) fn pending_pushes(
        &self,
    ) -> std::collections::HashMap<PathBuf, gitok_core::PushCheckpoint> {
        self.0
            .iter()
            .filter_map(|(_, notice)| {
                let Kind::Operation {
                    repo,
                    push: Some(check),
                    ..
                } = &notice.kind
                else {
                    return None;
                };
                Some((repo.clone(), check.checkpoint()?))
            })
            .collect()
    }

    pub(super) fn locks(&self) -> Vec<PathBuf> {
        self.0
            .iter()
            .filter_map(|(_, notice)| match &notice.kind {
                Kind::Operation { repo, .. } if index_lock_error(notice) => Some(repo.clone()),
                _ => None,
            })
            .collect()
    }

    pub(super) fn confirm_unlocked(&mut self, started: Instant, paths: &[PathBuf]) -> bool {
        let before = self.0.len();
        self.0
            .retain(|(time, notice)| *time > started || !unlocked(notice, paths));
        self.0.len() != before
    }
}

// Jangan menganggap sembarang pesan hook yang menyebut index.lock sebagai
// bukti kunci Git. Proses Git dijalankan dengan LC_ALL=C.
fn index_lock_error(notice: &Notice) -> bool {
    notice.text.lines().any(|line| {
        line.contains("Unable to create")
            && line.contains("index.lock")
            && line.contains("File exists")
    })
}

fn same_step(notice: &Notice, path: &Path, action: &str) -> bool {
    matches!(&notice.kind, Kind::Operation {repo, step, ..} if repo == path && *step == action)
}

pub(super) fn unlocked(notice: &Notice, paths: &[PathBuf]) -> bool {
    matches!(&notice.kind, Kind::Operation {repo, ..} if paths.contains(repo) && index_lock_error(notice))
}

impl Gitok {
    /// Buka hanya entri yang masih ada di status repo asal. Jangan memakai
    /// teks galat Git sebagai path berkas yang bisa langsung dibaca.
    pub(super) fn review_local_changes(
        &mut self,
        repo: &Path,
        path: &Path,
        staged_first: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use gitok_core::Area;
        if !self.git_ready() || !self.project.contains(repo) {
            return;
        }
        self.select(repo.to_owned(), window, cx);
        self.show_page(super::navigation::Page::Changes, cx);
        self.clear_news();
        let Some(status) = self.selected_repo().and_then(|node| node.status()) else {
            return;
        };
        let mut areas = [Area::Unstaged, Area::Staged, Area::Conflicts];
        if staged_first {
            areas.swap(0, 1);
        }
        let found = areas.into_iter().find_map(|area| {
            status
                .changes(area)
                .iter()
                .find(|change| {
                    change.path == path
                        || change.original.as_deref() == Some(path)
                        || change.path.starts_with(path)
                        || path.starts_with(&change.path)
                })
                .map(|change| (area, change.clone()))
        });
        if let Some((area, change)) = found {
            self.open_file(super::diff::Source::Area(area), change, cx);
        } else {
            self.close_file(cx);
            self.notice = Some(crate::i18n::operations::PATH_GONE.to_owned().into());
        }
        cx.notify();
    }

    pub(super) fn show_problem(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.project.contains(&path) {
            return;
        }
        let current = self.notice.as_ref().and_then(|notice| match &notice.kind {
            Kind::Operation { repo, step, .. } if *repo == path => Some(*step),
            _ => None,
        });
        let mut notices = self.project.problems.for_repo(&path);
        let next = current
            .and_then(|step| {
                notices.find(|n| same_step(n, &path, step))?;
                notices.next()
            })
            .or_else(|| self.project.problems.for_repo(&path).next())
            .cloned();
        drop(notices);
        let Some(notice) = next.or_else(|| {
            self.project
                .fetching
                .problem(&path)
                .map(|_| self.fetch_hint(&path).to_string().into())
        }) else {
            return;
        };
        let trigger = window.focused(cx);
        self.select(path, window, cx);
        self.project.problem_trigger = trigger;
        self.notice = Some(notice);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(step: &'static str, text: &'static str) -> Notice {
        Notice {
            kind: Kind::Operation {
                repo: "app".into(),
                step,
                diagnosis: None,
                expanded: false,
                review: None,
                push: None,
            },
            text: text.into(),
        }
    }

    #[test]
    fn retries_replace_only_the_same_step_in_the_same_repository() {
        let path = Path::new("app");
        let mut problems = Problems::default();
        problems.remember(&failure("fetch", "offline"));
        problems.remember(&failure("commit", "hook mentioned index.lock"));
        problems.remember(&failure("fetch", "denied"));
        assert!(problems.locks().is_empty());
        assert_eq!(problems.for_repo(path).count(), 2);
        assert_eq!(
            problems.for_repo(path).next().unwrap().text.as_ref(),
            "denied"
        );
        assert!(!problems.resolved(Path::new("other"), &Action::Fetch));
        assert!(problems.resolved(path, &Action::Fetch));
        assert_eq!(problems.for_repo(path).count(), 1);
        assert!(!problems.resolved(path, &Action::Fetch));
    }

    #[test]
    fn old_reads_cannot_clear_a_new_lock_failure() {
        let mut problems = Problems::default();
        let old = Instant::now() - std::time::Duration::from_secs(1);
        problems.remember(&failure(
            "stage",
            "fatal: Unable to create '.git/index.lock': File exists.",
        ));
        let locks = problems.locks();
        assert_eq!(locks, [PathBuf::from("app")]);
        assert!(!problems.confirm_unlocked(old, &locks));
        assert!(!problems.confirm_unlocked(Instant::now(), &["other".into()]));
        assert!(problems.confirm_unlocked(Instant::now(), &locks));
        assert!(problems.locks().is_empty());
    }
}
