//! Command Palette. Dialog GPUI menjaga fokus di kotak pencarian dan
//! mengembalikannya ke pemicu sesudah ditutup.

mod search;

use crate::i18n::navigation as text;
use std::path::PathBuf;

use gitok_core::{Area, Commit, RepoState};
use gpui_kit::{
    App, AppContext as _, Context, Entity, Focusable as _, IntoElement, ParentElement as _, Render,
    Styled as _, Task, WeakEntity, Window,
    component::{
        ActiveTheme as _, Disableable as _, WindowExt as _,
        command::{Command, CommandItem, CommandState},
        dialog::{DialogEntrance, DialogId},
        h_flex,
    },
    div, px,
};

use super::{
    Gitok,
    navigation::Page,
    notice,
    queue::{Action, Kind},
    revision::Edit,
};
use crate::{platform::shortcuts, theme};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Actions,
    Files,
    FileHistory,
    Commits,
}

#[derive(Clone)]
enum Choice {
    Find(Mode),
    Open,
    Projects,
    Dashboard,
    Daily,
    Sessions,
    AllChanges,
    Activity,
    Console,
    Health,
    LocalHistory,
    Snapshots,
    Patch,
    RangeDiff,
    Bundle,
    Lfs,
    WorkspaceRelease,
    Profiles,
    WorkspacePulls,
    DependencyGraph,
    WorkspaceSearch,
    WorkspaceTimeline,
    Settings,
    Refresh,
    Page(Page),
    Visit(bool),
    Git(Box<Action>),
    ToggleAll(Area),
    Review(Edit),
    WorkspaceSync,
    SmartSync(PathBuf),
    File(PathBuf, Option<Area>),
    HistoryFile(PathBuf),
    Commit(Box<Commit>, String),
    /// Aksi massal untuk seluruh workspace.
    Batch(notice::Batch),
}

struct Entry {
    label: String,
    detail: String,
    key: Option<&'static dyn gpui_kit::Action>,
    blocked: Option<&'static str>,
    choice: Choice,
}

impl Entry {
    fn new(label: impl Into<String>, choice: Choice) -> Self {
        Self {
            label: label.into(),
            detail: String::new(),
            key: None,
            blocked: None,
            choice,
        }
    }

    fn key(mut self, key: &'static dyn gpui_kit::Action) -> Self {
        self.key = Some(key);
        self
    }

    fn blocked(mut self, reason: Option<&'static str>) -> Self {
        self.blocked = reason;
        self
    }

    fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    fn item(&self, cx: &App) -> CommandItem {
        let label = self.label.clone();
        let detail = self
            .blocked
            .map(str::to_owned)
            .unwrap_or_else(|| self.detail.clone());
        let key = self.key.and_then(|action| shortcuts::label(action, cx));
        CommandItem::new()
            .label(label.clone())
            .disabled(self.blocked.is_some())
            .child(move |_, cx| {
                let dim = cx.theme().muted_foreground;
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_3()
                    .text_size(theme::text(13.))
                    .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                    .child(
                        div()
                            .max_w_2_3()
                            .truncate()
                            .text_size(theme::MEDIUM)
                            .text_color(dim)
                            .child(detail.clone()),
                    )
                    .children(key.clone().map(|key| {
                        div()
                            .flex_none()
                            .text_size(theme::MEDIUM)
                            .text_color(dim)
                            .child(key)
                    }))
            })
    }
}

pub(super) struct Palette {
    owner: WeakEntity<Gitok>,
    repo: Option<PathBuf>,
    dialog: Option<DialogId>,
    pub(super) state: Entity<CommandState>,
    mode: Mode,
    files: Vec<search::File>,
    anchor: Option<String>,
    commits: Vec<Commit>,
    loading: Option<Task<()>>,
    problem: Option<String>,
}

