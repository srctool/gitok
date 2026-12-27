//! Yang sedang dilihat pengguna: repo, tab, dan yang dibuka di dalamnya.
//!
//! Setiap pembacaan disimpan bersama tempat hasilnya ditampilkan. Berpindah
//! repo atau tab membuang keduanya sekaligus, dan GPUI tidak melanjutkan task
//! yang sudah dibuang. Karena itu hasil yang terlambat tidak pernah muncul di
//! repo atau tab yang lain.

use std::path::{Path, PathBuf};

use gitok_core::{Area, Change, GitError, Stash};
use gpui_kit::{Context, Task, Window};

use super::{
    Gitok,
    changes::Arrival,
    diff::OpenedFile,
    file_history::Timeline,
    history::OpenedCommit,
    listing::{LOG_STEP, Listing},
};
use crate::{components::ListPlace, motion::Since};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    Changes,
    History,
    Branches,
    Stashes,
    Worktrees,
    Remotes,
}

impl Page {
    pub(super) const ALL: [Self; 6] = [
        Self::Changes,
        Self::History,
        Self::Branches,
        Self::Stashes,
        Self::Worktrees,
        Self::Remotes,
    ];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Changes => "Changes",
            Self::History => "History",
            Self::Branches => "Branches",
            Self::Stashes => "Stashes",
            Self::Worktrees => "Worktrees",
            Self::Remotes => "Remotes",
        }
    }
}

/// Hanya bisa diubah lewat fungsi di sini, supaya yang lama tidak pernah
/// tertinggal di tempat yang baru.
#[derive(Default)]
pub(super) struct Navigation {
    /// Akar repo yang sedang ditampilkan.
    repo: Option<PathBuf>,
    page: Page,
    tab: Tab,
}

/// Semua yang hanya berlaku untuk satu tab di satu repo.
pub(super) struct Tab {
    /// Isi tab selain Changes; `None` sampai selesai dibaca.
    pub(super) listing: Option<Result<Listing, GitError>>,
    /// Pembacaan `listing` yang sedang berjalan.
    reading: Task<()>,
    /// Pencarian proyek dari worktree yang baru saja ditekan.
    opening: Task<()>,
    /// Jumlah commit yang dibaca di tab History.
    pub(super) log_limit: usize,
    pub(super) all_branches: bool,
    pub(super) first_lane: usize,
    /// Commit atau stash yang sedang dibuka.
    pub(super) commit: Option<OpenedCommit>,
    pub(super) timeline: Option<Timeline>,
    /// File yang diff-nya sedang dibuka.
    pub(super) file: Option<OpenedFile>,
    /// Yang sudah dipindahkan git, tetapi belum terbaca di tempat barunya.
    moved: Vec<(Area, PathBuf)>,
    pub(super) arrivals: Vec<Arrival>,
    pub(super) changes_place: ListPlace,
    pub(super) listing_place: ListPlace,
    pub(super) commit_place: ListPlace,
}

impl Default for Tab {
    fn default() -> Self {
        Self {
            listing: None,
            reading: Task::ready(()),
            opening: Task::ready(()),
            log_limit: LOG_STEP,
            all_branches: false,
            first_lane: 0,
            commit: None,
            timeline: None,
            file: None,
            moved: Vec::new(),
            arrivals: Vec::new(),
            changes_place: ListPlace::default(),
            listing_place: ListPlace::default(),
            commit_place: ListPlace::default(),
        }
    }
}

impl Navigation {
    /// Mulai di tab Changes milik `repo`, atau repo utama bila tidak disebut.
    pub(super) fn starting_at(repo: Option<PathBuf>) -> Self {
        Self {
            repo,
            ..Self::default()
        }
    }

    pub(super) fn repo(&self) -> Option<&PathBuf> {
        self.repo.as_ref()
    }

    pub(super) fn page(&self) -> Page {
        self.page
    }

    pub(super) fn tab(&self) -> &Tab {
        &self.tab
    }

    /// Pindah ke `repo` di tab yang sama. `false` bila sudah di sana.
    pub(super) fn go_to(&mut self, repo: PathBuf) -> bool {
        let moves = self.repo.as_ref() != Some(&repo);
        if moves {
            self.repo = Some(repo);
            self.reset();
        }
        moves
    }

