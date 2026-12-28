//! Yang sedang dilihat pengguna: repo, tab, dan yang dibuka di dalamnya.
//!
//! Setiap pembacaan disimpan bersama tempat hasilnya ditampilkan. Berpindah
//! repo atau tab membuang keduanya sekaligus, dan GPUI tidak melanjutkan task
//! yang sudah dibuang. Karena itu hasil yang terlambat tidak pernah muncul di
//! repo atau tab yang lain.

mod trail;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gitok_core::{Area, Change, GitError, Stash};
use gpui_kit::{Context, Task, Window, component::diff::DiffLinePosition};

use super::{
    Gitok,
    changes::Arrival,
    diff::{OpenedFile, Source},
    file_history::Timeline,
    history::OpenedCommit,
    listing::{LOG_STEP, Listing},
};
use crate::{components::ListPlace, motion::Since, settings::Panel};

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
    trail: trail::Trail,
    saved: HashMap<PathBuf, Layout>,
    pub(super) tabs: super::repo_tabs::RepoTabs,
    widths: Widths,
}

/// Hanya simpan posisi, bukan data Git, fokus atau task pembacaan.
struct Layout {
    page: Page,
    widths: Widths,
    top: usize,
    file: Option<(Area, PathBuf, Option<DiffLinePosition>)>,
    log_limit: usize,
    all_branches: bool,
    filter: Option<gitok_core::GraphFilter>,
    first_lane: usize,
}

#[derive(Default, Clone, Copy)]
struct Widths {
    sidebar: Option<f32>,
    files: Option<f32>,
}

impl Widths {
    fn get(&self, panel: Panel) -> Option<f32> {
        match panel {
            Panel::Sidebar => self.sidebar,
            Panel::Files => self.files,
        }
    }
}

/// Semua yang hanya berlaku untuk satu tab di satu repo.
pub(super) struct Tab {
    /// Isi tab selain Changes; `None` sampai selesai dibaca.
    pub(super) listing: Option<Result<Listing, GitError>>,
    /// Pembacaan `listing` yang sedang berjalan.
    reading: Task<()>,
    pub(super) pending: super::skeleton::Pending,
    /// Pencarian proyek dari worktree yang baru saja ditekan.
    opening: Task<()>,
    /// Jumlah commit yang dibaca di tab History.
    pub(super) log_limit: usize,
    pub(super) all_branches: bool,
    pub(super) filter: Option<gitok_core::GraphFilter>,
    pub(super) first_lane: usize,
    /// Commit atau stash yang sedang dibuka.
    pub(super) commit: Option<OpenedCommit>,
    pub(super) timeline: Option<Timeline>,
    /// File yang diff-nya sedang dibuka.
    pub(super) file: Option<OpenedFile>,
    restore: Option<(Area, PathBuf, Option<DiffLinePosition>)>,
    /// Yang sudah dipindahkan git, tetapi belum terbaca di tempat barunya.
    moved: Vec<(Area, PathBuf)>,
    pub(super) arrivals: Vec<Arrival>,
    pub(super) all_changes: Option<super::all_changes::Overview>,
    pub(super) changes_place: ListPlace,
    pub(super) listing_place: ListPlace,
    pub(super) commit_place: ListPlace,
}

