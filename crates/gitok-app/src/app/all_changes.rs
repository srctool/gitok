//! Daftar lintas proyek. Setiap tindakan tetap milik satu repo dan satu sisi diff.
use super::{Gitok, changes, diff::Source, navigation::Page, repositories::short_path};
use crate::i18n::controls;
use crate::i18n::repositories as labels;
use crate::i18n::review as review_text;
use crate::{
    components::{self, ListPlace, button, choice},
    theme,
};
use gitok_core::{Area, Change, RepoKind};
use gpui_kit::{
    AnyElement, App, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{ActiveTheme as _, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};
use std::{
    cell::OnceCell,
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    rc::Rc,
};

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum GroupBy {
    #[default]
    Project,
    Repository,
    Kind,
}

#[derive(Default)]
pub(super) struct Overview {
    by: GroupBy,
    group: Option<String>,
    place: ListPlace,
    // Berbagi satu daftar antarframe sampai workspace, grup atau urutannya berubah.
    listing: OnceCell<Rc<Listing>>,
}

struct Listing {
    rows: Vec<Row>,
    groups: BTreeSet<String>,
    unavailable: usize,
}

impl Overview {
    pub(super) fn invalidate(&mut self) {
        self.listing.take();
    }
}

struct Origin {
    repo: PathBuf,
    name: String,
    branch: String,
}

#[derive(Clone)]
struct Entry {
    origin: Rc<Origin>,
    area: Area,
    change: Change,
}

enum Row {
    Heading(String),
    File(Entry),
}

impl Gitok {
    pub(super) fn open_all_changes(&mut self, cx: &mut Context<Self>) {
        if self
            .selected_repo()
            .and_then(|repo| repo.status())
            .is_none()
        {
            return;
        }
        self.close_settings(cx);
        self.close_chooser(cx);
        self.show_page(Page::Changes, cx);
        self.close_file(cx);
        *self.navigation.overview() = Some(Overview::default());
        cx.notify();
    }

    // Pindah juga mengganti draft, footer commit, dan hasil operasi yang terlihat.
    fn focus_change_repo(&mut self, repo: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.navigation.repo() == Some(&repo) {
            return;
        }
        let overview = self.navigation.overview().take();
        self.select(repo, window, cx);
        self.show_page(Page::Changes, cx);
        self.close_file(cx);
        *self.navigation.overview() = overview;
    }

    pub(super) fn filter_changes(
        &mut self,
        group: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(name) = &group {
            let Some(all) = self.project.workspace() else {
                return;
            };
            let matches =
                |root: &std::path::Path| self.sidebar.group_for(root).as_ref() == Some(name);
            let current = self.navigation.repo().and_then(|p| all.root_for(p));
            if !current.is_some_and(matches) {
                let Some(first) = all
                    .repos
                    .iter()
                    .find(|r| r.kind == RepoKind::Root && matches(&r.path) && r.status().is_some())
                else {
                    return;
                };
                self.focus_change_repo(first.path.clone(), window, cx);
            }
        }
        if let Some(view) = self.navigation.overview() {
            view.group = group;
            view.place = ListPlace::default();
            view.invalidate();
            cx.notify();
        }
    }

    pub(super) fn change_target(&self, cx: &App) -> Div {
        let mut target = h_flex()
            .flex_none()
            .gap_2()
            .px_3()
            .py_1()
            .text_size(theme::SMALL);
        if let Some(repo) = self.selected_repo()
            && let Some(status) = repo.status()
        {
            target = target
                .child(
                    div()
                        .flex_none()
                        .text_color(cx.theme().info)
                        .child(labels::target(&repo.name(), &status.branch.label())),
                )
                .child(
                    div()
                        .truncate()
                        .text_color(cx.theme().muted_foreground)
                        .child(short_path(&repo.path)),
                );
        }
        target
    }

    fn overview_rows(&self, view: &Overview) -> Rc<Listing> {
        view.listing
            .get_or_init(|| Rc::new(self.collect_changes(view)))
            .clone()
    }

    fn collect_changes(&self, view: &Overview) -> Listing {
        let mut unavailable = 0;
        let mut groups = BTreeSet::new();
        let mut sections = BTreeMap::<String, Vec<Entry>>::new();
        let mut project = String::new();
        let mut included = false;
        for repo in self.project.workspace().into_iter().flat_map(|w| &w.repos) {
            if repo.kind == RepoKind::Root {
                project = labels::with_path(&repo.name(), short_path(&repo.path));
                let group = self.sidebar.group_for(&repo.path);
                included = view.group.is_none() || group == view.group;
                groups.extend(group);
            }
            if !included {
                continue;
            }
            let Some(status) = repo.status() else {
                unavailable += 1;
                continue;
            };
            let origin = Rc::new(Origin {
                repo: repo.path.clone(),
                name: repo.name(),
                branch: status.branch.label(),
            });
            let repository = labels::with_path(
                &labels::target(&origin.name, &origin.branch),
                short_path(&repo.path),
            );
            for area in [Area::Conflicts, Area::Staged, Area::Unstaged] {
                for change in status.changes(area) {
                    let title = match view.by {
                        GroupBy::Project => &project,
                        GroupBy::Repository => &repository,
                        GroupBy::Kind => changes::kind_name(change.kind),
                    };
                    let entry = Entry {
                        origin: origin.clone(),
                        area,
                        change: change.clone(),
                    };
                    if let Some(files) = sections.get_mut(title) {
                        files.push(entry);
                    } else {
                        sections.insert(title.to_owned(), vec![entry]);
                    }
                }
            }
        }
        let mut rows = Vec::new();
        for (title, files) in sections {
            rows.push(Row::Heading(labels::section(&title, files.len())));
            rows.extend(files.into_iter().map(Row::File));
        }
        Listing {
            rows,
            groups,
            unavailable,
        }
    }

    pub(super) fn step_overview(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = &self.navigation.tab().all_changes else {
            return;
        };
        let listing = self.overview_rows(view);
        let place = view.place.clone();
        let opened = self.navigation.tab().file.as_ref();
        let focused = place.rows.focused(window);
        let current = listing
            .rows
            .iter()
            .position(|row| {
                let Row::File(entry) = row else { return false };
                self.navigation.repo() == Some(&entry.origin.repo)
                    && opened.is_some_and(|file| file.is(&Source::Area(entry.area), &entry.change))
            })
            .or(focused);
        let mut next = super::navigation::step(current, listing.rows.len(), forward);
        while let Some(ix) = next {
            if let Row::File(entry) = &listing.rows[ix] {
                entry.activate(self, false, window, cx);
                place.go_to(ix, window, cx);
                return;
            }
            next = super::navigation::step(Some(ix), listing.rows.len(), forward);
        }
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn reveal_overview_file(&self, repo: &std::path::Path) {
        let view = self
            .navigation
            .tab()
            .all_changes
            .as_ref()
            .expect("All Changes");
        let listing = self.overview_rows(view);
        let ix = listing.rows.iter().position(|row| {
            matches!(row, Row::File(entry) if entry.origin.repo == repo && entry.area == Area::Unstaged)
        }).expect("unstaged file in target repository");
        view.place
            .scroll
            .scroll_to_item(ix, gpui_kit::ScrollStrategy::Center);
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn overview_counts(&mut self, by: GroupBy) -> (usize, usize) {
        let view = self.navigation.overview().as_mut().unwrap();
        view.by = by;
        view.invalidate();
        let listing = self.overview_rows(self.navigation.tab().all_changes.as_ref().unwrap());
        let rows = &listing.rows;
        let groups = rows
            .iter()
            .filter(|row| matches!(row, Row::Heading(_)))
            .count();
        (groups, rows.len() - groups)
    }

    pub(super) fn render_all_changes(&self, view: &Overview, cx: &mut Context<Self>) -> AnyElement {
        let listing = self.overview_rows(view);
        let groups = &listing.groups;
        let focus = view.place.rows.clone();
        let owner = cx.entity().downgrade();
        let controls = h_flex()
            .flex_none()
            .flex_wrap()
            .gap_1()
            .px_3()
            .py_1()
            .text_size(theme::SMALL)
            .child(controls::GROUP_BY)
            .children(
                [
                    (review_text::PROJECT, GroupBy::Project),
                    (review_text::REPOSITORY, GroupBy::Repository),
                    (review_text::CHANGE_TYPE, GroupBy::Kind),
                ]
                .map(|(label, by)| {
                    choice(label, view.by == by, cx).on_click(cx.listener(move |app, _, _, cx| {
                        if let Some(view) = app.navigation.overview() {
                            view.by = by;
                            view.place = ListPlace::default();
                            view.invalidate();
                            cx.notify();
                        }
                    }))
                }),
            )
            .when(!groups.is_empty() || view.group.is_some(), |bar| {
                bar.child(
                    choice(controls::ALL_PROJECTS, view.group.is_none(), cx).on_click(
                        cx.listener(|app, _, window, cx| app.filter_changes(None, window, cx)),
                    ),
                )
                .children(groups.iter().cloned().map(|name| {
                    choice(
                        labels::group_filter(&name),
                        view.group.as_ref() == Some(&name),
                        cx,
                    )
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.filter_changes(Some(name.clone()), window, cx)
                    }))
                }))
            });
        let controls = controls.when(
            listing
                .rows
                .iter()
                .any(|row| matches!(row,Row::File(file) if file.area==Area::Staged)),
            |bar| {
                bar.child(
                    button("scan-all-secrets", crate::i18n::git_tools::SCAN, true, cx).on_click(
                        cx.listener(|app, _, window, cx| {
                            if let Some(view) = app.navigation.tab().all_changes.as_ref() {
                                let repos = app
                                    .overview_rows(view)
                                    .rows
                                    .iter()
                                    .filter_map(|row| match row {
                                        Row::File(file) if file.area == Area::Staged => {
                                            Some(file.origin.repo.clone())
                                        }
                                        _ => None,
                                    })
                                    .collect();
                                app.scan_staged(repos, window, cx);
                            }
                        }),
                    ),
                )
            },
        );
        let controls = controls.when(listing.unavailable > 0, |bar| {
            bar.child(
                div()
                    .text_color(cx.theme().warning)
                    .child(labels::not_loaded(listing.unavailable)),
            )
        });
        let list = if listing.rows.is_empty() {
            components::blank(controls::EMPTY_SELECTION, cx).into_any_element()
        } else {
            components::list(
                "all-changes",
                listing.rows.len(),
                &view.place.scroll,
                move |ix, cx| match &listing.rows[ix] {
                    Row::Heading(title) => components::group(title.clone(), cx)
                        .h(px(46.))
                        .pl_3()
                        .into_any_element(),
                    Row::File(entry) => entry.render(ix, &owner, &focus, cx),
                },
            )
        };
        v_flex()
            .size_full()
            .child(controls)
            .child(div().flex_1().min_h_0().child(self.render_files(list, cx)))
            .into_any_element()
    }
}

