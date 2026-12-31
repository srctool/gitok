//! Halaman Projects: workspace, favorit, dan proyek yang terakhir dibuka.
//!
//! Tampil selama belum ada proyek yang terbuka, dan bisa dibuka dari sidebar.
//! Daftarnya disimpan oleh [`crate::projects`].

use crate::i18n::controls;
use crate::i18n::repositories as labels;
use crate::i18n::review as review_text;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window,
    assets::IconName,
    component::{ActiveTheme as _, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
};

use super::{
    Gitok, navigation::step, notice::Notice, page::heading, repositories::short_path, setup::Mode,
};
use crate::{
    components::{
        self, ListPlace, blank, button, counted_group, hint, icon_button, open_row, primary_button,
        row_facts, row_hint, row_icon, row_name,
    },
    platform::shortcuts,
    projects::{Entry, Projects, SavedWorkspace},
    theme,
};

pub(super) struct Chooser {
    pub(super) projects: Projects,
    /// Dibuka dari sidebar, di atas proyek yang sedang terbuka.
    pub(super) is_open: bool,
    /// Yang foldernya tidak ditemukan saat terakhir dicari.
    pub(super) missing: HashSet<PathBuf>,
    /// Repo terakhir yang dilihat di tiap proyek selama jendela ini terbuka.
    pub(super) selections: HashMap<PathBuf, PathBuf>,
    search: Task<()>,
    place: ListPlace,
}

/// Baris di daftarnya.
enum Row {
    Group(&'static str, usize),
    Project(Entry),
    Workspace(SavedWorkspace),
}

impl Chooser {
    pub(super) fn new(projects: Projects) -> Self {
        Self {
            projects,
            is_open: false,
            missing: HashSet::new(),
            selections: HashMap::new(),
            search: Task::ready(()),
            place: ListPlace::default(),
        }
    }

    fn rows(&self) -> Vec<Row> {
        let all = self.projects.all().iter().cloned();
        let (favorites, recent) = all.partition::<Vec<_>, _>(|entry| entry.is_favorite);
        let groups = [
            (review_text::FAVORITES, favorites),
            (review_text::RECENT, recent),
        ];
        let groups = groups.into_iter().filter(|(_, all)| !all.is_empty());
        let workspaces = self.projects.workspaces();
        let mut rows = Vec::new();
        if !workspaces.is_empty() {
            rows.push(Row::Group(review_text::WORKSPACES, workspaces.len()));
            rows.extend(workspaces.iter().cloned().map(Row::Workspace));
        }
        rows.extend(groups.flat_map(|(title, all)| {
            let group = Row::Group(title, all.len());
            [group].into_iter().chain(all.into_iter().map(Row::Project))
        }));
        rows
    }
}

impl Gitok {
    pub(super) fn open_chooser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_settings(cx);
        self.clear_news();
        self.chooser.is_open = true;
        self.chooser.projects.refresh_workspaces();
        self.look_for_projects(cx);
        // Supaya tombol panah langsung berpindah di daftarnya.
        let rows = self.chooser.rows();
        let current = rows.iter().position(|row| match row {
            Row::Project(entry) => {
                self.project.saved.is_none() && self.active_root() == Some(&entry.path)
            }
            Row::Workspace(saved) => self.project.saved.as_ref() == Some(saved),
            Row::Group(..) => false,
        });
        if let Some(ix) = current {
            self.chooser.place.go_to(ix, window, cx);
        }
        cx.notify();
    }

    pub(super) fn shows_chooser(&self) -> bool {
        self.chooser.is_open || self.project.workspace().is_none()
    }

    /// `false` bila memang tidak terbuka.
    pub(super) fn close_chooser(&mut self, cx: &mut Context<Self>) -> bool {
        let was_open = std::mem::take(&mut self.chooser.is_open);
        if was_open {
            self.clear_news();
            cx.notify();
        }
        was_open
    }

    /// Cari tahu folder mana yang sudah tidak ada. Di latar belakang, karena
    /// folder jaringan bisa lama menjawab.
    pub(super) fn look_for_projects(&mut self, cx: &mut Context<Self>) {
        let all = self.chooser.projects.all().iter();
        let all = all.map(|entry| entry.path.clone()).collect::<Vec<_>>();
        let search = cx.background_spawn(async move {
            let all = all.into_iter();
            all.filter(|path| !path.is_dir()).collect::<HashSet<_>>()
        });
        self.chooser.search = cx.spawn(async move |this, cx| {
            let missing = search.await;
            let _ = this.update(cx, |this, cx| {
                if this.chooser.missing != missing {
                    this.chooser.missing = missing;
                    cx.notify();
                }
            });
        });
    }

    /// Buka proyek yang dipilih dari daftar.
    pub(super) fn choose_project(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_open_now(&path) {
            self.clear_repo_filters(window, cx);
            self.focus_project(&path, window, cx);
        } else {
            self.open_folders(vec![path], window, cx);
        }
    }

    pub(super) fn is_open_now(&self, path: &Path) -> bool {
        self.project.saved.is_none() && self.project.roots.iter().any(|root| root == path)
    }