    /// Pindah ke tab `page` di repo yang sama. `false` bila sudah di sana.
    fn show(&mut self, page: Page) -> bool {
        let moves = self.page != page;
        if moves {
            self.page = page;
            self.reset();
        }
        moves
    }

    /// Buang yang tampil beserta semua yang masih dibaca untuknya.
    pub(super) fn reset(&mut self) {
        self.tab = Tab::default();
    }

    /// Simpan pembacaan isi tab ini, menggantikan yang masih berjalan.
    pub(super) fn read(&mut self, reading: Task<()>) {
        self.tab.reading = reading;
    }

    pub(super) fn set_listing(&mut self, listing: Option<Result<Listing, GitError>>) {
        self.tab.listing = listing;
    }

    pub(super) fn set_history_scope(&mut self, all: bool) -> bool {
        if self.page != Page::History || self.tab.all_branches == all {
            return false;
        }
        self.reset();
        self.tab.all_branches = all;
        true
    }

    pub(super) fn show_more_commits(&mut self) {
        self.tab.log_limit += LOG_STEP;
    }

    pub(super) fn show_lanes_from(&mut self, first: usize) {
        self.tab.first_lane = first;
    }

    /// Simpan pencarian proyek yang memuat sebuah worktree. Bila pengguna
    /// berpindah sebelum selesai, proyeknya tidak jadi dibuka.
    pub(super) fn open_project_later(&mut self, opening: Task<()>) {
        self.tab.opening = opening;
    }

    pub(super) fn open_timeline(&mut self, timeline: Timeline) {
        self.tab.commit = None;
        self.tab.file = None;
        self.tab.timeline = Some(timeline);
    }

    pub(super) fn timeline_mut(&mut self) -> Option<&mut Timeline> {
        self.tab.timeline.as_mut()
    }

    pub(super) fn close_timeline(&mut self) -> bool {
        if self.tab.timeline.take().is_none() {
            return false;
        }
        self.tab.file = None;
        true
    }

    pub(super) fn open_commit(&mut self, commit: OpenedCommit) {
        self.tab.file = None;
        self.tab.commit_place = ListPlace::default();
        self.tab.commit = Some(commit);
    }

    pub(super) fn commit_mut(&mut self) -> Option<&mut OpenedCommit> {
        self.tab.commit.as_mut()
    }

    pub(super) fn open_file(&mut self, file: OpenedFile) {
        self.tab.file = Some(file);
    }

    pub(super) fn file_mut(&mut self) -> Option<&mut OpenedFile> {
        self.tab.file.as_mut()
    }

    /// Git memindahkan `changes` ke `area`. Disorot setelah terbaca di sana.
    pub(super) fn has_moved<'a>(
        &mut self,
        repo: &Path,
        area: Area,
        changes: impl IntoIterator<Item = &'a Change>,
    ) {
        if self.repo.as_deref() == Some(repo) {
            let paths = changes
                .into_iter()
                .map(|change| (area, change.path.clone()));
            self.tab.moved.extend(paths);
        }
    }

    /// Status baru sudah terbaca: sorot yang benar-benar ada di tempat barunya.
    pub(super) fn show_arrivals(&mut self, changes: impl Fn(Area) -> Vec<Change>, since: Since) {
        let moved = std::mem::take(&mut self.tab.moved);
        if !moved.is_empty() {
            self.tab.arrivals = Arrival::all(moved, changes, since);
        }
    }

    /// `false` bila tidak ada yang terbuka.
    pub(super) fn close_file(&mut self) -> bool {
        self.tab.file.take().is_some()
    }

    /// Tutup yang paling baru dibuka. `false` bila tidak ada.
    fn close_last(&mut self) -> bool {
        self.close_file() || self.close_commit() || self.close_timeline()
    }

    /// Kembali ke daftar. `false` bila sudah di sana.
    fn close_commit(&mut self) -> bool {
        self.tab.commit.take().is_some_and(|_| {
            // File yang terbuka adalah bagian dari commit itu.
            self.tab.file = None;
            true
        })
    }
}

