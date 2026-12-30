//! Proyek yang sedang dibuka: folder pilihan pengguna dan isi terakhirnya.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use gitok_core::{RepoNode, Workspace};
use gpui_kit::{AppContext as _, Context, PathPromptOptions, ScrollStrategy, Task, Window};

use super::repositories::{RepoSummary, summarize};
use super::{
    Gitok, fetching::Fetching, navigation::Navigation, navigation::Page, operations::redraw_after,
    queue::QUIET, watching::Watching,
};
use crate::projects::SavedWorkspace;

#[derive(Default)]
pub(super) struct Project {
    /// Pembukaan ulang proyek di path sama tetap merupakan sesi baru.
    pub(super) session: Arc<()>,
    /// Bisa berupa subfolder dari repo.
    folder: Option<PathBuf>,
    pub(super) saved: Option<SavedWorkspace>,
    pub(super) resuming: Option<super::sessions::Pending>,
    workspace: Option<Workspace>,
    pub(super) summaries: Arc<[RepoSummary]>,
    reading: Option<Reading>,
    /// Saat pembacaan terakhir yang berhasil dimulai.
    read_at: Option<Instant>,
    /// Sudah dicatat di daftar proyek.
    is_remembered: bool,
    /// Letak lamanya, bila dibuka sebagai pengganti proyek yang tidak ditemukan.
    replaces: Option<PathBuf>,
    /// Pembacaan otomatis yang terakhir gagal, dan belum diterangkan.
    has_failed_quietly: bool,
    pub(super) discovery: Option<super::discovery::Discovery>,
    pub(super) watching: Option<Watching>,
    pub(super) fetching: Fetching,
    pub(super) problems: super::notice_problems::Problems,
    pub(super) problem_trigger: Option<gpui_kit::FocusHandle>,
}

/// Pembacaan yang sedang berjalan. Menggantinya membatalkan yang lama, jadi
/// hasil yang sudah usang tidak pernah menimpa yang lebih baru.
struct Reading {
    /// Sejak kapan, termasuk pembacaan sebelumnya yang dibatalkan.
    since: Instant,
    /// Tidak diminta pengguna, jadi tidak perlu diterangkan.
    is_quiet: bool,
    _task: Task<()>,
    _redraw: Task<()>,
}

impl Project {
    /// Keadaan stabil untuk gambar referensi tanpa bergantung pada waktu respons Git.
    #[cfg(all(feature = "visual-tests", not(feature = "production")))]
    pub(super) fn visual_loading() -> Self {
        Self {
            folder: Some("project".into()),
            reading: Some(Reading {
                since: Instant::now() - QUIET,
                is_quiet: false,
                _task: Task::ready(()),
                _redraw: Task::ready(()),
            }),
            ..Self::default()
        }
    }

    pub(super) fn folder(&self) -> Option<&PathBuf> {
        self.folder.as_ref()
    }

    /// `None` sampai selesai dibaca, atau bila tidak bisa dibaca.
    pub(super) fn workspace(&self) -> Option<&Workspace> {
        self.workspace.as_ref()
    }

    pub(super) fn root(&self) -> Option<&Path> {
        Some(&self.workspace()?.root().path)
    }

    pub(super) fn contains(&self, repo: &Path) -> bool {
        self.workspace().is_some_and(|all| all.find(repo).is_some())
    }

    pub(super) fn is_reading(&self) -> bool {
        self.reading.is_some()
    }

    /// Sudah cukup lama untuk diterangkan.
    pub(super) fn is_slow(&self) -> bool {
        let reading = self.reading.as_ref().filter(|reading| !reading.is_quiet);
        reading.is_some_and(|reading| reading.since.elapsed() >= QUIET)
    }

    /// Yang tampil sudah memuat semua yang berubah sampai `moment`.
    pub(super) fn has_read_since(&self, moment: Instant) -> bool {
        self.read_at.is_some_and(|read_at| read_at > moment)
    }

    pub(super) fn take_quiet_failure(&mut self) -> bool {
        std::mem::take(&mut self.has_failed_quietly)
    }
}

impl Gitok {
    /// Buka proyek di `folder`, dengan `repo` sebagai yang ditampilkan bila ada
    /// di dalamnya.
    pub(super) fn open(
        &mut self,
        folder: PathBuf,
        repo: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_target(folder, None, repo, window, cx);
    }

    pub(super) fn open_workspace(
        &mut self,
        saved: SavedWorkspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(first) = saved.roots.first().cloned() else {
            self.notice = Some(
                crate::i18n::operations::ADD_REPOSITORY_HINT
                    .to_owned()
                    .into(),
            );
            cx.notify();
            return;
        };
        let repo = self.navigation.repo().cloned();
        self.open_target(first, Some(saved), repo, window, cx);
    }

