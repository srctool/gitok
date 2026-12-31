//! Keadaan aplikasi. Setiap modul di bawahnya mengurus satu bagian darinya, dan
//! hanya mereka yang bisa menyentuh isi [`Gitok`].

mod activity;
mod agent_worktree;
mod all_changes;
mod archive;
mod auto_commit;
mod bisect;
mod branches;
mod browse;
mod bundle;
mod changelists;
mod changes;
mod chooser;
mod closing;
mod code_review;
mod compare;
mod compare_files;
mod compose_all;
mod context_menu;
mod daily;
mod dashboard;
mod dependency_graph;
mod deployment;
mod destinations;
mod dialog;
mod diff;
mod diff_theme;
mod discard;
mod discovery;
mod drafts;
mod fetching;
mod file_history;
mod fixups;
#[cfg(not(feature = "production"))]
pub(crate) mod flows;
mod git_check;
mod git_tools;
mod grouping;
mod guided;
mod health;
mod history;
mod hosting;
mod identity;
mod ignore;
mod lfs;
mod listing;
mod local_history;
mod merge_preview;
mod message_options;
mod navigation;
mod notice;
mod notice_problems;
mod operations;
mod outside;
mod page;
mod palette;
mod patch;
mod preferences;
mod profiles;
mod project;
mod protection;
mod pull_composer;
mod push_check;
mod push_to;
mod queue;
mod range_diff;
mod release;
mod remotes;
mod replay;
mod repo_tabs;
mod repositories;
mod resolver;
mod revision;
mod rules;
mod secret_scan;
mod sessions;
mod setup;
mod skeleton;
mod snapshots;
mod sparse;
mod stashes;
mod submodule_sync;
mod targets;
mod updates;
mod watching;
mod workflows;
mod workspace_pulls;
mod workspace_release;
mod workspace_search;
mod workspaces;
mod worktrees;

use std::path::PathBuf;

use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, Task, Window,
    component::{
        ActiveTheme as _,
        dialog::DialogId,
        input::{InputEvent, InputState},
        resizable::{ResizableState, h_resizable, resizable_panel},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    components::ListPlace,
    i18n::{controls, workspace},
    motion,
    platform::{
        folders,
        shortcuts::{
            self, Back, Commit, OpenFolder, OpenPalette, OpenSettings, Refresh, SelectNext,
            SelectPrevious,
        },
    },
    projects::Projects,
    settings::{Panel, Settings},
    theme,
};

use chooser::Chooser;
use drafts::Drafts;
use navigation::{Navigation, Page};
use notice::{BatchFailure, Done, Notice};
use outside::Outside;
use preferences::Preferences;
use project::Project;
use queue::Operations;