impl Gitok {
    pub(super) fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .palette
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .is_some()
        {
            return;
        }
        let owner = cx.entity();
        let repo = self.navigation.repo().cloned();
        let anchor = self
            .selected_repo()
            .and_then(|repo| repo.status()?.branch.oid.clone());
        let palette = cx.new(|cx| {
            // Alasan penolakan dapat berubah saat Git selesai bekerja.
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            Palette {
                owner: owner.downgrade(),
                repo,
                dialog: None,
                state: cx.new(|cx| CommandState::new(window, cx)),
                mode: Mode::Actions,
                files: Vec::new(),
                anchor,
                commits: Vec::new(),
                loading: None,
                problem: None,
            }
        });
        self.palette = Some(palette.downgrade());
        let content = palette.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .width(px(560.))
                .centered()
                .close_button(false)
                .entrance(DialogEntrance::Fade)
                .p_0()
                .child(content.clone())
        });
        palette.update(cx, |palette, cx| {
            palette.dialog = Some(id);
            window.focus(&palette.state.focus_handle(cx), cx);
        });
    }

    pub(super) fn pick_history_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_palette(window, cx);
        if let Some(view) = self.palette.as_ref().and_then(WeakEntity::upgrade) {
            view.update(cx, |palette, cx| {
                palette.start_search(Mode::FileHistory, window, cx)
            });
        }
    }

    /// Gunakan pembuat tindakan dan alasan penolakan yang sama dengan tombol.
    fn commands(&self, cx: &App) -> Vec<Entry> {
        let mut entries = Vec::new();
        let selected = self.selected_repo().filter(|_| !self.is_covered());
        if let Some(status) = selected.and_then(|repo| repo.status()) {
            entries.push(Entry::new(text::FIND_FILES, Choice::Find(Mode::Files)));
            entries.push(
                Entry::new(text::FILE_HISTORY, Choice::Find(Mode::FileHistory))
                    .blocked(status.branch.oid.is_none().then_some(text::NO_COMMITS_YET)),
            );
            entries.push(
                Entry::new(text::FIND_COMMITS, Choice::Find(Mode::Commits))
                    .blocked(status.branch.oid.is_none().then_some(text::NO_COMMITS_YET)),
            );
        }
        if !self.is_covered() && self.navigation.repo().is_some() {
            entries.push(
                Entry::new(text::NAVIGATE_BACK, Choice::Visit(false))
                    .key(&shortcuts::PreviousVisit)
                    .blocked(
                        (!self.navigation.can_visit(false)).then_some(text::NO_EARLIER_LOCATION),
                    ),
            );
            entries.push(
                Entry::new(text::NAVIGATE_FORWARD, Choice::Visit(true))
                    .key(&shortcuts::NextVisit)
                    .blocked((!self.navigation.can_visit(true)).then_some(text::NO_LATER_LOCATION)),
            );
        }
        entries.push(Entry::new(text::OPEN_FOLDER, Choice::Open).key(&shortcuts::OpenFolder));
        entries.push(Entry::new(text::PROJECTS, Choice::Projects));
        entries.push(Entry::new(text::WORKSPACE_SESSIONS, Choice::Sessions));
        if self.project.workspace().is_some() {
            entries.push(Entry::new(text::REPOSITORY_DASHBOARD, Choice::Dashboard));
            entries.push(Entry::new(crate::i18n::health::TITLE, Choice::Health));
            entries.push(Entry::new(
                crate::i18n::local_history::TITLE,
                Choice::LocalHistory,
            ));
            entries.push(Entry::new(crate::i18n::snapshots::TITLE, Choice::Snapshots));
            entries.push(Entry::new(
                crate::i18n::workspace_release::TITLE,
                Choice::WorkspaceRelease,
            ));
            entries.push(Entry::new(crate::i18n::patch::TITLE, Choice::Patch));
            entries.push(Entry::new(
                crate::i18n::range_diff::TITLE,
                Choice::RangeDiff,
            ));
            entries.push(Entry::new(crate::i18n::bundle::TITLE, Choice::Bundle));
            if self.navigation.repo().is_some_and(|repo| {
                self.settings
                    .tool(repo, gitok_core::git_tools::LFS)
                    .is_some()
            }) {
                entries.push(Entry::new(crate::i18n::lfs::TITLE, Choice::Lfs));
            }
            entries.push(Entry::new(crate::i18n::profiles::TITLE, Choice::Profiles));
            entries.push(Entry::new(
                crate::i18n::workspace_pulls::TITLE,
                Choice::WorkspacePulls,
            ));
            entries.push(Entry::new(
                crate::i18n::dependency_graph::TITLE,
                Choice::DependencyGraph,
            ));
            entries.push(Entry::new(
                crate::i18n::workspace_search::TITLE,
                Choice::WorkspaceSearch,
            ));
            entries.push(Entry::new(
                crate::i18n::workspace_search::TIMELINE,
                Choice::WorkspaceTimeline,
            ));
            entries.push(Entry::new(text::DAILY_SUMMARY, Choice::Daily));
            if self.project.workspace().is_some_and(|w| w.repos.len() > 1) {
                entries.push(Entry::new(text::ALL_CHANGES, Choice::AllChanges));
            }
            entries.push(Entry::new(text::ACTIVITY_AND_RECOVERY, Choice::Activity));
            entries.push(Entry::new(crate::i18n::console::TITLE, Choice::Console));
        }
        entries.push(Entry::new(text::SETTINGS, Choice::Settings).key(&shortcuts::OpenSettings));
        if self.project.folder().is_some() {
            entries.push(Entry::new(text::REFRESH, Choice::Refresh).key(&shortcuts::Refresh));
        }
        if let Some(all) = self.project.workspace()
            && all.repos.len() > 1
        {
            entries.push(Entry::new(
                text::SMART_WORKSPACE_SYNC,
                Choice::WorkspaceSync,
            ));
            if let Some(root) = self.sync_root() {
                entries.push(
                    Entry::new(
                        text::SMART_SUBMODULE_SYNC,
                        Choice::SmartSync(root.to_owned()),
                    )
                    .detail(super::repositories::short_path(root)),
                );
            }
            let push = self.push_all_targets();
            entries.push(
                Entry::new(text::PUSH_ALL, Choice::Batch(notice::Batch::Push))
                    .detail(crate::i18n::Count::Repository.label(push.len()))
                    .blocked(push.is_empty().then_some(text::NO_ELIGIBLE_REPOSITORIES)),
            );
            let fetch = self.fetch_all_targets();
            entries.push(
                Entry::new(text::FETCH_ALL, Choice::Batch(notice::Batch::Fetch))
                    .detail(crate::i18n::Count::Repository.label(fetch.len()))
                    .blocked(fetch.is_empty().then_some(text::NO_ELIGIBLE_REPOSITORIES)),
            );
            let ready = all
                .repos
                .iter()
                .filter(|repo| repo.status().is_some())
                .count();
            if ready > 0 {
                entries.push(
                    Entry::new(text::AUTO_COMMIT_ALL, Choice::Batch(notice::Batch::Compose))
                        .detail(crate::i18n::Count::Repository.label(ready)),
                );
            }
        }
        let Some(repo) = selected else { return entries };
        let git = |name: &str, action: Action| {
            let reason = self.refusal_of(&repo.path, &action);
            Entry::new(name, Choice::Git(Box::new(action))).blocked(reason)
        };
        if repo.state == RepoState::Uninitialized {
            entries.push(git(
                text::INITIALIZE_SUBMODULE,
                Action::Initialize(repo.clone()),
            ));
        }
        let Some(status) = repo.status() else {
            return entries;
        };
        for page in Page::ALL {
            entries.push(Entry::new(
                text::show_page(page.title()),
                Choice::Page(page),
            ));
        }
        match self.navigation.page() {
            Page::Changes => {
                if let Some(action) = self.new_commit(cx) {
                    entries.push(git(text::COMMIT, action).key(&shortcuts::Commit));
                }
                let agent = self.settings.agent();
                if let Some(action) = self.new_auto_commit(&repo.path, agent, cx) {
                    let writer = agent
                        .map_or_else(|| text::WITHOUT_AI.into(), |a| text::send_diff(a.name()));
                    entries.push(git(text::AUTO_COMMIT, action).detail(writer));
                }
                for (area, name) in [
                    (Area::Unstaged, text::STAGE_ALL),
                    (Area::Staged, text::UNSTAGE_ALL),
                ] {
                    let count = status.changes(area).len();
                    let blocked = self
                        .refusal(&repo.path, Kind::Edit)
                        .or(match (area, count) {
                            (Area::Unstaged, 0) => Some(text::NO_CHANGES_TO_STAGE),
                            (Area::Staged, 0) => Some(text::NOTHING_IS_STAGED),
                            _ => None,
                        });
                    entries.push(
                        Entry::new(name, Choice::ToggleAll(area))
                            .detail(crate::i18n::number(count))
                            .blocked(blocked),
                    );
                }
            }
            Page::Branches => entries.push(git(text::CREATE_BRANCH, self.new_branch(cx))),
            Page::Stashes if self.navigation.tab().commit.is_none() => {
                entries.push(git(text::STASH_CHANGES, self.new_stash(cx)));
            }
            Page::Worktrees => {
                if let Some(action) = self.new_worktree(cx) {
                    entries.push(git(text::CREATE_WORKTREE, action));
                }
            }
            _ => {}
        }
        for edit in Edit::ALL {
            entries.push(
                Entry::new(edit.title(), Choice::Review(edit))
                    .blocked(self.refusal(&repo.path, Kind::Rewrite)),
            );
        }
        for remote in self.remote_actions(repo, status) {
            let detail = match &remote.action {
                Action::Push(target) => {
                    crate::i18n::remotes::route(&target.branch, &target.push_config.summary())
                }
                _ => status.branch.label(),
            };
            entries.push(git(remote.name, remote.action).detail(detail));
        }
        entries
    }
}