    pub(super) fn set_favorite(&mut self, path: &Path, is_favorite: bool, cx: &mut Context<Self>) {
        let saved = self.chooser.projects.set_favorite(path, is_favorite);
        self.notice = saved.err().map(Notice::from);
        cx.notify();
    }

    pub(super) fn forget_project(&mut self, path: &Path, cx: &mut Context<Self>) {
        let saved = self.chooser.projects.forget(path);
        self.notice = saved.err().map(Notice::from);
        cx.notify();
    }

    /// Pindahkan fokus ke proyek di bawah atau di atas yang terfokus.
    pub(super) fn step_project(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.chooser.rows();
        let rows = rows.iter().enumerate().filter_map(|(ix, row)| match row {
            Row::Project(entry) => (!self.chooser.missing.contains(&entry.path)).then_some(ix),
            Row::Workspace(_) => Some(ix),
            Row::Group(..) => None,
        });
        let rows = rows.collect::<Vec<_>>();
        let place = &self.chooser.place;
        let focused = place.rows.focused(window);
        let current = rows.iter().position(|ix| focused == Some(*ix));
        if let Some(next) = step(current, rows.len(), forward) {
            place.go_to(rows[next], window, cx);
        }
    }

    pub(super) fn render_chooser(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.chooser.rows();
        let title = if rows.is_empty() {
            review_text::OPEN_A_PROJECT
        } else {
            crate::i18n::navigation::PROJECTS
        };
        let open = primary_button("open", crate::i18n::navigation::OPEN_FOLDER, true, cx)
            .on_click(cx.listener(|this, _, window, cx| this.choose_folder(None, window, cx)));
        let actions = h_flex()
            .flex_wrap()
            .gap_2()
            .child(open)
            .child(
                button("compare-files", controls::COMPARE_FILES, true, cx).on_click(cx.listener(
                    |app, _, window, cx| {
                        app.compare_files(window, cx);
                    },
                )),
            )
            .child(
                button("sessions", controls::SESSIONS, true, cx).on_click(cx.listener(
                    |app, _, w, cx| {
                        app.sessions(w, cx);
                    },
                )),
            )
            .children([Mode::Clone, Mode::Init].map(|mode| {
                button(mode.label(), mode.label(), true, cx).on_click(
                    cx.listener(move |this, _, window, cx| this.open_setup(mode, window, cx)),
                )
            }))
            .child(
                button("new-workspace", controls::NEW_WORKSPACE, true, cx).on_click(
                    cx.listener(|this, _, window, cx| this.edit_workspace(None, window, cx)),
                ),
            );
        let close = self.chooser.is_open.then(|| {
            hint(
                button("close-projects", crate::i18n::preferences::CLOSE, true, cx),
                shortcuts::with_key(
                    crate::i18n::preferences::BACK_TO_THE_REPOSITORY,
                    &shortcuts::Back,
                    cx,
                ),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_chooser(cx);
            }))
        });
        let page = v_flex().size_full().min_w_0();
        if rows.is_empty() {
            return page
                .child(heading(title).child(div().flex_1()).children(close))
                .children(self.render_closing(cx))
                .children(self.render_notices(cx))
                .child(
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .items_center()
                        .child(blank(controls::OPEN_REPOSITORY_HELP, cx))
                        .child(actions),
                )
                .into_any_element();
        }
        let heading = heading(title).child(div().flex_1()).children(close);
        let active = self.project.saved.clone();
        let current = self.project.roots.clone();
        let missing = self.chooser.missing.clone();
        let place = self.chooser.place.clone();
        let owner = cx.entity().downgrade();
        let count = rows.len();
        let list =
            components::list(
                "projects",
                count,
                &place.clone().scroll,
                move |ix, cx| match &rows[ix] {
                    Row::Group(title, count) => {
                        counted_group(title, *count, None, cx).into_any_element()
                    }
                    Row::Workspace(saved) => workspace_row(
                        ix,
                        saved,
                        active.as_ref() == Some(saved),
                        &place,
                        &owner,
                        cx,
                    ),
                    Row::Project(entry) if missing.contains(&entry.path) => {
                        missing_row(ix, entry, &owner, cx)
                    }
                    Row::Project(entry) => {
                        let is_current = current.contains(&entry.path);
                        project_row(ix, entry, is_current, &place, &owner, cx)
                    }
                },
            );
        page.child(heading)
            .child(div().px_6().pb_2().child(actions))
            .children(self.render_closing(cx))
            .children(self.render_notices(cx))
            .child(div().flex_1().min_h_0().child(list))
            .into_any_element()
    }
}