pub(crate) struct Gitok {
    project: Project,
    navigation: Navigation,
    /// Nama branch baru, sekaligus saringan daftar branch.
    branch_name: Entity<InputState>,
    /// Branch untuk worktree baru.
    worktree_name: Entity<InputState>,
    /// Pesan untuk stash baru; boleh kosong.
    stash_message: Entity<InputState>,
    /// Nama remote yang akan ditambah atau diubah.
    remote_name: Entity<InputState>,
    /// Alamat remote yang akan ditambah atau diubah.
    remote_url: Entity<InputState>,
    /// Remote yang alamatnya sedang diubah; `None` berarti menambah remote baru.
    remote_editing: Option<gitok_core::RemoteEntry>,
    drafts: Drafts,
    recovery: sessions::Recovery,
    operations: Operations,
    git_check: git_check::GitCheck,
    activity: activity::Activity,
    releases: workspace_release::Book,
    /// Berjalan selama ada tindakan yang belum selesai.
    clock: Option<Task<()>>,
    /// Dialog tentang tindakan yang masih berjalan, saat pengguna mau keluar.
    closing_dialog: Option<DialogId>,
    notice: Option<Notice>,
    upstream_check: Option<page::UpstreamCheck>,
    signatures: history::Signatures,
    protection: Option<gpui_kit::WeakEntity<protection::Dialog>>,
    confirmed_pushes: std::collections::HashMap<std::path::PathBuf, gitok_core::PushTarget>,
    done: Option<Done>,
    batch_failure: Option<BatchFailure>,
    /// Repo yang pesannya gagal disusun oleh Auto Commit all, sampai
    /// ringkasannya tampil.
    compose_failures: Vec<(std::path::PathBuf, String)>,
    settings: Settings,
    /// Halaman Settings; `None` bila tidak sedang terbuka.
    preferences: Option<Preferences>,
    /// Proyek yang bisa dibuka.
    chooser: Chooser,
    outside: Outside,
    review: Option<gpui_kit::WeakEntity<revision::Review>>,
    rename: Option<gpui_kit::WeakEntity<branches::Rename>>,
    setup: Option<gpui_kit::WeakEntity<setup::Setup>>,
    target_dialog: Option<gpui_kit::WeakEntity<targets::Targets>>,
    sync_dialog: Option<gpui_kit::WeakEntity<submodule_sync::SyncDialog>>,
    workspace_editor: Option<gpui_kit::WeakEntity<workspaces::WorkspaceEditor>>,
    message_dialog: Option<gpui_kit::WeakEntity<message_options::Options>>,
    rebases: range_diff::Recent,
    comparison_dialog: Option<gpui_kit::WeakEntity<compare::Picker>>,
    replay_dialog: Option<gpui_kit::WeakEntity<replay::Preview>>,
    resolver: Option<gpui_kit::WeakEntity<resolver::Resolver>>,
    deploying: bool,
    fixup_reviews: std::collections::HashMap<PathBuf, (String, String)>,
    group_dialog: Option<gpui_kit::WeakEntity<grouping::Groups>>,
    assignment: Option<gpui_kit::WeakEntity<agent_worktree::Assignment>>,
    code_review_dialog: Option<gpui_kit::WeakEntity<code_review::CodeReview>>,
    compose_all_editor: Option<gpui_kit::WeakEntity<compose_all::ComposeAll>>,
    palette: Option<gpui_kit::WeakEntity<palette::Palette>>,
    /// Proyek dibaca ulang sendiri saat berubah dari luar.
    keeps_up: bool,
    #[cfg(not(feature = "production"))]
    idle_trace: Option<flows::IdleTrace>,
    signal_restart: bool,
    update: Option<updates::Offer>,
    update_phase: Option<updates::Phase>,
    repositories_place: ListPlace,
    repo_query: Entity<InputState>,
    sidebar_filter: repositories::Filter,
    show_filters: bool,
    sidebar: repositories::Layout,
    /// Lebar daftar file di sebelah diff, juga setelah diff-nya ditutup.
    file_panels: Entity<ResizableState>,
    panes: Entity<ResizableState>,
    focus: FocusHandle,
    _updates: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Gitok {
    fn panel(&self, panel: Panel) -> gpui_kit::component::resizable::ResizablePanel {
        let (min, max) = panel.limits();
        resizable_panel()
            .size(px(self
                .navigation
                .width(panel)
                .unwrap_or_else(|| self.settings.width(panel))))
            .size_range(px(min)..px(max))
    }

    /// Hanya simpan saat pembatas dilepas, bukan saat ukuran jendela berubah.
    fn save_width(&mut self, panel: Panel, state: &Entity<ResizableState>, cx: &mut Context<Self>) {
        if let Some(&width) = state.read(cx).sizes().first() {
            self.navigation.resized(panel, width.into());
            if let Err(error) = self.settings.set_width(panel, width.into()) {
                self.notice = Some(error.into());
                cx.notify();
            }
        }
    }

    pub(crate) fn new(
        folder: Option<PathBuf>,
        signal_restart: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (settings, problem) = Settings::load(folders::settings());
        gitok_core::set_git_program(settings.git_program());
        theme::apply(settings.appearance(), window, cx);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let repo_query =
            cx.new(|cx| InputState::new(window, cx).placeholder(controls::FIND_REPOSITORY));
        let branch_name =
            cx.new(|cx| InputState::new(window, cx).placeholder(controls::BRANCH_HINT));
        let worktree_name = cx.new(|cx| {
            InputState::new(window, cx).placeholder(workspace::BRANCH_FOR_THE_NEW_WORKTREE)
        });
        let stash_message =
            cx.new(|cx| InputState::new(window, cx).placeholder(controls::STASH_MESSAGE_HINT));
        let remote_name =
            cx.new(|cx| InputState::new(window, cx).placeholder(controls::REMOTE_NAME_HINT));
        let remote_url =
            cx.new(|cx| InputState::new(window, cx).placeholder(controls::REMOTE_URL_HINT));
        let panes = cx.new(|_| ResizableState::default());
        let file_panels = cx.new(|_| ResizableState::default());
        let subscriptions = vec![
            cx.subscribe_in(
                &repo_query,
                window,
                |app, _, event, window, cx| match event {
                    InputEvent::Change => {
                        app.repositories_place = Default::default();
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => app.select_first_result(window, cx),
                    _ => {}
                },
            ),
            cx.subscribe(&panes, |this, state, _, cx| {
                this.save_width(Panel::Sidebar, &state, cx)
            }),
            cx.subscribe(&file_panels, |this, state, _, cx| {
                this.save_width(Panel::Files, &state, cx)
            }),
            cx.subscribe_in(
                &branch_name,
                window,
                |this, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.create_branch(window, cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ),
            cx.subscribe_in(
                &worktree_name,
                window,
                |this, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.create_worktree(window, cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ),
            cx.subscribe_in(&stash_message, window, |this, _, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.create_stash(window, cx);
                }
            }),
            cx.subscribe_in(
                &remote_name,
                window,
                |this, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.save_remote(window, cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ),
            cx.subscribe_in(
                &remote_url,
                window,
                |this, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.save_remote(window, cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ),
            cx.observe_window_appearance(window, |this, window, cx| {
                theme::apply(this.settings.appearance(), window, cx);
            }),
            // Elemen yang terfokus bisa hilang, misalnya kotak pesan saat pindah
            // repo atau baris yang baru di-stage. Tanpa ini semua pintasan mati.
            cx.on_focus_lost(window, |this, window, cx| {
                // Induknya lebih dulu, misalnya diff yang tombolnya hilang.
                let nearest = window.focus_lost_restore_target(cx);
                nearest.unwrap_or(this.focus.clone()).focus(window, cx);
            }),
            // Pengguna biasanya kembali dari editor atau terminal: perbarui.
            cx.observe_window_activation(window, |this, window, cx| {
                #[cfg(not(feature = "production"))]
                if let Some(trace) = &mut this.idle_trace {
                    trace.activation(window.is_window_active());
                }
                motion::follow_system(cx);
                // Hasil yang sudah terlihat; saat kembali, isinya bisa usang.
                if !window.is_window_active() && this.done.take().is_some() {
                    cx.notify();
                }
                if window.is_window_active() && this.shows_chooser() {
                    this.look_for_projects(cx);
                }
                let project = &this.project;
                if window.is_window_active()
                    && project.workspace().is_some()
                    && !project.is_reading()
                {
                    this.refresh(window, cx);
                }
            }),
        ];
        motion::reduce(settings.reduces_motion(), cx);
        let (projects, unread) = Projects::load(folders::settings());
        let last_workspace = projects
            .last_workspace()
            .filter(|_| folder.is_none() && settings.reopens_last())
            .cloned();
        let sidebar = repositories::Layout::load();
        let sidebar_error = sidebar.as_ref().err().cloned();
        let mut this = Self {
            project: Project::default(),
            navigation: Navigation::default(),
            branch_name,
            worktree_name,
            stash_message,
            remote_name,
            remote_url,
            remote_editing: None,
            drafts: Drafts::default(),
            recovery: sessions::Recovery::default(),
            operations: Operations::default(),
            git_check: Default::default(),
            activity: activity::Activity::default(),
            releases: Default::default(),
            clock: None,
            closing_dialog: None,
            notice: None,
            upstream_check: None,
            signatures: Default::default(),
            protection: None,
            confirmed_pushes: Default::default(),
            done: None,
            batch_failure: None,
            compose_failures: Vec::new(),
            settings,
            preferences: None,
            chooser: Chooser::new(projects),
            outside: Outside::new(),
            palette: None,
            review: None,
            rename: None,
            setup: None,
            target_dialog: None,
            sync_dialog: None,
            workspace_editor: None,
            message_dialog: None,
            rebases: Default::default(),
            comparison_dialog: None,
            replay_dialog: None,
            resolver: None,
            deploying: false,
            fixup_reviews: Default::default(),
            group_dialog: None,
            assignment: None,
            code_review_dialog: None,
            compose_all_editor: None,
            keeps_up: true,
            #[cfg(not(feature = "production"))]
            idle_trace: None,
            signal_restart,
            update: None,
            update_phase: None,
            repositories_place: ListPlace::default(),
            repo_query,
            sidebar_filter: Default::default(),
            show_filters: false,
            sidebar: sidebar.unwrap_or_default(),
            file_panels,
            panes,
            focus,
            _updates: updates::watch(cx),
            _subscriptions: subscriptions,
        };
        if let Some(workspace) = last_workspace {
            this.open_workspace(workspace, window, cx);
        } else if let Some(folder) = folder {
            this.open(folder, None, window, cx);
        } else if this.settings.reopens_last() {
            let roots = this.chooser.projects.open_repositories().to_vec();
            let active = this.chooser.projects.active_repository();
            this.open_sidebar(roots, active, window, cx);
        }
        let problems = [problem, unread, sidebar_error].into_iter().flatten();
        let problems = problems.collect::<Vec<_>>().join("\n");
        this.notice = (!problems.is_empty()).then(|| problems.into());
        this.probe_git(false, window, cx);
        this.look_for_projects(cx);
        this.look_for_programs(cx);
        this
    }

    /// Berpindah ke bawah atau ke atas di daftar yang sedang tampil.
    fn step_row(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.preferences.is_none() && self.shows_chooser() {
            self.step_project(forward, window, cx);
        } else if self.navigation.tab().timeline.is_some() && self.navigation.tab().commit.is_none()
        {
            self.step_timeline(forward, window, cx);
        } else {
            self.step_file(forward, window, cx);
        }
    }

    /// Isi repo tertutup oleh halaman lain.
    fn is_covered(&self) -> bool {
        self.preferences.is_some() || self.chooser.is_open
    }

    /// Nama yang diketik juga menyaring daftar, jadi jangan sampai terbawa ke
    /// repo lain dan menyembunyikan branch di sana.
    fn clear_names(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let inputs = [
            &self.branch_name,
            &self.worktree_name,
            &self.stash_message,
            &self.remote_name,
            &self.remote_url,
        ];
        for input in inputs {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.remote_editing = None;
    }
}

impl Render for Gitok {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(not(feature = "production"))]
        flows::DRAWN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if std::mem::take(&mut self.signal_restart) {
            window.on_next_frame(|_, _| {
                use std::io::Write as _;
                let _ = writeln!(std::io::stdout(), "Gitok window ready");
            });
        }
        #[cfg(not(feature = "production"))]
        let started = self.idle_trace.as_ref().map(|_| std::time::Instant::now());
        let content = div()
            .id("gitok")
            .key_context(shortcuts::CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .font_features(theme::steady_digits())
            .on_action(
                cx.listener(|this, _: &OpenPalette, window, cx| this.open_palette(window, cx)),
            )
            .on_action(cx.listener(|this, _: &OpenFolder, window, cx| {
                this.choose_folder(None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Refresh, window, cx| this.reload(window, cx)))
            // Di tab lain kotak pesannya tidak terlihat.
            .when(
                self.navigation.page() == Page::Changes
                    && !self.is_covered()
                    && !self.full_screen(),
                |this| {
                    this.on_action(
                        cx.listener(|this, _: &Commit, window, cx| this.commit(window, cx)),
                    )
                },
            )
            .on_action(
                cx.listener(|this, _: &shortcuts::PreviousVisit, window, cx| {
                    this.revisit(false, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &shortcuts::NextVisit, window, cx| {
                this.revisit(true, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &shortcuts::FindDiff, window, cx| this.find_diff(window, cx)),
            )
            .on_action(cx.listener(|this, _: &Back, window, cx| {
                if !this.is_covered() && this.close_find(window, cx) {
                    return;
                }
                if !cx.stop_active_drag(window) {
                    this.back(cx);
                } else {
                    cx.notify();
                }
            }))
            .on_action(
                cx.listener(|this, _: &SelectNext, window, cx| this.step_row(true, window, cx)),
            )
            .on_action(cx.listener(|this, _: &SelectPrevious, window, cx| {
                this.step_row(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| this.open_settings(cx)))
            .child(if self.update_phase == Some(updates::Phase::Installing) {
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(controls::INSTALLING_UPDATE)
                    .into_any_element()
            } else if self.full_screen() {
                self.render_full_screen(cx)
            } else {
                h_resizable("panes")
                    .with_state(&self.panes)
                    .child(self.panel(Panel::Sidebar).child(self.render_sidebar(cx)))
                    .child(resizable_panel().child(self.render_page(window, cx)))
                    .into_any_element()
            })
            .on_drag_move(outside::notice_drag)
            .on_drop(cx.listener(|this, dropped, window, cx| {
                this.open_dropped(dropped, window, cx);
            }))
            .child(self.render_drop_target(cx));
        #[cfg(not(feature = "production"))]
        if let (Some(trace), Some(started)) = (&mut self.idle_trace, started) {
            trace.rendered(started);
        }
        content
    }
}
