//! Sidebar: merek, repo utama dan semua submodule-nya, dan penanda update.

mod dashboard;
mod layout;
use crate::i18n::controls;
use crate::i18n::repositories as labels;
use crate::i18n::workspace as workspace_text;
pub(super) use layout::Layout;
#[cfg(not(feature = "production"))]
pub(super) use layout::{Color, Label, Symbol};
use layout::{Drag, Row};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use super::context_menu::Target as MenuTarget;
use gitok_core::{Branch, Drift, RepoKind, RepoState, Workspace};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::{
    AnyElement, App, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Role, StatefulInteractiveElement as _, Styled as _, Window,
    assets::IconName,
    component::{ActiveTheme as _, Icon, Sizable as _, h_flex, spinner::Spinner, v_flex},
    div, img,
    prelude::FluentBuilder as _,
    px, uniform_list,
};
use gpui_kit::{Focusable as _, component::input::Input};

use super::{
    Gitok,
    chooser::project_name,
    navigation::step,
    notice::{Batch, Place},
    queue::{Action, Job},
    updates,
};
use crate::{
    channel,
    components::{
        LiveRegion as _, Pressable as _, ROW, button, hint, icon_button, outlined, ringed,
        scrollbar,
    },
    motion::Glow,
    platform::{
        shortcuts::{self, SelectNext, SelectPrevious},
        window,
    },
    theme,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    Changed,
    Conflicts,
    Unpushed,
    Behind,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Counts {
    changes: usize,
    conflicts: usize,
    ahead: u32,
    unknown_push: bool,
    behind: u32,
}

impl Counts {
    fn add(&mut self, other: Self) {
        self.unknown_push |= other.unknown_push;
        self.changes += other.changes;
        self.conflicts += other.conflicts;
        self.ahead = self.ahead.saturating_add(other.ahead);
        self.behind = self.behind.saturating_add(other.behind);
    }

    fn outgoing_label(self) -> String {
        labels::outgoing(self.unknown_push, self.ahead)
    }

    fn status_line(self) -> String {
        labels::status(self.changes, self.behind, &self.outgoing_label())
    }

    fn conflict_badge(self, cx: &App) -> Option<impl IntoElement> {
        (self.conflicts > 0).then(|| {
            h_flex()
                .flex_none()
                .gap_1()
                .text_size(theme::SMALL)
                .text_color(cx.theme().danger)
                .child(Icon::new(IconName::TriangleAlert).xsmall())
                .child(crate::i18n::Count::Conflict.label(self.conflicts))
        })
    }

    fn matches(self, filter: Filter) -> bool {
        match filter {
            Filter::All => true,
            Filter::Changed => self.changes > 0,
            Filter::Conflicts => self.conflicts > 0,
            Filter::Unpushed => self.ahead > 0,
            Filter::Behind => self.behind > 0,
        }
    }
}

/// Ringkasan dibuat di latar belakang, sekali per pembacaan. Menggambar
/// sidebar tidak perlu menyalin semua perubahan dan snapshot file.
pub(super) struct RepoSummary {
    path: PathBuf,
    name: String,
    depth: usize,
    pub(super) description: String,
    state: SummaryState,
    counts: Counts,
    group: Option<Counts>,
    branch: String,
}

enum SummaryState {
    Ready { sync: Option<String>, warning: bool },
    Uninitialized,
    Failed,
}

pub(super) fn summarize(workspace: &Workspace) -> Arc<[RepoSummary]> {
    let mut occurrences = HashMap::new();
    for repo in workspace
        .repos
        .iter()
        .filter(|repo| repo.kind == RepoKind::Root)
    {
        *occurrences.entry(repo.name()).or_insert(0) += 1;
    }
    let mut rows: Vec<RepoSummary> = workspace
        .repos
        .iter()
        .map(|repo| {
            let mut name = repo.name();
            if repo.kind == RepoKind::Root
                && occurrences.get(&name).is_some_and(|count| *count > 1)
                && let Some(parent) = repo.path.parent()
            {
                name = format!("{}/{}", project_name(parent), name);
            }
            let mut counts = Counts::default();
            let (state, description) = match &repo.state {
                RepoState::Ready(status) => {
                    let changes = status.changed_path_count();
                    let branch = &status.branch;
                    let conflicts = status.conflicts.len();
                    counts = Counts {
                        changes,
                        conflicts,
                        ahead: branch.outgoing.unwrap_or_default(),
                        unknown_push: branch.has_remote
                            && branch.oid.is_some()
                            && !branch.is_detached()
                            && branch.outgoing.is_none(),
                        behind: branch.behind,
                    };
                    let mut description = labels::branch_changes(&branch_label(branch), changes);
                    if conflicts > 0 {
                        description.push_str(&labels::unresolved(conflicts));
                    }
                    if branch.upstream.is_some() {
                        description
                            .push_str(&labels::tracked(branch.behind, &counts.outgoing_label()));
                    } else if !branch.has_remote {
                        description.push_str(labels::NO_REMOTE);
                    } else if !branch.is_detached() {
                        description.push_str(&labels::publish(&counts.outgoing_label()));
                    }
                    (
                        SummaryState::Ready {
                            sync: sync_label(branch),
                            warning: branch.is_detached(),
                        },
                        description,
                    )
                }
                RepoState::Uninitialized => (
                    SummaryState::Uninitialized,
                    labels::UNINITIALIZED.to_owned(),
                ),
                RepoState::Failed(error) => (SummaryState::Failed, error.to_string()),
            };
            RepoSummary {
                counts,
                group: None,
                branch: repo
                    .status()
                    .map(|s| branch_label(&s.branch))
                    .unwrap_or_default(),
                path: repo.path.clone(),
                name,
                depth: repo.depth,
                description,
                state,
            }
        })
        .collect();
    let mut root = 0;
    for i in 0..rows.len() {
        if rows[i].depth == 0 {
            root = i;
            continue;
        }
        let counts = rows[i].counts;
        let parent = &mut rows[root];
        let group = parent.group.get_or_insert(parent.counts);
        group.add(counts);
    }
    rows.into()
}

impl Gitok {
    pub(super) fn clear_repo_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.repo_query
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.show_filters = false;
        self.sidebar_filter = Filter::All;
        self.repositories_place = Default::default();
        cx.notify();
    }

    fn sidebar_rows(&self, cx: &App) -> Vec<Row> {
        let query = self.repo_query.read(cx).value().trim().to_lowercase();
        self.sidebar
            .rows(&self.project.summaries, &query, self.sidebar_filter)
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn sidebar_changes(&self, path: &Path) -> Option<usize> {
        self.project
            .summaries
            .iter()
            .find(|r| r.path == path)
            .map(|r| r.counts.changes)
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn sidebar_conflicts(&self, path: &Path) -> Option<(usize, usize)> {
        let rows = &self.project.summaries;
        let i = rows.iter().position(|r| r.path == path)?;
        let root = rows[..=i].iter().rfind(|r| r.depth == 0)?;
        Some((
            rows[i].counts.conflicts,
            root.group.unwrap_or(root.counts).conflicts,
        ))
    }

    #[cfg(not(feature = "production"))]
    pub(super) fn visible_repos(&self, cx: &App) -> Vec<usize> {
        self.sidebar_rows(cx)
            .iter()
            .filter_map(Row::index)
            .collect()
    }

    pub(super) fn sidebar_index(&self, repo: &Path, cx: &App) -> Option<usize> {
        self.sidebar_rows(cx).iter().position(|row| {
            row.index()
                .is_some_and(|ix| self.project.summaries[ix].path == repo)
        })
    }

    pub(super) fn select_first_result(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((row, ix)) = self
            .sidebar_rows(cx)
            .iter()
            .enumerate()
            .find_map(|(row, item)| Some((row, item.index()?)))
        {
            self.select(self.project.summaries[ix].path.clone(), window, cx);
            self.repositories_place.go_to(row, window, cx);
        }
    }

    fn repo_filters(&self, cx: &Context<Self>) -> impl IntoElement {
        let filters = [
            (crate::i18n::controls::ALL, Filter::All),
            (workspace_text::CHANGED, Filter::Changed),
            (crate::i18n::navigation::CONFLICTS, Filter::Conflicts),
            (workspace_text::UNPUSHED, Filter::Unpushed),
            (workspace_text::BEHIND, Filter::Behind),
        ];
        v_flex()
            .flex_none()
            .gap_1()
            .pb_1()
            .child(
                Input::new(&self.repo_query)
                    .small()
                    .aria_label(controls::FIND_REPOSITORY),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .children(filters.map(|(name, value)| {
                        crate::components::choice(name, self.sidebar_filter == value, cx).on_click(
                            cx.listener(move |app, _, _, cx| {
                                app.sidebar_filter = value;
                                app.repositories_place = Default::default();
                                cx.notify();
                            }),
                        )
                    })),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        button("add-to-sidebar", controls::ADD_REPOSITORY, true, cx).on_click(
                            cx.listener(|app, _, window, cx| app.add_repository(window, cx)),
                        ),
                    )
                    .child(
                        button("new-group", controls::NEW_GROUP_MENU, true, cx).on_click(
                            cx.listener(|app, _, window, cx| {
                                if let Some(repo) = app.navigation.repo().cloned() {
                                    app.new_group(&repo, window, cx);
                                }
                            }),
                        ),
                    ),
            )
    }

    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.entity().downgrade();
        let marker = self
            .update
            .map(|offer| updates::marker(offer, self.update_phase, cx).into_any_element());
        v_flex()
            .size_full()
            .pt(window::SIDEBAR_TOP)
            .pb_4()
            .px_2()
            .gap(px(2.))
            .bg(cx.theme().sidebar)
            .on_action(cx.listener(|this, _: &SelectNext, window, cx| {
                this.step_repository(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectPrevious, window, cx| {
                this.step_repository(false, window, cx);
            }))
            .child(
                h_flex()
                    .justify_between()
                    .child(brand(cx))
                    .when(self.project.workspace().is_some(), |bar| {
                        bar.child(
                            icon_button(
                                "add-repository",
                                IconName::Plus,
                                controls::ADD_REPOSITORY,
                                cx,
                            )
                            .on_click(
                                cx.listener(|app, _, window, cx| app.add_repository(window, cx)),
                            ),
                        )
                        .child(
                            icon_button(
                                "dashboard",
                                IconName::LayoutDashboard,
                                crate::i18n::navigation::REPOSITORY_DASHBOARD,
                                cx,
                            )
                            .on_click(cx.listener(
                                |app, _, window, cx| {
                                    app.dashboard(window, cx);
                                },
                            )),
                        )
                    })
                    .child(
                        icon_button(
                            "filter-repos",
                            if self.show_filters {
                                IconName::X
                            } else {
                                IconName::Search
                            },
                            if self.show_filters {
                                workspace_text::CLEAR_REPOSITORY_FILTERS
                            } else {
                                workspace_text::FIND_AND_FILTER_REPOSITORIES
                            },
                            cx,
                        )
                        .on_click(cx.listener(|app, _, window, cx| {
                            if app.show_filters {
                                app.clear_repo_filters(window, cx);
                                app.focus.focus(window, cx);
                            } else {
                                app.show_filters = true;
                                window.focus(&app.repo_query.focus_handle(cx), cx);
                                cx.notify();
                            }
                        })),
                    ),
            )
            .when(self.show_filters, |bar| bar.child(self.repo_filters(cx)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    // Sampai ke tepi panel, supaya scrollbar punya jalurnya
                    // sendiri di kanan baris.
                    .mr(px(-8.))
                    .pr(theme::GUTTER)
                    .id("repository-list")
                    .role(Role::List)
                    .aria_label(labels::REPOSITORIES)
                    .child(self.render_repositories(cx))
                    .child(scrollbar(&self.repositories_place.scroll)),
            )
            .children(self.render_other_jobs(cx))
            .children(self.discovery_row(cx))
            .children(self.render_batches(cx))
            .children(marker)
            .child(self.render_project(cx))
            .context_menu(move |menu, _, _| menu.item(super::context_menu::add_repository(&owner)))
    }

    /// Tindakan yang tidak terlihat di daftar repo. Push All sudah punya
    /// tempat sendiri, termasuk selama berpindah proyek.
    pub(super) fn other_jobs(&self) -> Vec<&Job> {
        let pushing = self.operations.pushing_all().map(|(repo, _)| repo);
        let mut jobs = self
            .operations
            .active()
            .filter(|job| {
                job.quiet_left().is_zero()
                    && !self.project.contains(&job.repo)
                    && !(matches!(job.action, Action::Push(_)) && pushing == Some(&job.repo))
            })
            .collect::<Vec<_>>();
        jobs.sort_by_key(|job| (&job.repo, job.action.name()));
        jobs
    }

    fn render_other_jobs(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let jobs = self.other_jobs();
        if jobs.is_empty() {
            return None;
        }
        let rows = jobs
            .into_iter()
            .enumerate()
            .map(|(ix, job)| {
                let (project, repo) = (job.project.clone(), job.repo.clone());
                let name = if project == repo {
                    project_name(&repo)
                } else {
                    format!("{} / {}", project_name(&project), project_name(&repo))
                };
                let progress = job.progress();
                let label = labels::open(&short_path(&repo), &progress);
                let glow = Glow::new(cx.theme().muted, cx.theme().secondary_active);
                let row = ringed(h_flex().id(ix))
                    .flex_none()
                    .px(px(6.))
                    .py_1()
                    .gap_2()
                    .rounded_md()
                    .pressable(label.clone(), cx)
                    .child(glow)
                    .child(Spinner::new().xsmall())
                    .child(
                        v_flex()
                            .min_w_0()
                            .text_size(theme::COMPACT)
                            .child(div().line_height(theme::text(17.)).truncate().child(name))
                            .child(
                                div()
                                    .truncate()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(progress),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show_job(&project, &repo, window, cx);
                    }));
                hint(row, label)
            })
            .collect::<Vec<_>>();
        Some(
            v_flex()
                .id("other-jobs")
                .flex_none()
                .max_h(px(140.))
                .overflow_y_scroll()
                .children(rows)
                .into_any_element(),
        )
    }

    pub(super) fn show_job(
        &mut self,
        project: &Path,
        repo: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project.contains(repo) {
            self.select(repo.to_owned(), window, cx);
        } else {
            self.chooser
                .selections
                .insert(project.to_owned(), repo.to_owned());
            self.open_folders(vec![project.to_owned()], window, cx);
        }
    }

    /// Aksi massal di sidebar. Saat diam semuanya sebaris sebagai tombol
    /// ringkas; yang sedang berjalan atau barunya selesai mendapat barisnya
    /// sendiri, supaya tetap terlihat.
    fn render_batches(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        for lane in [Batch::Push, Batch::Fetch, Batch::Compose] {
            rows.extend(self.render_batch(cx, lane));
        }
        rows.extend(self.render_batch_buttons(cx));
        rows
    }

    /// Baris proses atau hasil untuk `lane`, bila ada.
    fn render_batch(&self, cx: &mut Context<Self>, lane: Batch) -> Option<AnyElement> {
        let (running, stopping, waiting, stop, done) = match lane {
            Batch::Push => (
                self.operations.pushing_all(),
                self.operations.is_stopping(),
                self.operations.waiting_to_push().collect::<Vec<_>>(),
                Batch::Push,
                Place::PushAll,
            ),
            Batch::Fetch => (
                self.operations.fetching_all(),
                self.operations.is_stopping_fetch(),
                self.operations.waiting_to_fetch().collect::<Vec<_>>(),
                Batch::Fetch,
                Place::FetchAll,
            ),
            Batch::Compose => (
                self.operations.composing_all(),
                self.operations.is_stopping_compose(),
                self.operations.waiting_to_compose().collect::<Vec<_>>(),
                Batch::Compose,
                Place::ComposeAll,
            ),
        };
        let (verb, stop_id, stop_hint) = match lane {
            Batch::Push => (
                workspace_text::PUSHING,
                "stop-push-all",
                workspace_text::STOP_PUSH_HINT,
            ),
            Batch::Fetch => (
                workspace_text::FETCHING,
                "stop-fetch-all",
                workspace_text::STOP_FETCH_HINT,
            ),
            Batch::Compose => (
                workspace_text::FILLING_THE_MESSAGE_OF,
                "stop-compose-all",
                workspace_text::STOP_FILL_HINT,
            ),
        };
        let content = if let Some((repo, turn)) = running {
            let name = self.repo_name(repo);
            let shown = if self.project.contains(repo) {
                name.clone()
            } else {
                project_name(repo)
            };
            let next = waiting
                .iter()
                .map(|repo| self.repo_name(repo))
                .collect::<Vec<_>>();
            let rest = if next.is_empty() {
                workspace_text::THIS_IS_THE_LAST_ONE.to_owned()
            } else {
                workspace_text::next_repositories(&next)
            };
            let progress = div()
                .id("batching")
                .live_message(
                    Role::Status,
                    if stopping {
                        workspace_text::STOPPING.to_owned()
                    } else {
                        labels::batch_label(verb, &name, turn)
                    },
                )
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(theme::COMPACT)
                .text_color(cx.theme().muted_foreground)
                .child(if stopping {
                    workspace_text::STOPPING.to_owned()
                } else {
                    labels::batch_progress(turn, &shown)
                });
            let stopping_hint = match lane {
                Batch::Push => workspace_text::pushing_repo(&name, &rest),
                Batch::Fetch => workspace_text::fetching_repo(&name, &rest),
                Batch::Compose => workspace_text::composing_repo(&name, &rest),
            };
            h_flex()
                .gap(px(6.))
                .child(hint(progress, stopping_hint))
                .child(hint(
                    outlined(
                        button(
                            stop_id,
                            crate::i18n::controls::STOP.to_owned(),
                            !stopping,
                            cx,
                        ),
                        cx,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match stop {
                            Batch::Push => this.operations.stop_push_all(),
                            Batch::Fetch => this.operations.stop_fetch_all(),
                            Batch::Compose => this.operations.stop_compose_all(),
                        };
                        cx.notify();
                    })),
                    stop_hint,
                ))
                .into_any_element()
        } else {
            self.render_done(done, cx)?
        };
        Some(
            div()
                .flex_none()
                // Sama tinggi untuk semua barisnya, supaya daftar repo di
                // atasnya tidak bergeser saat isinya berganti.
                .h(px(ROW))
                .flex()
                .flex_col()
                .justify_center()
                .px_2()
                .child(content)
                .into_any_element(),
        )
    }

    /// Tombol ikon sebaris untuk tiap aksi massal yang tidak sedang
    /// berjalan. Ikannya cuma ikon supaya muat di sidebar yang sempit;
    /// jumlah dan urutannya ada di petunjuknya.
    fn render_batch_buttons(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let workspace = self.project.workspace()?;
        if workspace.repos.len() < 2 {
            return None;
        }
        let project = workspace.root().path.clone();
        let mut buttons = Vec::new();
        for (batch, id, icon, tip, available) in [
            (
                Batch::Push,
                "push-all",
                IconName::ArrowUp,
                workspace_text::REVIEW_PUSH_TARGETS,
                self.operations.pushing_all().is_none() && !self.push_all_targets().is_empty(),
            ),
            (
                Batch::Fetch,
                "fetch-all",
                IconName::ArrowDown,
                workspace_text::REVIEW_FETCH_TARGETS,
                self.operations.fetching_all().is_none() && !self.fetch_all_targets().is_empty(),
            ),
        ] {
            if available {
                let root = project.clone();
                buttons.push(
                    icon_button(id, icon, tip, cx)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.review_targets(&root, batch, window, cx)
                        }))
                        .into_any_element(),
                );
            }
        }
        // Setiap repo yang sudah terbaca bisa diberi pesan.
        let ready = workspace
            .repos
            .iter()
            .filter(|repo| repo.status().is_some())
            .count();
        if ready > 0 && self.operations.composing_all().is_none() {
            let tip = workspace_text::COMPOSE_ALL_HINT;
            let button = icon_button("compose-all", IconName::Sparkles, tip, cx)
                .on_click(cx.listener(|this, _, window, cx| this.edit_compose_all(window, cx)));
            buttons.push(button.into_any_element());
        }
        if self.project.saved.is_some() && ready > 1 {
            buttons.push(
                icon_button(
                    "workspace-sync",
                    IconName::FolderSync,
                    crate::i18n::navigation::SMART_WORKSPACE_SYNC,
                    cx,
                )
                .on_click(cx.listener(|app, _, window, cx| app.workspace_sync(window, cx)))
                .into_any_element(),
            );
        } else if let Some(root) = self.sync_root() {
            let tip = workspace_text::sync_hint(&short_path(root));
            let root = root.to_owned();
            buttons.push(
                icon_button("smart-sync", IconName::FolderSync, tip, cx)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.review_sync(&root, window, cx)),
                    )
                    .into_any_element(),
            );
        }
        if buttons.is_empty() {
            return None;
        }
        Some(
            div()
                .flex_none()
                .h(px(ROW))
                .flex()
                .flex_col()
                .justify_center()
                .px_2()
                .child(
                    h_flex()
                        .gap(px(4.))
                        .min_w_0()
                        .children(buttons)
                        .into_any_element(),
                )
                .into_any_element(),
        )
    }

    fn render_repositories(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let repos = self.project.summaries.clone();
        let selected = self.navigation.repo().cloned();
        let owner = cx.entity().downgrade();
        let place = self.repositories_place.clone();
        let visible = self.sidebar_rows(cx);
        if visible.is_empty() && self.show_filters {
            return div()
                .p_2()
                .text_sm()
                .child(controls::NO_MATCHING_REPOSITORIES)
                .into_any_element();
        }
        let folds = self.sidebar.folded.clone();
        let labels = self.sidebar.labels.clone();
        let groups = self.sidebar.groups.clone();
        let filtering = self.sidebar_filter != Filter::All
            || !self.repo_query.read(cx).value().trim().is_empty();
        let problems = repos
            .iter()
            .map(|repo| {
                let count = self.project.problems.for_repo(&repo.path).count();
                let auto = self.project.fetching.problem(&repo.path);
                match (count, auto) {
                    (0, None) => None,
                    (0, Some(_)) => Some(self.fetch_hint(&repo.path).to_string()),
                    (1, _) => Some(workspace_text::failed_operation(&repo.name)),
                    _ => Some(workspace_text::failed_operations(count, &repo.name)),
                }
            })
            .collect::<Vec<_>>();
        let busy = repos
            .iter()
            .map(|repo| Some(self.operations.shown(&repo.path)?.0.progress()))
            .collect::<Vec<_>>();
        uniform_list("repositories", visible.len(), move |range, _, cx| {
            range
                .map(|ix| {
                    let row = &visible[ix];
                    let Some(index) = row.index() else {
                        let Row::Group(id, counts) = row else {
                            unreachable!()
                        };
                        let group = &groups[*id];
                        let name = group.name.clone();
                        let label = counts.status_line();
                        let owner = owner.clone();
                        let group_row = ringed(h_flex().id(ix))
                            .h(theme::text(40.))
                            .px_2()
                            .gap_1()
                            .pressable(
                                labels::group_action(&group.name, &label, counts.conflicts),
                                cx,
                            )
                            .child(
                                Icon::new(if group.closed {
                                    IconName::ChevronRight
                                } else {
                                    IconName::ChevronDown
                                })
                                .xsmall(),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(theme::SMALL)
                                            .font_weight(FontWeight::BOLD)
                                            .child(name.clone()),
                                    )
                                    .child(div().truncate().text_size(theme::TINY).child(label)),
                            )
                            .children(counts.conflict_badge(cx))
                            .track_focus(&place.rows.of(ix, cx));
                        let item = draggable(group_row, Drag::Group(name.clone()), &owner)
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |app, cx| {
                                    app.edit_sidebar(
                                        |layout| {
                                            if let Some(group) =
                                                layout.groups.iter_mut().find(|g| g.name == name)
                                            {
                                                group.closed = !group.closed;
                                            }
                                        },
                                        cx,
                                    )
                                });
                            });
                        return div().pb(px(2.)).child(item);
                    };
                    let repo = &repos[index];
                    let path = repo.path.clone();
                    let owner = owner.clone();
                    let menu = MenuTarget::Repo(path.clone()).menu(&owner);
                    let item = repo_item(
                        ix,
                        repo,
                        labels.get(&path).copied(),
                        busy[index].as_deref(),
                        selected.as_ref() == Some(&path),
                        (!filtering && repo.group.is_some() && !matches!(row, Row::Pin(_)))
                            .then(|| (folds.contains(&path), owner.clone())),
                        cx,
                    )
                    .track_focus(&place.rows.of(ix, cx));
                    let item = item.when_some(problems[index].clone(), |item, title| {
                        let target = path.clone();
                        let owner = owner.clone();
                        let indicator =
                            icon_button("repo-problem", IconName::CircleAlert, title, cx).on_click(
                                move |_, window, cx| {
                                    cx.stop_propagation();
                                    let _ = owner.update(cx, |app, cx| {
                                        app.show_problem(target.clone(), window, cx)
                                    });
                                },
                            );
                        #[cfg(not(feature = "production"))]
                        let indicator = if selected.as_ref() == Some(&path) {
                            super::flows::measure(indicator, 5)
                        } else {
                            indicator
                        };
                        item.child(indicator)
                    });
                    let item = if matches!(row, Row::Pin(_)) {
                        draggable(item.child("★"), Drag::Pin(path.clone()), &owner)
                    } else if repo.depth == 0 && !filtering {
                        draggable(item, Drag::Root(path.clone()), &owner)
                    } else {
                        item
                    };
                    let item = item.on_click(move |_, window, cx| {
                        let _ = owner.update(cx, |this, cx| this.select(path.clone(), window, cx));
                    });
                    #[cfg(not(feature = "production"))]
                    let item = if ix == 0 {
                        super::flows::measure(item, 0)
                    } else {
                        item
                    };
                    // Celah antarbaris ikut tinggi baris, karena semua baris
                    // di uniform_list harus setinggi yang pertama.
                    div().pb(px(2.)).child(item.context_menu(menu))
                })
                .collect()
        })
        .size_full()
        .track_scroll(&self.repositories_place.scroll)
        .into_any_element()
    }

    /// Pindah ke repo di bawah atau di atas yang sedang ditampilkan.
    pub(super) fn step_repository(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let repos = &self.project.summaries;
        let visible = self.sidebar_rows(cx);
        let shown = self.repositories_place.rows.focused(window).or_else(|| {
            visible.iter().position(|row| {
                row.index()
                    .is_some_and(|i| self.navigation.repo() == Some(&repos[i].path))
            })
        });
        if let Some(ix) = step(shown, visible.len(), forward) {
            if let Some(index) = visible[ix].index() {
                self.select(repos[index].path.clone(), window, cx);
            }
            self.repositories_place.go_to(ix, window, cx);
        }
    }

    /// Letak proyek dan versi aplikasi. Tingginya tetap selama memuat ulang.
    fn render_project(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let path = self.active_root().or_else(|| self.project.root());
        v_flex()
            .flex_none()
            .px_2()
            .gap_1()
            .text_size(theme::SMALL)
            .text_color(cx.theme().muted_foreground)
            .when_some(path, |this, path| {
                let glow = Glow::new(cx.theme().muted, cx.theme().secondary_active);
                let (name, path) = match &self.project.saved {
                    Some(saved) => (
                        saved.name.clone(),
                        workspace_text::workspace_summary(
                            &saved.name,
                            &super::workspaces::repository_count(saved.roots.len()),
                        ),
                    ),
                    None => (project_name(path), short_path(path)),
                };
                let project = ringed(h_flex().id("project"))
                    .h(px(ROW))
                    // Tulisannya, bukan latarnya, yang sejajar dengan yang lain.
                    .mx(px(-8.))
                    .px(px(6.))
                    .gap_1()
                    .rounded_md()
                    .pressable(workspace_text::open_project(&path), cx)
                    .child(glow)
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(
                        Icon::new(IconName::ChevronsUpDown)
                            .size(px(12.))
                            .flex_none(),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        // Menekannya lagi menutup daftarnya.
                        if !this.close_chooser(cx) {
                            this.open_chooser(window, cx);
                        }
                    }));
                this.child(hint(project, workspace_text::choose_project(&path)))
            })
            .child(
                h_flex()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(if self.project.is_slow() {
                                workspace_text::REFRESHING
                            } else {
                                workspace_text::VERSION
                            }),
                    )
                    .child(
                        icon_button(
                            "palette",
                            IconName::Search,
                            shortcuts::with_key(
                                crate::i18n::navigation::COMMAND_PALETTE,
                                &shortcuts::OpenPalette,
                                cx,
                            ),
                            cx,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.open_palette(window, cx))),
                    )
                    .child(
                        icon_button(
                            "settings",
                            IconName::Settings,
                            shortcuts::with_key(
                                crate::i18n::navigation::SETTINGS,
                                &shortcuts::OpenSettings,
                                cx,
                            ),
                            cx,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx))),
                    ),
            )
    }
}