impl Palette {
    fn choose(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.dialog else { return };
        if !self
            .owner
            .read_with(cx, |app, _| self.repo.as_ref() == app.navigation.repo())
            .unwrap_or(false)
        {
            self.dialog = None;
            window.close_dialog_by_id(id, cx);
            return;
        }
        if let Choice::Find(mode) = choice {
            self.start_search(mode, window, cx);
            return;
        }
        self.dialog = None;
        window.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, owner| {
            app.palette = None;
            match choice {
                Choice::Open => app.choose_folder(None, window, owner),
                Choice::Projects => app.open_chooser(window, owner),
                Choice::WorkspaceTimeline => {
                    app.workspace_timeline(window, owner);
                }
                Choice::WorkspaceSearch => {
                    app.workspace_search(window, owner);
                }
                Choice::DependencyGraph => {
                    app.dependency_graph(window, owner);
                }
                Choice::WorkspacePulls => {
                    app.workspace_pulls(window, owner);
                }
                Choice::Profiles => {
                    app.profiles(window, owner);
                }
                Choice::Patch => {
                    app.patch(window, owner);
                }
                Choice::RangeDiff => {
                    app.range_diff(window, owner);
                }
                Choice::Bundle => {
                    app.bundle(window, owner);
                }
                Choice::Lfs => {
                    app.lfs(window, owner);
                }
                Choice::WorkspaceRelease => {
                    app.workspace_release(window, owner);
                }
                Choice::Snapshots => {
                    app.snapshots(window, owner);
                }
                Choice::LocalHistory => {
                    app.local_history(None, window, owner);
                }
                Choice::Health => {
                    app.show_health(window, owner);
                }
                Choice::Console => {
                    app.show_console(window, owner);
                }
                Choice::Activity => {
                    app.show_activity(window, owner);
                }
                Choice::AllChanges => app.open_all_changes(owner),
                Choice::Sessions => {
                    app.sessions(window, owner);
                }
                Choice::Daily => {
                    app.daily(window, owner);
                }
                Choice::Dashboard => {
                    app.dashboard(window, owner);
                }
                Choice::Settings => app.open_settings(owner),
                Choice::Refresh => app.reload(window, owner),
                Choice::Visit(forward) => app.revisit(forward, window, owner),
                Choice::Page(page) => app.show_page(page, owner),
                Choice::WorkspaceSync => app.workspace_sync(window, owner),
                Choice::SmartSync(root) => app.review_sync(&root, window, owner),
                Choice::Review(edit) => app.review(edit, window, owner),
                Choice::Git(action) => app.act_here(Some(*action), window, owner),
                Choice::ToggleAll(area) => app.toggle_all(area, window, owner),
                Choice::HistoryFile(path) => {
                    if let Some(oid) = self.anchor.clone() {
                        app.open_timeline(oid, path, window, owner);
                    }
                }
                Choice::File(path, area) => app.show_found_file(path, area, window, owner),
                Choice::Commit(commit, query) => {
                    app.show_page(Page::History, owner);
                    app.open_search_result(*commit, query, owner);
                }
                Choice::Batch(notice::Batch::Push) => {
                    if let Some(root) = app.project.root() {
                        let root = root.to_owned();
                        app.review_targets(&root, super::notice::Batch::Push, window, owner);
                    }
                }
                Choice::Batch(notice::Batch::Fetch) => {
                    if let Some(root) = app.project.root() {
                        let root = root.to_owned();
                        app.review_targets(&root, super::notice::Batch::Fetch, window, owner);
                    }
                }
                Choice::Batch(notice::Batch::Compose) => {
                    app.edit_compose_all(window, owner);
                }
                Choice::Find(_) => unreachable!(),
            }
        });
    }
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.state.read(cx).query(cx);
        let mut entries = match self.mode {
            Mode::Actions => self
                .owner
                .read_with(cx, Gitok::commands)
                .unwrap_or_default(),
            Mode::Files | Mode::FileHistory => self.matching_files(&query),
            Mode::Commits => self
                .commits
                .iter()
                .map(|commit| {
                    Entry::new(
                        &commit.subject,
                        Choice::Commit(Box::new(commit.clone()), query.to_string()),
                    )
                    .detail(text::commit_detail(commit.short_oid(), &commit.author))
                })
                .collect(),
        };
        // "Commit" yang belum bisa dipakai tidak boleh memilih "Auto Commit"
        // atau "Find commits" sebagai gantinya.
        if self.mode == Mode::Actions
            && entries
                .iter()
                .any(|entry| entry.label.eq_ignore_ascii_case(query.trim()))
        {
            entries.retain(|entry| entry.label.eq_ignore_ascii_case(query.trim()));
        }
        let more = self.mode != Mode::Actions && entries.len() > search::LIMIT;
        if more {
            entries.truncate(search::LIMIT);
        }
        let (title, placeholder, empty) = match self.mode {
            Mode::Actions => (
                text::COMMAND_PALETTE,
                text::FIND_A_COMMAND,
                text::NO_COMMANDS,
            ),
            Mode::FileHistory => (
                text::FILE_HISTORY,
                text::SEARCH_COMMITTED_FILES,
                text::NO_COMMITTED_FILES,
            ),
            Mode::Files => (text::FILES, text::SEARCH_PATH, text::NO_FILES),
            Mode::Commits => (text::COMMITS, text::SEARCH_COMMIT, text::NO_COMMITS),
        };
        let empty = if self.loading.is_some() {
            text::SEARCHING.to_owned()
        } else {
            self.problem
                .clone()
                .unwrap_or_else(|| match (self.mode, query.trim().is_empty()) {
                    (Mode::Files, true) => text::EMPTY_FOLDER.into(),
                    (Mode::FileHistory, true) => text::EMPTY_COMMIT.into(),
                    _ => empty.into(),
                })
        };
        let mode = self.mode;
        let this = cx.entity().downgrade();
        let typing = this.clone();
        let owner = self
            .owner
            .read_with(cx, |app, _| app.selected_repo().map(|repo| repo.name()))
            .ok()
            .flatten();
        let heading = text::palette_heading(title, owner.as_deref());
        let heading = if more {
            text::limited_results(&heading, search::LIMIT)
        } else {
            heading
        };
        Command::new(&self.state)
            .h(px(340.))
            .bordered(false)
            .aria_label(title)
            .placeholder(placeholder)
            .max_h(px(268.))
            .filterable(mode == Mode::Actions)
            .items(entries.iter().map(|entry| entry.item(cx)))
            .empty(move |_, _, cx| {
                div()
                    .p_3()
                    .text_size(theme::MEDIUM)
                    .text_color(cx.theme().muted_foreground)
                    .child(empty.clone())
            })
            .footer(move |_, _, cx| {
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_3()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .text_size(theme::SMALL)
                    .text_color(cx.theme().muted_foreground)
                    .child(div().flex_1().min_w_0().truncate().child(heading.clone()))
                    .child(text::KEYBOARD_HELP)
            })
            .on_query(move |value, _, cx| {
                let _ = typing.update(cx, |palette, cx| {
                    if palette.mode == mode {
                        if mode == Mode::Commits {
                            palette.find_commits(value.to_owned(), cx);
                        }
                        cx.notify();
                    }
                });
            })
            .on_confirm(move |index, window, cx| {
                let Some(entry) = entries.get(index.row).filter(|item| item.blocked.is_none())
                else {
                    return;
                };
                let _ = this.update(cx, |palette, cx| {
                    if palette.mode == mode && palette.state.read(cx).query(cx) == query {
                        palette.choose(entry.choice.clone(), window, cx);
                    }
                });
            })
    }
}