/// Nama folder proyeknya.
pub(super) fn project_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn workspace_row(
    ix: usize,
    saved: &SavedWorkspace,
    is_current: bool,
    place: &ListPlace,
    owner: &WeakEntity<Gitok>,
    cx: &App,
) -> AnyElement {
    let (editor, original) = (owner.clone(), saved.clone());
    let (opener, selected) = (owner.clone(), saved.clone());
    let mut facts = super::workspaces::repository_count(saved.roots.len());
    if is_current {
        facts = labels::current(&facts);
    }
    let (icon, color) = if is_current {
        (IconName::Check, cx.theme().info)
    } else {
        (IconName::FolderGit2, cx.theme().muted_foreground)
    };
    let paths = saved
        .roots
        .iter()
        .map(|path| short_path(path))
        .collect::<Vec<_>>()
        .join("\n");
    open_row(
        ix,
        is_current,
        labels::open_workspace(&saved.name, &facts),
        cx,
    )
    .track_focus(&place.rows.of(ix, cx))
    .child(row_hint(paths))
    .child(row_icon(icon, color))
    .child(row_name(saved.name.clone()))
    .child(row_facts(facts, cx))
    .child(
        button("edit-workspace", controls::EDIT_MENU, true, cx).on_click(move |_, window, cx| {
            cx.stop_propagation();
            let _ = editor.update(cx, |this, cx| {
                this.edit_workspace(Some(original.clone()), window, cx)
            });
        }),
    )
    .on_click(move |_, window, cx| {
        let _ = opener.update(cx, |this, cx| {
            this.choose_workspace(selected.clone(), window, cx)
        });
    })
    .into_any_element()
}

fn project_row(
    ix: usize,
    entry: &Entry,
    is_current: bool,
    place: &ListPlace,
    owner: &WeakEntity<Gitok>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let name = project_name(&entry.path);
    let (icon, color) = match is_current {
        true => (IconName::Check, theme.info),
        false => (IconName::Folder, theme.muted_foreground),
    };
    let mut facts = entry.path.parent().map(short_path).unwrap_or_default();
    if is_current {
        facts = labels::current(&facts);
    }
    let (chosen, path) = (owner.clone(), entry.path.clone());
    open_row(ix, false, labels::open_repository(&name, &facts), cx)
        .track_focus(&place.rows.of(ix, cx))
        .child(row_hint(entry.path.display().to_string()))
        .child(row_icon(icon, color))
        .child(row_name(name))
        .child(row_facts(facts, cx))
        // Yang sedang terbuka akan langsung tercatat lagi.
        .when(!is_current, |this| {
            this.child(forget_button(&entry.path, owner, cx))
        })
        .child(favorite_button(entry, owner, cx))
        .on_click(move |_, window, cx| {
            let _ = chosen.update(cx, |this, cx| {
                this.choose_project(path.clone(), window, cx);
            });
        })
        .into_any_element()
}

/// Foldernya tidak ada. Tetap di daftar, karena bisa saja disk-nya hanya belum
/// tersambung.
fn missing_row(ix: usize, entry: &Entry, owner: &WeakEntity<Gitok>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let facts = entry.path.parent().map(short_path).unwrap_or_default();
    let (locator, path) = (owner.clone(), entry.path.clone());
    components::row(ix, cx)
        .child(row_hint(entry.path.display().to_string()))
        .child(row_icon(IconName::TriangleAlert, theme.warning))
        .child(row_name(project_name(&entry.path)).text_color(theme.muted_foreground))
        .child(row_facts(facts, cx))
        .child(
            div()
                .flex_none()
                .text_size(theme::SMALL)
                .text_color(theme.warning)
                .child(crate::i18n::workspace::FOLDER_NOT_FOUND),
        )
        .child(
            hint(
                button("locate", controls::LOCATE, true, cx),
                review_text::LOCATE_PROJECT,
            )
            .on_click(move |_, window, cx| {
                let _ = locator.update(cx, |this, cx| {
                    this.choose_folder(Some(path.clone()), window, cx);
                });
            }),
        )
        .child(forget_button(&entry.path, owner, cx))
        .child(favorite_button(entry, owner, cx))
        .into_any_element()
}

fn favorite_button(entry: &Entry, owner: &WeakEntity<Gitok>, cx: &App) -> impl IntoElement {
    let is_favorite = entry.is_favorite;
    let label = match is_favorite {
        true => review_text::REMOVE_FROM_FAVORITES,
        false => review_text::ADD_TO_FAVORITES,
    };
    let (owner, path) = (owner.clone(), entry.path.clone());
    let color = cx.theme().warning;
    icon_button(label, IconName::Star, label, cx)
        .when(is_favorite, |this| this.text_color(color))
        .on_click(move |_, _, cx| {
            // Barisnya sendiri juga bisa ditekan.
            cx.stop_propagation();
            let _ = owner.update(cx, |this, cx| this.set_favorite(&path, !is_favorite, cx));
        })
}

fn forget_button(path: &Path, owner: &WeakEntity<Gitok>, cx: &App) -> impl IntoElement {
    const LABEL: &str = review_text::REMOVE_PROJECT_HINT;
    let (owner, path) = (owner.clone(), path.to_owned());
    icon_button("forget", IconName::X, LABEL, cx).on_click(move |_, _, cx| {
        cx.stop_propagation();
        let _ = owner.update(cx, |this, cx| this.forget_project(&path, cx));
    })
}