/// Path dengan folder home disingkat menjadi `~`.
pub(super) fn short_path(path: &Path) -> String {
    match std::env::home_dir().and_then(|home| Some(path.strip_prefix(home).ok()?.to_owned())) {
        Some(inside) => format!("~/{}", inside.display()),
        None => path.display().to_string(),
    }
}

fn brand(cx: &App) -> impl IntoElement {
    static LOGO: std::sync::LazyLock<Arc<gpui_kit::RenderImage>> = std::sync::LazyLock::new(|| {
        let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/sidebar.bgra"));
        let image = image::RgbaImage::from_raw(48, 48, bytes.to_vec()).expect("48×48 sidebar icon");
        Arc::new(gpui_kit::RenderImage::new([image::Frame::new(image)]))
    });
    let theme = cx.theme();
    h_flex()
        .min_w_0()
        .gap_2()
        .px_2()
        .pb_3()
        .child(img(Arc::clone(&LOGO)).flex_none().size(px(24.)))
        .child(
            v_flex()
                .min_w_0()
                .child(
                    div()
                        .text_size(theme::text(13.5))
                        .line_height(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .truncate()
                        .child(channel::NAME),
                )
                .child(
                    div()
                        .text_size(theme::TINY)
                        .line_height(px(13.))
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(if channel::PRODUCTION {
                            workspace_text::GIT_WITH_SUBMODULES
                        } else {
                            workspace_text::LOCAL_BUILD
                        }),
                ),
        )
}

impl gpui_kit::Render for Drag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = match self {
            Drag::Group(name) => name.clone(),
            Drag::Pin(path) | Drag::Root(path) => project_name(path),
        };
        div().p_2().bg(cx.theme().background).child(name)
    }
}