impl Entry {
    fn activate(&self, app: &mut Gitok, stage: bool, window: &mut Window, cx: &mut Context<Gitok>) {
        let path = &self.origin.repo;
        if app.navigation.tab().all_changes.is_none() {
            return;
        }
        let status = app
            .project
            .workspace()
            .and_then(|all| all.find(path))
            .and_then(|repo| repo.status());
        if !status.is_some_and(|s| {
            s.branch.label() == self.origin.branch && s.changes(self.area).contains(&self.change)
        }) {
            app.notice = Some(review_text::STALE_CHANGE.to_owned().into());
            cx.notify();
            return;
        }
        app.focus_change_repo(path.clone(), window, cx);
        if stage && self.area != Area::Conflicts {
            app.toggle_stage(self.area, vec![self.change.clone()], window, cx);
        } else {
            app.toggle_file(Source::Area(self.area), self.change.clone(), cx);
        }
    }

    fn render(
        &self,
        ix: usize,
        owner: &WeakEntity<Gitok>,
        focus: &components::Focuses,
        cx: &App,
    ) -> AnyElement {
        let area = match self.area {
            Area::Staged => crate::i18n::navigation::STAGED,
            Area::Unstaged => review_text::UNSTAGED,
            Area::Conflicts => review_text::CONFLICT,
        };
        let target = labels::target(&self.origin.name, &self.origin.branch);
        let active = owner
            .read_with(cx, |app, _| {
                app.navigation.repo() == Some(&self.origin.repo)
                    && app
                        .navigation
                        .tab()
                        .file
                        .as_ref()
                        .is_some_and(|f| f.is(&Source::Area(self.area), &self.change))
            })
            .unwrap_or(false);
        let label = labels::change_label(&target, area, &changes::describe(&self.change));
        let entry = self.clone();
        let owner = owner.clone();
        let detail = labels::change_detail(area, &target, &short_path(&self.origin.repo));
        let description = v_flex()
            .flex_1()
            .min_w_0()
            .child(h_flex().child(components::path(
                &self.change.path,
                self.change.kind == gitok_core::ChangeKind::Deleted,
                cx,
            )))
            .child(
                div()
                    .truncate()
                    .text_size(theme::SMALL)
                    .text_color(cx.theme().muted_foreground)
                    .child(detail),
            );
        #[cfg(not(feature = "production"))]
        let description = super::flows::measure_overview(
            description,
            super::flows::OVERVIEW_FILE,
            &self.origin.repo,
        );
        let line = components::open_row(ix, active, label.clone(), cx)
            .track_focus(&focus.of(ix, cx))
            .h(px(46.))
            .child(components::row_hint(labels::with_path(
                &label,
                self.origin.repo.display(),
            )))
            .child(description)
            .when(self.area != Area::Conflicts, |row| {
                let op = if self.area == Area::Staged {
                    crate::i18n::navigation::UNSTAGE
                } else {
                    crate::i18n::navigation::STAGE
                };
                let owner = owner.clone();
                let entry = entry.clone();
                let toggle =
                    button(("toggle-file", ix), op, true, cx).on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        let _ = owner.update(cx, |app, cx| entry.activate(app, true, window, cx));
                    });
                #[cfg(not(feature = "production"))]
                let toggle = super::flows::measure_overview(
                    toggle,
                    super::flows::OVERVIEW_TOGGLE,
                    &self.origin.repo,
                );
                row.child(toggle)
            });
        line.on_click(move |_, window, cx| {
            let _ = owner.update(cx, |app, cx| entry.activate(app, false, window, cx));
        })
        .into_any_element()
    }
}