    pub(super) fn open_target(
        &mut self,
        folder: PathBuf,
        saved: Option<SavedWorkspace>,
        repo: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project.saved.is_none()
            && let (Some(root), Some(repo)) = (self.project.root(), self.navigation.repo())
        {
            self.chooser
                .selections
                .insert(root.to_owned(), repo.clone());
        }
        self.clear_repo_filters(window, cx);
        self.project = Project {
            folder: Some(folder),
            saved,
            ..Project::default()
        };
        self.navigation = Navigation::starting_at(repo);
        self.preferences = None;
        self.chooser.is_open = false;
        self.clear_names(window, cx);
        self.reload(window, cx);
    }

    pub(super) fn settings_scope(&self) -> Option<String> {
        if let Some(saved) = &self.project.saved {
            return Some(format!("workspace:{}", saved.name));
        }
        Some(format!("project:{}", self.project.root()?.to_str()?))
    }

    /// Muat ulang atas permintaan pengguna; pesan galat lama ikut dibersihkan.
    /// [`Self::refresh`] otomatis membiarkannya supaya sempat dibaca.
    pub(super) fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_news();
        self.refresh(window, cx);
    }

    /// Baca ulang semua repo di latar belakang. Data lama tetap tampil sampai
    /// hasil baru siap, supaya daftar tidak berkedip.
    pub(super) fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read(false, window, cx);
        cx.notify();
    }

    /// Seperti [`Self::refresh`], tanpa diterangkan, dan tanpa menggambar ulang
    /// bila tidak ada yang berubah.
    pub(super) fn refresh_quietly(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read(true, window, cx);
    }

    fn read(&mut self, is_quiet: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.git_ready() {
            return;
        }
        let Some(folder) = self.project.folder.clone() else {
            return;
        };
        let roots = self.project.saved.as_ref().map(|saved| saved.roots.clone());
        let started = Instant::now();
        #[cfg(not(feature = "production"))]
        super::flows::READ_STARTED.get_or_init(|| started);
        let asked = self.project.reading.as_ref();
        let asked = asked.filter(|reading| !reading.is_quiet && !is_quiet);
        let locks = self.project.problems.locks();
        let since = asked.map_or(started, |reading| reading.since);
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let result = match roots {
                        Some(roots) => Workspace::open_many(&roots),
                        None => Workspace::open(&folder),
                    };
                    result.map(|workspace| {
                        let summaries = summarize(&workspace);
                        let unlocked = locks
                            .into_iter()
                            .filter(|path| {
                                workspace
                                    .find(path)
                                    .and_then(|node| node.status())
                                    .is_some()
                                    && gitok_core::index_is_unlocked(path)
                            })
                            .collect::<Vec<_>>();
                        (workspace, summaries, unlocked)
                    })
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.project.reading = None;
                if !this.git_ready() {
                    return;
                }
                let lost = match &result {
                    Err(error) => Some(error),
                    Ok((ws, _, _)) => ws.repos.iter().find_map(|r| match &r.state {
                        gitok_core::RepoState::Failed(
                            e @ (gitok_core::GitError::Unavailable(_)
                            | gitok_core::GitError::NotInstalled),
                        ) => Some(e),
                        _ => None,
                    }),
                };
                if let Some(error) = lost {
                    this.git_lost(error, window, cx);
                    if !this.git_ready() {
                        return;
                    }
                }
                // Terbaca di tengah perubahan. Yang mengubahnya akan membaca
                // ulang setelah selesai.
                if is_quiet && this.changing_files_here() {
                    return;
                }
                match result {
                    Ok((workspace, summaries, unlocked)) => {
                        if this.project.problems.confirm_unlocked(started, &unlocked) {
                            if this.notice.as_ref().is_some_and(|notice| {
                                super::notice_problems::unlocked(notice, &unlocked)
                            }) {
                                this.notice = None;
                            }
                            cx.notify();
                        }
                        this.project.read_at = Some(started);
                        if this.project.saved.is_none() {
                            this.remember(&workspace);
                        }
                        let was_outdated = this
                            .operations
                            .has_been_read(started, |repo| workspace.find(repo).is_some());
                        let is_same = this.project.workspace() == Some(&workspace);
                        if is_quiet && is_same && !was_outdated {
                            // Branch atau stash bisa berubah tanpa terlihat di
                            // status.
                            if this.navigation.page() != Page::Changes {
                                this.load_listing(cx);
                            }
                            return;
                        }
                        this.project.summaries = summaries;
                        this.install(workspace, window, cx);
                        #[cfg(not(feature = "production"))]
                        super::flows::INSTALLED.get_or_init(Instant::now);
                    }
                    Err(_) if is_quiet => {
                        this.project.has_failed_quietly = true;
                        return;
                    }
                    Err(error) => {
                        this.project.workspace = None;
                        this.project.summaries = Arc::default();
                        this.project.watching = None;
                        this.project.fetching = Fetching::default();
                        this.navigation.reset();
                        this.notice = Some(error.to_string().into());
                        this.look_for_projects(cx);
                    }
                }
                cx.notify();
            });
        });
        self.project.reading = Some(Reading {
            since,
            is_quiet,
            _task: task,
            _redraw: match is_quiet {
                true => Task::ready(()),
                false => redraw_after(QUIET.saturating_sub(since.elapsed()), cx),
            },
        });
    }

    pub(super) fn changing_files_here(&self) -> bool {
        self.operations
            .is_changing_files(|repo| self.project.contains(repo))
    }

    /// Catat proyek yang baru dibuka, sekali saja.
    fn remember(&mut self, workspace: &Workspace) {
        if !std::mem::replace(&mut self.project.is_remembered, true) {
            let replaces = self.project.replaces.take();
            let root = &workspace.root().path;
            self.chooser.projects.opened(root, replaces.as_deref());
            // Tunggu sampai git menyebut akar yang sebenarnya. Folder yang
            // dipilih bisa berupa subfolder atau symlink. Worktree yang
            // diminta secara khusus mendahului pilihan yang diingat.
            if self.navigation.repo().is_none()
                && let Some(repo) = self.chooser.selections.get(root)
            {
                self.navigation.go_to(repo.clone());
            }
        }
    }

    fn install(&mut self, workspace: Workspace, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pending) = self.project.resuming.take() {
            self.resume_session(pending, &workspace, window, cx);
        } else if self.project.workspace().is_none() {
            self.recover_interrupted(&workspace, window, cx);
        }
        let before = self.shown_rows();
        let previous = self.navigation.repo().cloned();
        // Repo yang dipilih bisa hilang, misalnya submodule-nya dihapus.
        let selected = self.navigation.repo();
        if selected.is_none_or(|repo| workspace.find(repo).is_none()) {
            let first = workspace
                .repos
                .iter()
                .find(|repo| repo.status().is_some())
                .unwrap_or_else(|| workspace.root());
            self.navigation.go_to(first.path.clone());
            self.clear_names(window, cx);
        }
        if self.project.workspace().is_none()
            && let Some(ix) = self
                .navigation
                .repo()
                .and_then(|path| self.sidebar_index(path, cx))
        {
            self.repositories_place
                .scroll
                .scroll_to_item(ix, ScrollStrategy::Nearest);
        }
        let changed =
            previous.as_ref() != self.navigation.repo() || self.project.workspace().is_none();
        self.navigation.tabs.retain(&workspace);
        self.project.workspace = Some(workspace);
        if let Some(view) = self.navigation.overview() {
            view.invalidate();
        }
        if changed {
            self.restore_layout(cx);
        } else if let Some(before) = before {
            self.keep_rows_in_place(&before, window, cx);
        }
        self.show_arrivals(cx);
        self.follow_file(cx);
        self.load_listing(cx);
        self.watch(window, cx);
        if !self.project.fetching.is_on() {
            self.follow_auto_fetch(window, cx);
        }
    }

    /// Buka `folder`. Bila berhasil, ia menggantikan `replaces` di daftar proyek.
    pub(super) fn open_instead_of(
        &mut self,
        replaces: Option<PathBuf>,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open(folder, None, window, cx);
        self.project.replaces = replaces;
    }

    pub(super) fn selected_repo(&self) -> Option<&RepoNode> {
        self.project.workspace()?.find(self.navigation.repo()?)
    }

    /// Buka folder pilihan pengguna, mungkin sebagai letak baru proyek yang
    /// dulu ada di `replaces`.
    pub(super) fn choose_folder(
        &mut self,
        replaces: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(crate::i18n::controls::OPEN.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            // Galat di lapisan luar berarti dialognya ditutup oleh sistem.
            let Ok(result) = paths.await else { return };
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(Some(mut paths)) => {
                    if let Some(folder) = paths.pop() {
                        this.open_instead_of(replaces, folder, window, cx);
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    this.notice = Some(error.to_string().into());
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