fn draggable(
    row: gpui_kit::Stateful<gpui_kit::Div>,
    target: Drag,
    owner: &gpui_kit::WeakEntity<Gitok>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    use gpui_kit::AppContext as _;
    let owner = owner.clone();
    row.on_drag(target.clone(), |source, _, _, cx| {
        cx.new(|_| source.clone())
    })
    .on_drop(move |source: &Drag, _, cx| {
        let _ = owner.update(cx, |app, cx| {
            let summaries = app.project.summaries.clone();
            app.edit_sidebar(|layout| layout.move_item(source, &target, &summaries), cx);
        });
    })
}

fn repo_item(
    ix: usize,
    repo: &RepoSummary,
    label: Option<layout::Label>,
    progress: Option<&str>,
    active: bool,
    fold: Option<(bool, gpui_kit::WeakEntity<Gitok>)>,
    cx: &App,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let theme = cx.theme();
    let name = repo.name.clone();
    let dim = theme.muted_foreground;
    let show_extra_icon = fold.is_some();
    let collapsed = fold.as_ref().is_some_and(|(closed, _)| *closed);
    let detail = if collapsed && let Some(group) = repo.group {
        labels::group(
            group.changes,
            group.conflicts,
            group.behind,
            &group.outgoing_label(),
        )
    } else {
        repo.description.clone()
    };
    let description = progress.unwrap_or(&detail);
    let counts = if collapsed {
        repo.group.unwrap_or(repo.counts)
    } else {
        repo.counts
    };
    let state = match &repo.state {
        _ if progress.is_some() => Spinner::new().xsmall().into_any_element(),
        _ if collapsed => div().into_any_element(),
        SummaryState::Ready { sync, warning } => h_flex()
            .gap(px(6.))
            .when(*warning, |this| {
                this.child(
                    Icon::new(IconName::TriangleAlert)
                        .xsmall()
                        .text_color(theme.warning),
                )
            })
            .children(sync.clone())
            .into_any_element(),
        SummaryState::Uninitialized => labels::UNINITIALIZED.into_any_element(),
        SummaryState::Failed => Icon::new(IconName::CircleAlert)
            .xsmall()
            .text_color(theme.danger)
            .into_any_element(),
    };
    let glow =
        Glow::new(theme.muted, theme.secondary_active).selected(active.then_some(theme.border));
    let leading = if let Some((closed, owner)) = fold {
        let root = repo.path.clone();
        icon_button(
            "fold-group",
            if closed {
                IconName::ChevronRight
            } else {
                IconName::ChevronDown
            },
            if closed {
                workspace_text::EXPAND_REPOSITORY_GROUP
            } else {
                workspace_text::COLLAPSE_REPOSITORY_GROUP
            },
            cx,
        )
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            let _ = owner.update(cx, |app, cx| {
                app.edit_sidebar(
                    |layout| {
                        if !layout.folded.remove(&root) {
                            layout.folded.insert(root.clone());
                        }
                    },
                    cx,
                );
            });
        })
        .into_any_element()
    } else if let Some(label) = label {
        label.icon(cx).into_any_element()
    } else {
        Icon::new(if repo.depth == 0 {
            IconName::FolderGit2
        } else {
            IconName::Package
        })
        .size(theme::ROW_ICON)
        .text_color(if active { theme.info } else { dim })
        .into_any_element()
    };
    let item = ringed(h_flex().id(ix))
        .h(theme::text(40.))
        // Bersama tempat cincin fokus, 8 px di kedua sisi.
        .pr(px(6.))
        // Batasi indentasi agar submodule bertingkat tetap terbaca pada 158 px.
        .pl(px(6. + 12. * repo.depth.min(3) as f32))
        .gap(px(4.))
        .rounded_md()
        .text_size(theme::text(12.5))
        .text_color(if active { theme.foreground } else { dim })
        .when(active, |this| this.font_weight(FontWeight::MEDIUM))
        .pressable(labels::row_label(&name, description), cx)
        .role(Role::ListItem)
        .aria_selected(active)
        .child(glow)
        .when(active, |row| {
            row.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(7.))
                    .bottom(px(7.))
                    .w(px(3.))
                    .rounded_full()
                    .bg(theme.info),
            )
        })
        .child(
            h_flex()
                .flex_none()
                .w(px(20.))
                .justify_center()
                .child(leading),
        )
        .children(
            label
                .filter(|_| show_extra_icon)
                .map(|label| label.icon(cx)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().line_height(theme::text(17.)).truncate().child(name))
                .child(
                    h_flex()
                        .min_w_0()
                        .text_size(theme::TINY)
                        .font_weight(FontWeight::NORMAL)
                        .text_color(dim)
                        .line_height(theme::text(14.))
                        .child(div().flex_1().min_w_0().truncate().child(if collapsed {
                            repo.group.unwrap().status_line()
                        } else {
                            repo.branch.clone()
                        }))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(theme::SMALL)
                                .child(state),
                        ),
                ),
        )
        .children(counts.conflict_badge(cx))
        .when(counts.changes > 0, |row| {
            row.child(
                h_flex()
                    .flex_none()
                    .min_w(theme::text(23.))
                    .h(theme::text(18.))
                    .justify_center()
                    .px(px(5.))
                    .rounded_full()
                    .bg(theme.secondary_active)
                    .text_color(theme.foreground)
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(theme::SMALL)
                    .child(crate::i18n::number(counts.changes)),
            )
        });
    hint(item, labels::row_hint(&repo.path, description))
}

