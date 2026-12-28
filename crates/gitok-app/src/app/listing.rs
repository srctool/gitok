//! Isi setiap tab, dan pembacaannya di latar belakang.

use std::sync::Arc;

use gitok_core::{BranchEntry, GitError, RemoteEntry, RepoStatus, Stash, Worktrees};
use gpui_kit::{AppContext as _, Context, Task};

use super::{
    Gitok, changes,
    history::{self, HistoryRow},
    navigation::Page,
};

/// Jumlah commit yang dibaca di awal, dan ditambahkan setiap kali diminta.
pub(super) const LOG_STEP: usize = 200;

/// Isi tab yang tidak ikut dibaca bersama status semua repo.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Listing {
    History {
        rows: Arc<Vec<HistoryRow>>,
        graph: Arc<history::Graph>,
        commits: usize,
        fetched: Option<std::time::SystemTime>,
        has_more: bool,
    },
    Branches(Arc<Vec<BranchEntry>>),
    Stashes(Arc<Vec<Stash>>),
    Worktrees(Arc<Worktrees>),
    Remotes(Arc<Vec<RemoteEntry>>),
}

fn history_of(listing: &Option<Result<Listing, GitError>>) -> Option<&[HistoryRow]> {
    match listing {
        Some(Ok(Listing::History { rows, .. })) => Some(rows),
        _ => None,
    }
}

impl Gitok {
    /// Baca isi tab ini. Isi lama tetap tampil sampai yang baru siap.
    pub(super) fn load_listing(&mut self, cx: &mut Context<Self>) {
        if !self.git_ready() {
            return;
        }
        let all_branches = self.navigation.tab().all_branches;
        let filter = self.navigation.tab().filter.clone();
        let (page, limit) = (self.navigation.page(), self.navigation.tab().log_limit);
        let repo = self.selected_repo().and_then(|repo| {
            let has_commits = repo.status()?.branch.oid.is_some();
            Some((repo.path.clone(), has_commits))
        });
        let root = repo.as_ref().and_then(|(path, _)| {
            self.project
                .workspace()?
                .root_for(path)
                .map(ToOwned::to_owned)
        });
        let (Some((repo, has_commits)), Some(root)) = (repo, root) else {
            self.navigation.set_listing(None);
            self.navigation.read(Task::ready(()), cx);
            return;
        };
        if page == Page::Changes {
            self.navigation.read(Task::ready(()), cx);
            return;
        }
        let reading = cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    Ok(match page {
                        Page::Changes | Page::History => {
                            // `git log` gagal di repo yang belum punya commit.
                            let (log, fetched) = if let Some(filter) = filter {
                                filter.log_with_fetch_time(&repo, limit)?
                            } else if has_commits {
                                (gitok_core::graph_log(&repo, limit, all_branches)?, None)
                            } else {
                                (gitok_core::Log::default(), None)
                            };
                            let commits = log.commits.len();
                            let has_more = log.has_more;
                            let rows = history::rows(log);
                            Listing::History {
                                commits,
                                fetched,
                                has_more,
                                graph: Arc::new(history::Graph::new(&rows)),
                                rows: Arc::new(rows),
                            }
                        }
                        Page::Branches => Listing::Branches(Arc::new(gitok_core::branches(&repo)?)),
                        Page::Stashes => Listing::Stashes(Arc::new(gitok_core::stashes(&repo)?)),
                        Page::Worktrees => {
                            Listing::Worktrees(Arc::new(gitok_core::worktrees(&root, &repo)?))
                        }
                        Page::Remotes => Listing::Remotes(Arc::new(gitok_core::remotes(&repo)?)),
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let result = Some(result);
                let tab = this.navigation.tab();
                if tab.listing == result {
                    return;
                }
                // Commit baru di atasnya tidak boleh mendorong yang sedang
                // dibaca.
                if let (Some(top), Some(before), Some(after)) = (
                    tab.listing_place.top_row(),
                    history_of(&tab.listing),
                    history_of(&result),
                ) && let Some(rows) = history::moved_by(before, top, after)
                {
                    tab.listing_place.make_room(rows);
                }
                this.navigation.set_listing(result);
                cx.notify();
            });
        });
        self.navigation.read(reading, cx);
    }

    /// Ringkasan isi tab di footer.
    pub(super) fn summary(&self, status: &RepoStatus) -> String {
        let plural = |count: usize, one: &str, many: &str| match count {
            1 => format!("1 {one}"),
            _ => format!("{count} {many}"),
        };
        let tab = self.navigation.tab();
        if let Some(commit) = &tab.commit {
            return match &commit.details {
                Some(Ok(details)) => plural(details.changes.len(), "file changed", "files changed"),
                _ => String::new(),
            };
        }
        if let Some(timeline) = &tab.timeline {
            return timeline.summary();
        }
        match &tab.listing {
            _ if self.navigation.page() == Page::Changes => changes::summary(status),
            Some(Ok(Listing::History {
                commits, has_more, ..
            })) => {
                let count = plural(*commits, "commit", "commits");
                if *has_more {
                    format!("Latest {count}")
                } else {
                    count
                }
            }
            Some(Ok(Listing::Branches(all))) => {
                let remote = all.iter().filter(|branch| branch.is_remote).count();
                let local = all.len() - remote;
                match remote {
                    0 => format!("{local} local"),
                    _ => format!("{local} local, {remote} only on the remote"),
                }
            }
            Some(Ok(Listing::Stashes(all))) => plural(all.len(), "stash", "stashes"),
            Some(Ok(Listing::Worktrees(all))) => plural(all.entries.len(), "worktree", "worktrees"),
            Some(Ok(Listing::Remotes(all))) => plural(all.len(), "remote", "remotes"),
            _ => String::new(),
        }
    }
}