/// Posisi di bawah atau di atas `current` dalam daftar berisi `count`, atau
/// ujungnya bila belum ada yang dipilih. `None` bila sudah di ujung.
pub(super) fn step(current: Option<usize>, count: usize, forward: bool) -> Option<usize> {
    let next = match (current, forward) {
        (None, true) => Some(0),
        (None, false) => count.checked_sub(1),
        (Some(ix), true) => ix.checked_add(1),
        (Some(ix), false) => ix.checked_sub(1),
    };
    next.filter(|ix| *ix < count)
}

impl Gitok {
    pub(super) fn select(&mut self, repo: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.close_settings(cx);
        self.close_chooser(cx);
        if self.navigation.go_to(repo) {
            self.clear_news();
            self.clear_names(window, cx);
            self.load_listing(cx);
            cx.notify();
        }
    }

    pub(super) fn show_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.navigation.show(page) {
            self.clear_news();
            self.load_listing(cx);
            cx.notify();
        } else {
            // Menekan tab yang sama kembali ke daftarnya.
            self.close_commit(cx);
            if self.navigation.close_timeline() {
                cx.notify();
            }
        }
    }

    /// Tutup yang paling baru dibuka.
    pub(super) fn back(&mut self, cx: &mut Context<Self>) {
        if self.close_settings(cx) || self.close_chooser(cx) {
            return;
        }
        if self.navigation.tab().commit.is_none() && self.close_blame(cx) {
            return;
        }
        if self.navigation.close_last() {
            cx.notify();
        }
    }

    pub(super) fn close_commit(&mut self, cx: &mut Context<Self>) {
        if self.navigation.close_commit() {
            cx.notify();
        }
    }

    /// Hilangkan dari layar tanpa menunggu daftarnya dibaca ulang, supaya
    /// tidak bisa dipakai lagi.
    pub(super) fn forget_stash(&mut self, stash: &Stash) {
        if let Some(Ok(Listing::Stashes(all))) = &mut self.navigation.tab.listing {
            let left = all.iter().filter(|other| *other != stash).cloned();
            *all = left.collect::<Vec<_>>().into();
        }
        let opened = self.navigation.tab.commit.as_ref();
        if opened.is_some_and(|opened| opened.stash.as_ref() == Some(stash)) {
            self.navigation.close_commit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tab yang sudah berisi, seperti setelah selesai dibaca.
    fn filled(navigation: &mut Navigation) {
        let error = GitError::Failed("old content".into());
        navigation.tab.listing = Some(Err(error));
        navigation.tab.log_limit = LOG_STEP * 3;
    }

    fn is_empty(navigation: &Navigation) -> bool {
        navigation.tab.listing.is_none() && navigation.tab.log_limit == LOG_STEP
    }

    #[test]
    fn arrows_stop_at_both_ends() {
        assert_eq!(step(None, 3, true), Some(0));
        assert_eq!(step(None, 3, false), Some(2));
        assert_eq!(step(Some(1), 3, true), Some(2));
        assert_eq!(step(Some(1), 3, false), Some(0));
        assert_eq!(step(Some(2), 3, true), None);
        assert_eq!(step(Some(0), 3, false), None);
        assert_eq!(step(None, 0, true), None);
        assert_eq!(step(None, 0, false), None);
    }

    #[test]
    fn moving_leaves_nothing_behind() {
        let mut navigation = Navigation::starting_at(Some("parent".into()));
        assert!(is_empty(&navigation));

        filled(&mut navigation);
        assert!(navigation.show(Page::History));
        assert!(is_empty(&navigation));

        filled(&mut navigation);
        assert!(navigation.go_to("parent/sub".into()));
        assert!(is_empty(&navigation));
        // Tab yang sama tetap terbuka di repo yang lain.
        assert_eq!(navigation.page(), Page::History);
        assert_eq!(navigation.repo(), Some(&"parent/sub".into()));
    }

    #[test]
    fn staying_keeps_what_is_shown() {
        let mut navigation = Navigation::starting_at(Some("parent".into()));
        filled(&mut navigation);
        assert!(!navigation.go_to("parent".into()));
        assert!(!navigation.show(Page::Changes));
        assert!(!is_empty(&navigation));
        assert!(!navigation.close_last() && !navigation.close_commit());
    }
}