/// Nama branch, atau commit-nya bila HEAD terlepas.
pub(super) fn branch_label(branch: &Branch) -> String {
    if branch.is_detached() {
        workspace_text::detached_at(&branch.label())
    } else {
        branch.label()
    }
}

/// Commit yang belum di-pull (↓) dan belum di-push (↑), bila ada.
pub(super) fn sync_label(branch: &Branch) -> Option<String> {
    let outgoing = if branch.has_remote && !branch.is_detached() && branch.oid.is_some() {
        branch.outgoing
    } else {
        Some(branch.outgoing.unwrap_or_default())
    };
    labels::sync_counts(branch.behind, outgoing)
}

/// Selisih pointer submodule dalam kata-kata, bukan hash.
pub(super) fn drift_label(drift: Option<Drift>) -> String {
    let (ahead, behind) = drift.map_or((0, 0), |d| (d.ahead, d.behind));
    labels::drift(ahead, behind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drift_is_described_in_commits() {
        let label = |ahead, behind| drift_label(Some(Drift { ahead, behind }));
        assert_eq!(label(1, 0), "1 new commit");
        assert_eq!(label(2, 0), "2 new commits");
        assert_eq!(label(0, 3), "3 missing commits");
        assert_eq!(label(1, 4), "1 new commit, 4 missing");
        assert_eq!(drift_label(None), "different commit");
    }
}
