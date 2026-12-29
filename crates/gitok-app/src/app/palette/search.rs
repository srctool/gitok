//! Pencarian hanya membaca repo yang dipilih saat palet dibuka.

use std::{collections::HashSet, path::PathBuf, time::Duration};

use gitok_core::{Area, RepoStatus};
use gpui_kit::{
    AppContext as _, Context, Focusable as _, Window, component::command::CommandState,
};

use super::{Choice, Entry, Gitok, Mode, Palette};
use crate::{
    app::{diff::Source, navigation::Page},
    platform::programs,
};

/// Yang ditampilkan sekaligus. Pencarian selalu mencakup seluruh repo.
pub(super) const LIMIT: usize = 60;

pub(super) struct File {
    path: PathBuf,
    key: String,
    area: Option<Area>,
}

impl File {
    fn new(path: PathBuf, area: Option<Area>) -> Self {
        let key = path.to_string_lossy().to_lowercase();
        Self { path, key, area }
    }
}

fn changes(status: &RepoStatus) -> Vec<File> {
    let areas = [Area::Conflicts, Area::Staged, Area::Unstaged];
    areas
        .into_iter()
        .flat_map(|area| {
            status
                .changes(area)
                .iter()
                .map(move |change| File::new(change.path.clone(), Some(area)))
        })
        .collect()
}

impl Palette {
    pub(super) fn start_search(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.repo.clone() else {
            return;
        };
        self.mode = mode;
        self.state = cx.new(|cx| CommandState::new(window, cx));
        window.focus(&self.state.focus_handle(cx), cx);
        if matches!(mode, Mode::Files | Mode::FileHistory) {
            let history = mode == Mode::FileHistory;
            let anchor = self.anchor.clone();
            // Tampilkan kedua versi file yang baru di-stage sebagian, juga
            // file terhapus yang sudah tidak ada di index.
            if !history {
                self.files = self
                    .owner
                    .read_with(cx, |app, _| {
                        app.selected_repo()
                            .and_then(|repo| repo.status())
                            .map(changes)
                            .unwrap_or_default()
                    })
                    .unwrap_or_default();
            }
            let changed: HashSet<_> = self.files.iter().map(|file| file.path.clone()).collect();
            let reading = cx.background_spawn(async move {
                let paths = if history {
                    gitok_core::committed_files(&repo, anchor.as_deref().unwrap_or_default())?
                } else {
                    gitok_core::files(&repo)?
                };
                Ok::<_, gitok_core::GitError>(
                    paths
                        .into_iter()
                        .filter(|path| !changed.contains(path))
                        .map(|path| File::new(path, None))
                        .collect::<Vec<_>>(),
                )
            });
            self.loading = Some(cx.spawn(async move |this, cx| {
                let result = reading.await;
                let _ = this.update(cx, |palette, cx| {
                    palette.loading = None;
                    match result {
                        Ok(files) => palette.files.extend(files),
                        Err(error) => palette.problem = Some(error.to_string()),
                    }
                    cx.notify();
                });
            }));
        } else {
            self.find_commits(String::new(), cx);
        }
        cx.notify();
    }

    pub(super) fn matching_files(&self, query: &str) -> Vec<Entry> {
        let query = query.trim().to_lowercase();
        self.files
            .iter()
            .filter(|file| file.key.contains(&query))
            .take(LIMIT + 1)
            .map(|file| {
                if self.mode == Mode::FileHistory {
                    return Entry::new(
                        file.path.display().to_string(),
                        Choice::HistoryFile(file.path.clone()),
                    )
                    .detail(crate::i18n::navigation::FILE_HISTORY);
                }
                let detail = match file.area {
                    Some(Area::Conflicts) => crate::i18n::review::CONFLICT,
                    Some(Area::Staged) => crate::i18n::navigation::STAGED,
                    Some(Area::Unstaged) => crate::i18n::navigation::CHANGES,
                    None => programs::SHOW_FILES,
                };
                Entry::new(
                    file.path.display().to_string(),
                    Choice::File(file.path.clone(), file.area),
                )
                .detail(detail)
            })
            .collect()
    }

    pub(super) fn find_commits(&mut self, query: String, cx: &mut Context<Self>) {
        let Some(repo) = self.repo.clone() else {
            return;
        };
        self.commits.clear();
        self.problem = None;
        // Mengganti task membuang hasil permintaan sebelumnya.
        self.loading = Some(cx.spawn(async move |this, cx| {
            if !query.is_empty() {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
            }
            let result = cx
                .background_spawn(async move { gitok_core::find_commits(&repo, &query, LIMIT + 1) })
                .await;
            let _ = this.update(cx, |palette, cx| {
                palette.loading = None;
                match result {
                    Ok(commits) => palette.commits = commits,
                    Err(error) => palette.problem = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
    }
}

impl Gitok {
    pub(super) fn show_found_file(
        &mut self,
        path: PathBuf,
        area: Option<Area>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.selected_repo() else {
            return;
        };
        let Some(area) = area else {
            cx.reveal_path(&repo.path.join(path));
            return;
        };
        let Some(status) = repo.status() else { return };
        let Some(change) = status
            .changes(area)
            .iter()
            .find(|change| change.path == path)
        else {
            self.notice = Some(
                crate::i18n::operations::SEARCH_FILE_CHANGED
                    .to_owned()
                    .into(),
            );
            cx.notify();
            return;
        };
        if change.is_submodule && self.project.contains(&repo.path.join(&path)) {
            self.select(repo.path.join(path), window, cx);
            return;
        }
        let change = change.clone();
        self.show_page(Page::Changes, cx);
        self.open_file(Source::Area(area), change, cx);
        if let Some(rows) = self.shown_rows()
            && let Some(ix) = rows
                .iter()
                .position(|row| row.key() == (area, Some(path.as_path())))
        {
            self.navigation.tab().changes_place.go_to(ix, window, cx);
        }
    }
}
