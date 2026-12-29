//! Riwayat kunjungan hanya berlaku pada proyek terbuka. Simpan target
//! Git, bukan tampilan, pekerjaan latar belakang, atau isi diff.
use super::{Gitok, Navigation, Page, Source};
use gitok_core::{Area, Change, Commit};
use gpui_kit::{Context, Window};
use std::path::PathBuf;

const LIMIT: usize = 100;

#[derive(Clone, PartialEq)]
struct Visit {
    repo: PathBuf,
    page: Page,
    commit: Option<Commit>,
    comparison: Option<crate::app::compare::Range>,
    file: Option<Change>,
    area: Option<Area>,
}

#[derive(Default)]
pub(super) struct Trail {
    past: Vec<Visit>,
    future: Vec<Visit>,
    pub(super) restoring: bool,
}

impl Navigation {
    fn visit(&self) -> Option<Visit> {
        let repo = self.repo.clone()?;
        let mut visit = Visit {
            repo,
            page: self.page,
            commit: None,
            comparison: None,
            file: None,
            area: None,
        };
        // Stash dapat dihapus dan nomornya dipakai ulang. Kembali ke daftarnya.
        if self.page == Page::Stashes {
            return Some(visit);
        }
        if let Some(opened) = &self.tab.commit {
            visit.commit = Some(opened.commit.clone());
            visit.comparison = opened.comparison.clone();
        }
        if let Some(file) = &self.tab.file {
            visit.file = Some(file.change.clone());
            match &file.source {
                Source::Compare(_) => {}
                Source::Area(area) => visit.area = Some(*area),
                Source::Commit(commit) => visit.commit = Some(commit.clone()),
            }
        }
        Some(visit)
    }

    pub(super) fn remember_visit(&mut self) {
        if self.trail.restoring {
            return;
        }
        if let Some(visit) = self.visit() {
            self.trail.future.clear();
            if self.trail.past.last() != Some(&visit) {
                if self.trail.past.len() >= LIMIT {
                    self.trail.past.remove(0);
                }
                self.trail.past.push(visit);
            }
        }
    }

    pub(in crate::app) fn can_visit(&self, forward: bool) -> bool {
        let stack = if forward {
            &self.trail.future
        } else {
            &self.trail.past
        };
        !stack.is_empty()
    }
}

impl Gitok {
    pub(in crate::app) fn revisit(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_covered() || self.operations.is_closing() {
            return;
        }
        let Some(current) = self.navigation.visit() else {
            return;
        };
        let dest = loop {
            let trail = &mut self.navigation.trail;
            let stack = if forward {
                &mut trail.future
            } else {
                &mut trail.past
            };
            let Some(mut next) = stack.pop() else {
                cx.notify();
                return;
            };
            let Some(repo) = self.project.workspace().and_then(|w| w.find(&next.repo)) else {
                continue;
            };
            if let (Some(area), Some(file)) = (next.area, &next.file) {
                let Some(found) = repo
                    .status()
                    .and_then(|status| status.changes(area).iter().find(|c| c.path == file.path))
                else {
                    continue;
                };
                next.file = Some(found.clone());
            }
            if next != current {
                break next;
            }
        };
        let trail = &mut self.navigation.trail;
        if forward {
            trail.past.push(current);
        } else {
            trail.future.push(current);
        }
        trail.restoring = true;
        if self.navigation.go_to(dest.repo) {
            self.navigation.tab.restore = None;
            self.navigation.tab.revision = None;
            self.restore_layout(cx);
            self.clear_names(window, cx);
        }
        self.clear_news();
        if !self.navigation.show(dest.page) {
            self.navigation.close_file();
            self.navigation.close_commit();
            self.navigation.close_timeline();
        }
        self.load_listing(cx);
        let source = if let Some(range) = dest.comparison {
            let source = Source::Compare(range.pair.clone());
            self.open_comparison(range, cx);
            Some(source)
        } else if let Some(commit) = dest.commit {
            self.open_details(commit.clone(), None, cx);
            Some(Source::Commit(commit))
        } else {
            dest.area.map(Source::Area)
        };
        if let (Some(source), Some(file)) = (source, dest.file) {
            self.open_file(source, file, cx);
        }
        self.navigation.trail.restoring = false;
        cx.notify();
    }
}