impl Default for Tab {
    fn default() -> Self {
        Self {
            listing: None,
            reading: Task::ready(()),
            pending: Default::default(),
            opening: Task::ready(()),
            log_limit: LOG_STEP,
            all_branches: false,
            filter: None,
            first_lane: 0,
            commit: None,
            timeline: None,
            file: None,
            restore: None,
            moved: Vec::new(),
            arrivals: Vec::new(),
            all_changes: None,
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

    pub(super) fn width(&self, panel: Panel) -> Option<f32> {
        self.widths.get(panel)
    }

    pub(super) fn resized(&mut self, panel: Panel, width: f32) {
        let (min, max) = panel.limits();
        let width = Some(width.clamp(min, max));
        match panel {
            Panel::Sidebar => self.widths.sidebar = width,
            Panel::Files => self.widths.files = width,
        }
    }

    fn place(&self) -> &ListPlace {
        if self.page == Page::Changes {
            &self.tab.changes_place
        } else {
            &self.tab.listing_place
        }
    }

    /// Repo baru mengikuti tab aktif. Repo yang sudah dikunjungi punya
    /// posisi sendiri. Pembacaan sebelumnya selalu dibatalkan.
    pub(super) fn go_to(&mut self, repo: PathBuf) -> bool {
        self.go_to_at(repo, None)
    }

    fn go_to_at(&mut self, repo: PathBuf, line: Option<DiffLinePosition>) -> bool {
        if self.repo.as_ref() == Some(&repo) {
            return false;
        }
        self.remember_visit();
        if let Some(previous) = self.repo.take() {
            let file = self.tab.file.as_ref().and_then(|file| match file.source {
                Source::Area(area) => Some((area, file.change.path.clone(), line)),
                Source::Commit(_) | Source::Compare(_) => None,
            });
            self.saved.insert(
                previous,
                Layout {
                    page: self.page,
                    widths: self.widths,
                    top: self.place().top_row().unwrap_or_default(),
                    file,
                    log_limit: self.tab.log_limit,
                    all_branches: self.tab.all_branches,
                    filter: self.tab.filter.clone(),
                    first_lane: self.tab.first_lane,
                },
            );
        }
        self.reset();
        if let Some(layout) = self.saved.remove(&repo) {
            self.page = layout.page;
            self.widths = layout.widths;
            self.tab.log_limit = layout.log_limit;
            self.tab.all_branches = layout.all_branches;
            self.tab.filter = layout.filter;
            self.tab.first_lane = layout.first_lane;
            self.tab.restore = layout.file;
            self.place().make_room(layout.top as isize);
        }
        self.tabs.follow(&repo);
        self.repo = Some(repo);
        true
    }

    /// Pindah ke tab `page` di repo yang sama. `false` bila sudah di sana.
    fn show(&mut self, page: Page) -> bool {
        let moves = self.page != page;
        if moves {
            self.remember_visit();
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
    pub(super) fn read(&mut self, reading: Task<()>, cx: &mut Context<Gitok>) {
        if self.page != Page::Changes && self.tab.listing.is_none() {
            self.tab.pending = super::skeleton::Pending::start(cx);
        }
        self.tab.reading = reading;
    }

    pub(super) fn set_listing(&mut self, listing: Option<Result<Listing, GitError>>) {
        self.tab.pending.finish();
        self.tab.listing = listing;
    }

    pub(super) fn filter_graph(&mut self, filter: Option<gitok_core::GraphFilter>) {
        self.reset();
        self.tab.all_branches = true;
        self.tab.filter = filter;
    }

    pub(super) fn set_history_scope(&mut self, all: bool) -> bool {
        if self.page != Page::History || (self.tab.all_branches == all && self.tab.filter.is_none())
        {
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
        self.remember_visit();
        self.tab.file = None;
        self.tab.commit_place = ListPlace::default();
        self.tab.commit = Some(commit);
    }

    pub(super) fn commit_mut(&mut self) -> Option<&mut OpenedCommit> {
        self.tab.commit.as_mut()
    }

    pub(super) fn open_file(&mut self, file: OpenedFile) {
        self.remember_visit();
        self.tab.file = Some(file);
    }

    pub(super) fn overview(&mut self) -> &mut Option<super::all_changes::Overview> {
        &mut self.tab.all_changes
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
    pub(super) fn restore_layout(&mut self, cx: &mut Context<Self>) {
        for panel in [Panel::Sidebar, Panel::Files] {
            if self.navigation.width(panel).is_none() {
                self.navigation.resized(panel, self.settings.width(panel));
            }
        }
        self.panes.update(cx, |state, _| state.clear());
        self.file_panels.update(cx, |state, _| state.clear());
        if let Some((area, path, line)) = self.navigation.tab.restore.take()
            && let Some(change) = self
                .selected_repo()
                .and_then(|repo| repo.status())
                .and_then(|s| {
                    s.changes(area)
                        .iter()
                        .find(|change| change.path == path && !change.is_submodule)
                })
                .cloned()
        {
            self.navigation.trail.restoring = true;
            self.open_file(Source::Area(area), change, cx);
            if let (Some(line), Some(file)) = (line, &self.navigation.tab.file) {
                file.resume_at(line);
            }
            self.navigation.trail.restoring = false;
        }
    }

    pub(super) fn compare_child(
        &mut self,
        repo: PathBuf,
        pair: std::sync::Arc<gitok_core::Comparison>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.operations.is_closing()
            || self
                .project
                .workspace()
                .and_then(|w| w.find(&repo))
                .is_none()
        {
            return;
        }
        self.navigation.remember_visit();
        self.navigation.trail.restoring = true;
        self.select(repo, window, cx);
        self.show_page(Page::History, cx);
        self.open_comparison(
            super::compare::Range {
                pair,
                filter: Default::default(),
            },
            cx,
        );
        self.navigation.trail.restoring = false;
    }

    pub(super) fn select(&mut self, repo: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.close_settings(cx);
        self.close_chooser(cx);
        let line = self
            .navigation
            .tab
            .file
            .as_ref()
            .and_then(|file| file.reading_position(cx));
        if self.navigation.go_to_at(repo, line) {
            self.restore_layout(cx);
            self.clear_news();
            self.clear_names(window, cx);
            self.load_listing(cx);
            cx.notify();
        }
    }

    pub(super) fn show_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.navigation.overview().take().is_some() {
            cx.notify();
        }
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
        if self.full_screen() {
            self.toggle_full_screen(cx);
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
    fn returning_restores_positions_and_panel_preferences_without_old_results() {
        let mut nav = Navigation::starting_at(Some("root".into()));
        nav.show(Page::History);
        nav.resized(Panel::Sidebar, 230.);
        nav.resized(Panel::Files, 900.);
        filled(&mut nav);
        nav.place().make_room(13);
        nav.go_to("other".into());
        nav.show(Page::Branches);
        nav.resized(Panel::Sidebar, 180.);
        nav.go_to("root".into());
        assert_eq!(nav.page(), Page::History);
        assert_eq!(nav.width(Panel::Sidebar), Some(230.));
        assert_eq!(nav.width(Panel::Files), Some(Panel::Files.limits().1));
        assert_eq!(nav.tab.log_limit, LOG_STEP * 3);
        assert!(nav.tab.listing.is_none());
        assert_eq!(nav.place().top_row(), Some(13));
        nav.go_to("other".into());
        assert_eq!(nav.page(), Page::Branches);
        assert_eq!(nav.width(Panel::Sidebar), Some(180.));
        assert_eq!(nav.place().top_row(), None);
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
