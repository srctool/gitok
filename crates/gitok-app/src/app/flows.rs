//! `gitok --check-flows <folder>`: jalankan alur kerja sungguhan di jendela
//! sungguhan, lalu keluar. Hanya ada di build Dev.
//!
//! Proyek dan `git` yang bisa diperlambat disiapkan oleh `tests/flows.rs`.
//! Skenarionya berurutan, dan yang belakangan memakai hasil yang sebelumnya.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{self, Command},
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use gitok_core::{Agent, Area, Change, RepoStatus, Workspace};
use gpui_kit::{
    App, AsyncWindowContext, Context, ExternalPaths, FileDropEvent, Focusable as _, KeyDownEvent,
    KeyUpEvent, Keystroke, MouseButton, MouseUpEvent, PlatformInput, ScrollStrategy, WeakEntity,
    Window,
    base::{ReduceMotionPreference, set_reduce_motion_preference},
    component::{ActiveTheme as _, WindowExt as _, diff::DiffMode},
    point, px,
};

use super::{
    Gitok,
    chooser::project_name,
    dialog::Question,
    diff::Source,
    history::HistoryRow,
    listing::Listing,
    navigation::Page,
    notice::{self, Batch, Place},
    operations::typed,
    preferences::AgentChoice,
    queue::Action,
    revision::Edit,
    setup::Mode,
};
use crate::{
    check,
    components::ROW,
    platform::{folders, programs::Kind, shortcuts},
    projects::Projects,
    settings::{AUTO_FETCH, Appearance, FontSize, Panel, Pull, Scheme, Settings},
};

mod archive;
mod bisect;
mod branch_sets;
mod bundle;
mod combobox;
mod console;
mod dependency_graph;
mod end_to_end;
#[cfg(feature = "frame-metrics")]
mod frames;
mod ignore;
mod lfs;
mod load;
mod local_history;
mod patch;
mod profiles;
mod protection;
mod range_diff;
mod recovery;
mod release;
mod snapshots;
#[cfg(feature = "visual-tests")]
mod visual;
mod workflows;
mod workspace_pulls;
mod workspace_release;
mod workspace_search;

/// Berisi lama jeda dan potongan perintah git yang harus diperlambat.
const SLOW_GIT: &str = "GITOK_SLOW_GIT";
/// Berisi lama jeda, kode keluar, dan jawaban agent tiruan.
const FAKE_AGENT: &str = "GITOK_FAKE_AGENT";
/// Awal nama file tempat terminal dan editor tiruan mencatat yang diterimanya.
const FAKE_PROGRAMS: &str = "GITOK_FAKE_PROGRAMS";
/// Cukup lama untuk berpindah selagi git berjalan, juga di komputer yang sibuk.
const SLOW: Duration = Duration::from_secs(2);
/// Yang lebih lama dari ini dianggap tidak akan pernah selesai.
const PATIENCE: Duration = Duration::from_secs(40);
const PAUSE: Duration = Duration::from_millis(50);

/// Berapa kali seluruh jendela sudah digambar.
pub(super) static DRAWN: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn start(window: &mut Window, cx: &mut Context<Gitok>) {
    cx.spawn_in(window, async move |gitok, cx| {
        let (Some(slow), Some(agent)) = (env::var_os(SLOW_GIT), env::var_os(FAKE_AGENT)) else {
            check::fail(format_args!("{SLOW_GIT} or {FAKE_AGENT} is not set"));
        };
        let mut flow = Flow {
            gitok,
            cx,
            slow: slow.into(),
            agent: agent.into(),
            failures: 0,
        };
        // Pembacaan yang datang sendiri akan mengacaukan skenario yang bergantung
        // pada urutan. Itu diuji di `from_outside`.
        flow.with(|this, _, _| this.keeps_up = false);
        flow.idle().await;
        if let Some(base) = env::var_os("GITOK_RESTORE_SIDEBAR") {
            let base = PathBuf::from(base);
            let restored = flow.with(|app, _, _| {
                app.project.saved.is_none()
                    && app.project.roots == [base.join("friend"), base.join("project")]
                    && app.navigation.repo() == Some(&base.join("friend"))
                    && app.project.contains(&base.join("project/libs/auth"))
            });
            flow.check(
                "a fresh process restores open roots and the active repository",
                restored,
                "restart",
            );
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_PREREQUISITES").is_some() {
            prerequisites(&mut flow).await;
            println!("Prerequisites verified");
            process::exit(i32::from(flow.failures > 0));
        }
        if let Ok(phase) = env::var("GITOK_CHECK_RECOVERY") {
            recovery::run(&mut flow, &phase).await;
            process::exit(i32::from(flow.failures > 0));
        }
        let Some(root) = flow.with(|this, _, _| this.navigation.repo().cloned()) else {
            check::fail("the project could not be opened");
        };
        let repos = Repos {
            auth: root.join("libs/auth"),
            core_repo: root.join("libs/core"),
            root,
        };
        if env::var_os("GITOK_LOAD_TEST").is_some() {
            load::run(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_VISUAL").is_some() {
            #[cfg(feature = "visual-tests")]
            {
                visual::run(&mut flow).await;
                process::exit(i32::from(flow.failures > 0));
            }
            #[cfg(not(feature = "visual-tests"))]
            check::fail("enable --features visual-tests for GITOK_VISUAL");
        }
        if env::var_os("GITOK_FRAME_METRICS").is_some() {
            #[cfg(feature = "frame-metrics")]
            {
                frames::run(&mut flow, &repos).await;
                process::exit(i32::from(flow.failures > 0));
            }
            #[cfg(not(feature = "frame-metrics"))]
            check::fail("enable --features frame-metrics for GITOK_FRAME_METRICS");
        }
        if env::var_os("GITOK_BENCHMARK").is_some() {
            benchmark(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_MEASURE_PATH").is_some() {
            measure_path(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_DIFF_THEME").is_some() {
            compare_files(&mut flow, &repos).await;
            word_changes(&mut flow, &repos).await;
            compare_revisions(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_COMPARE_FILES").is_some() {
            compare_files(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_SIDEBAR").is_some() {
            projects(&mut flow, &repos).await;
            sidebar_projects(&mut flow, &repos).await;
            dropping(&mut flow, &repos).await;
            switching_projects(&mut flow, &repos).await;
            flow.select(&repos.beside("friend"));
            flow.with(|app, w, cx| assert!(app.may_close(w, cx)));
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_SESSIONS").is_some() {
            workspace_sessions(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_EXTERNAL_DIFF").is_some() {
            external_diff(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_MERGE_PREVIEW").is_some() {
            moving_merge(&mut flow, &repos).await;
            branching(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_BROWSE").is_some() {
            browse_commit(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_HEALTH").is_some() {
            check_failed_push(&mut flow, &repos).await;
            recovery::health(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_COMMIT_RECOVERY").is_some() {
            recovery::commit_retry(&mut flow, &repos.root).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_SYNC_RECEIPTS").is_some() {
            recovery::sync_receipts(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_WORKSPACE_SYNC").is_some() {
            workspace_sync(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_GUIDE").is_some() {
            // The full suite puts the fake agent on PATH in install_agents.
            let program = format!("{}{}", Agent::Claude.id(), env::consts::EXE_SUFFIX);
            fs::rename(repos.beside(&program), repos.beside("bin").join(program)).unwrap();
            guided_message(&mut flow, &repos).await;
            issue_branches(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_LISTS").is_some() {
            changelists(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_PREVIEWS").is_some() {
            sync(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_ALL_CHANGES").is_some() {
            all_changes(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_I18N").is_some() {
            expanded_tabs(&mut flow).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_E2E").is_some() {
            end_to_end::run(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_STACK").is_some() {
            branch_stack(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_SPARSE").is_some() {
            sparse_checkout(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_UPSTREAM").is_some() {
            missing_upstream(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_RERERE").is_some() {
            rerere(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_SIGNATURE").is_some() {
            signature(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_ACTIONS").is_some() {
            action_history(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_COMPOSER").is_some() {
            pull_composer(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_PULL_WORKTREE").is_some() {
            pull_worktree(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_LOCAL_HISTORY").is_some() {
            local_history::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_SNAPSHOTS").is_some() {
            snapshots::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_WORKSPACE_SEARCH").is_some() {
            workspace_search::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_DEPENDENCY_GRAPH").is_some() {
            dependency_graph::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_GITLAB").is_some() {
            remotes(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_WORKSPACE_PULLS").is_some() {
            workspace_pulls::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_CONSOLE").is_some() {
            console::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_PROFILES").is_some() {
            profiles::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_PATCH").is_some() {
            patch::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_RANGE_DIFF").is_some() {
            range_diff::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_ARCHIVE").is_some() {
            archive::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_BUNDLE").is_some() {
            bundle::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_WORKFLOWS").is_some() {
            workflows::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_LFS").is_some() {
            lfs::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_BISECT").is_some() {
            bisect::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_RELEASE").is_some() {
            release::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_WORKSPACE_RELEASE").is_some() {
            workspace_release::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_IGNORE").is_some() {
            ignore::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_COMBOBOX").is_some() {
            combobox::check(&mut flow).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_PROTECTION").is_some() {
            protection::check(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_WORKSPACE_BRANCH").is_some() {
            workspace_branches(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_CLEANUP").is_some() {
            cleanup_branches(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_REPLAY").is_some() {
            editing_history(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_SEARCH").is_some() {
            advanced_search(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_LINES").is_some() {
            select_lines(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        install_agents(&mut flow, &repos).await;
        if env::var_os("GITOK_CHECK_DAILY").is_some() {
            daily_summary(&mut flow).await;
            process::exit(i32::from(flow.failures > 0));
        }
        if env::var_os("GITOK_CHECK_AGENTS").is_some() {
            agent_selection(&mut flow, &repos).await;
            agent_worktree(&mut flow, &repos).await;
            // Seperti sesudah auto_commit_with_agent, diff mengganti satu baris.
            save(&repos.core_repo, "a.txt", "for the agent\n");
            code_review(&mut flow, &repos).await;
            process::exit(i32::from(flow.failures > 0));
        }
        compare_files(&mut flow, &repos).await;
        keyboard_commit(&mut flow, &repos).await;
        word_changes(&mut flow, &repos).await;
        external_diff(&mut flow, &repos).await;
        browse_commit(&mut flow, &repos).await;
        compare_revisions(&mut flow, &repos).await;
        dragging_files(&mut flow, &repos).await;
        file_history(&mut flow, &repos).await;
        editing_history(&mut flow, &repos).await;
        cleanup_branches(&mut flow, &repos).await;
        pull_worktree(&mut flow, &repos).await;
        pull_composer(&mut flow, &repos).await;
        action_history(&mut flow, &repos).await;
        signature(&mut flow, &repos).await;
        rerere(&mut flow, &repos).await;
        sparse_checkout(&mut flow, &repos).await;
        branch_stack(&mut flow, &repos).await;
        agent_worktree(&mut flow, &repos).await;
        changelists(&mut flow, &repos).await;
        guided_message(&mut flow, &repos).await;
        issue_branches(&mut flow, &repos).await;
        commit_groups(&mut flow, &repos).await;
        appearance(&mut flow, &repos).await;
        palette(&mut flow, &repos).await;
        advanced_search(&mut flow, &repos).await;
        part_of_a_file(&mut flow, &repos).await;
        arrows(&mut flow, &repos).await;
        late_results(&mut flow, &repos).await;
        drafts(&mut flow, &repos).await;
        refusals(&mut flow, &repos).await;
        failed_commits(&mut flow, &repos).await;
        locked(&mut flow, &repos).await;
        auto_commit(&mut flow, &repos).await;
        auto_commit_with_agent(&mut flow, &repos).await;
        code_review(&mut flow, &repos).await;
        worktree(&mut flow, &repos).await;
        sync(&mut flow, &repos).await;
        check_failed_push(&mut flow, &repos).await;
        sync_with_conflicts(&mut flow, &repos).await;
        push_all(&mut flow, &repos).await;
        smart_sync(&mut flow, &repos).await;
        fetch_all(&mut flow, &repos).await;
        auto_commit_all(&mut flow, &repos).await;
        discard(&mut flow, &repos).await;
        in_a_hurry(&mut flow, &repos).await;
        long_list(&mut flow, &repos.core_repo).await;
        from_outside(&mut flow, &repos.root).await;
        auto_fetch(&mut flow, &repos).await;
        pages(&mut flow, &repos).await;
        identity_warning(&mut flow, &repos).await;
        missing_upstream(&mut flow, &repos).await;
        manual_push(&mut flow, &repos).await;
        remotes(&mut flow, &repos).await;
        projects(&mut flow, &repos).await;
        sidebar_projects(&mut flow, &repos).await;
        dropping(&mut flow, &repos).await;
        switching_projects(&mut flow, &repos).await;
        rewrite(&mut flow, &repos).await;
        moving_merge(&mut flow, &repos).await;
        branching(&mut flow, &repos).await;
        checkout_commit(&mut flow, &repos.root).await;
        create_projects(&mut flow, &repos).await;
        workspaces(&mut flow, &repos).await;
        workspace_branches(&mut flow, &repos).await;
        workspace_sessions(&mut flow, &repos).await;
        all_changes(&mut flow, &repos).await;
        workspace_sync(&mut flow, &repos).await;
        daily_summary(&mut flow).await;
        agent_selection(&mut flow, &repos).await;
        settings(&mut flow).await;
        select_lines(&mut flow, &repos).await;
        end_to_end::run(&mut flow, &repos).await;
        expanded_tabs(&mut flow).await;
        overwrite_review(&mut flow, &repos).await;
        motion(&mut flow, &repos).await;
        // Terakhir, karena jendela lain bisa menutupi yang ini.
        outside(&mut flow, &repos).await;
        println!("Flows finished, {} failed.", flow.failures);
        process::exit(i32::from(flow.failures > 0));
    })
    .detach();
}

// Pusat kontrol repo, file, stage, Commit, Push dan indikator masalah dan Minimize.
pub(super) const CHANGE_ROW: usize = 1;
pub(super) const STAGE_FILE: usize = 2;
pub(super) const COMMIT_BUTTON: usize = 3;
pub(super) const RESOLVE_CONFLICT: usize = 7;
pub(super) const COMPARE_PUSH: usize = 8;
pub(super) const GIT_SETTINGS: usize = 9;
pub(super) const REVIEW_PUSH: usize = 10;
pub(super) const REVIEW_LOCAL: usize = 11;
pub(super) const OPEN_LINES: usize = 12;
pub(super) const FIRST_LINE: usize = 13;
pub(super) const APPLY_LINES: usize = 14;
pub(super) const OVERVIEW_FILE: usize = 15;
pub(super) const OVERVIEW_TOGGLE: usize = 16;
pub(super) const OTHER_TAB: usize = 17;
pub(super) const CLOSE_TAB: usize = 18;
pub(super) const INCOMING: usize = 19;
pub(super) const OUTGOING: usize = 20;
pub(super) const SWITCH_LOCAL: usize = 21;
pub(super) const SYNC: usize = 22;
pub(super) const DIAGNOSTICS: usize = 23;
pub(super) const FIRST_TAB: usize = 24;
pub(super) const STASH_LINES: usize = FIRST_TAB + Page::ALL.len();
pub(super) const CHECK_REMOTE: usize = STASH_LINES + 1;
pub(super) const HEALTH_CHECK: usize = CHECK_REMOTE + 1;
pub(super) const HEALTH_REVIEW: usize = HEALTH_CHECK + 1;
pub(super) const MORE_REPO: usize = HEALTH_REVIEW + 1;
pub(super) const COMMIT_TOOLS: usize = MORE_REPO + 1;
pub(super) const HISTORY_FILE: usize = COMMIT_TOOLS + 1;
const CONTROL_COUNT: usize = HISTORY_FILE + 1;
type Centers = [Option<(f32, f32)>; CONTROL_COUNT];

thread_local! {
    static EXPANDED_TABS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static OVERVIEW_REPO: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    static CENTERS: std::cell::RefCell<Option<Centers>> = const { std::cell::RefCell::new(None) };
}

// Hanya untuk pengujian tata letak. Tidak mengubah bahasa aplikasi.
pub(super) fn tab_title(page: Page, title: &'static str) -> &'static str {
    if !EXPANDED_TABS.get() {
        return title;
    }
    match page {
        Page::Changes => "Review all working tree changes",
        Page::History => "Repository commit history",
        Page::Branches => "Local and remote branches",
        Page::Stashes => "Saved changes and stashes",
        Page::Worktrees => "Linked worktrees · café 🚀",
        Page::Remotes => "Remote repository connections",
    }
}

async fn expanded_tabs(flow: &mut Flow<'_>) {
    let original = flow.with_window(|window, _| window.viewport_size());
    let previous = flow.with(|app, _, _| app.navigation.page());
    EXPANDED_TABS.set(true);
    flow.with_window(|window, _| window.resize(gpui_kit::size(px(800.), px(480.))));
    flow.pause(Duration::from_millis(350)).await;
    let mut first = None;
    let mut wrapped = false;
    for page in Page::ALL {
        let (x, y) = flow
            .control_center(FIRST_TAB + page as usize)
            .expect("visible tab");
        wrapped |= y > *first.get_or_insert(y);
        flow.left_click(x, y);
        flow.draw();
        let selected = flow.with(|app, _, _| app.navigation.page());
        flow.check(
            "expanded English tab selects its own page",
            selected == page,
            format_args!("{page:?} at {x},{y}"),
        );
    }
    flow.check(
        "expanded tabs wrap at narrow width",
        wrapped,
        "all tabs on one row",
    );
    EXPANDED_TABS.set(false);
    flow.with(|app, window, cx| {
        window.resize(original);
        app.show_page(previous, cx);
        cx.notify();
    });
    flow.pause(Duration::from_millis(350)).await;
}

pub(super) fn measure_overview<T: gpui_kit::ParentElement>(
    element: T,
    index: usize,
    repo: &Path,
) -> T {
    if OVERVIEW_REPO.with(|target| target.borrow().as_deref() == Some(repo)) {
        measure(element, index)
    } else {
        element
    }
}

pub(super) fn measure<T: gpui_kit::ParentElement>(element: T, index: usize) -> T {
    use gpui_kit::component::ElementExt as _;
    if !CENTERS.with(|c| c.borrow().is_some()) {
        return element;
    }
    element.on_prepaint(move |bounds, _, _| {
        let p = bounds.center();
        CENTERS.with(|c| {
            if let Some(points) = c.borrow_mut().as_mut() {
                points[index] = Some((p.x.into(), p.y.into()));
            }
        });
    })
}

// Hanya kejadian pertama. Fetch dan pembacaan ulang tidak mengubah waktu startup.
pub(crate) static MAIN_ENTERED: OnceLock<Instant> = OnceLock::new();
pub(crate) static GPUI_STARTED: OnceLock<Instant> = OnceLock::new();
pub(crate) static RUN_ENTERED: OnceLock<Instant> = OnceLock::new();
pub(crate) static KIT_READY: OnceLock<Instant> = OnceLock::new();
pub(crate) static OPEN_STARTED: OnceLock<Instant> = OnceLock::new();
pub(crate) static OPTIONS_READY: OnceLock<Instant> = OnceLock::new();
pub(crate) static WINDOW_CREATED: OnceLock<Instant> = OnceLock::new();
pub(super) static PROBE_STARTED: OnceLock<Instant> = OnceLock::new();
pub(super) static READ_STARTED: OnceLock<Instant> = OnceLock::new();
pub(super) static INSTALLED: OnceLock<Instant> = OnceLock::new();

/// Recorded on the UI thread only during the nine-second idle phase.
/// Duration measures Gitok::render, not a GPU presentation.
#[derive(serde::Serialize)]
pub(super) struct IdleTrace {
    #[serde(skip)]
    start: Instant,
    duration_us: u128,
    initially_active: bool,
    activation_us: Vec<(u128, bool)>,
    render_us: Vec<(u128, u128)>,
    power: [String; 2],
    thermal: [String; 2],
}

impl IdleTrace {
    pub(super) fn activation(&mut self, active: bool) {
        self.activation_us
            .push((self.start.elapsed().as_micros(), active));
    }

    pub(super) fn rendered(&mut self, started: Instant) {
        self.render_us.push((
            (started - self.start).as_micros(),
            started.elapsed().as_micros(),
        ));
    }
}

async fn idle_trace(flow: &mut Flow<'_>) -> IdleTrace {
    flow.with(|app, window, cx| {
        let power = format!("{:?}", cx.power_mode());
        let thermal = format!("{:?}", cx.thermal_state());
        // One shared wall-clock anchor, then monotonic offsets in each process.
        let epoch_us = std::time::SystemTime::UNIX_EPOCH
            .elapsed()
            .unwrap()
            .as_micros();
        app.idle_trace = Some(IdleTrace {
            start: Instant::now(),
            duration_us: 0,
            initially_active: window.is_window_active(),
            activation_us: Vec::new(),
            render_us: Vec::new(),
            power: [power, String::new()],
            thermal: [thermal, String::new()],
        });
        println!("GITOK_IDLE {} {epoch_us}", process::id());
    });
    flow.pause(Duration::from_secs(9)).await;
    flow.with(|app, _, cx| {
        let mut trace = app.idle_trace.take().unwrap();
        trace.duration_us = trace.start.elapsed().as_micros();
        trace.power[1] = format!("{:?}", cx.power_mode());
        trace.thermal[1] = format!("{:?}", cx.thermal_state());
        trace
    })
}

async fn benchmark(flow: &mut Flow<'_>, repos: &Repos) {
    let idle = Instant::now();
    flow.draw();
    let drawn = Instant::now();
    let ready = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap();
    let launch: u128 = env::var("GITOK_LAUNCH_US").unwrap().parse().unwrap();
    let startup = ready.as_micros().checked_sub(launch).unwrap();
    // Hanya peluncuran lintas proses yang perlu jam dinding.
    let window = *WINDOW_CREATED.get().expect("window created");
    let probe = *PROBE_STARTED.get().expect("Git probe started");
    let read = *READ_STARTED.get().expect("project read started");
    let installed = *INSTALLED.get().expect("workspace installed");
    let offset = |event: Instant| startup.checked_sub((drawn - event).as_micros()).unwrap();
    let main = offset(*MAIN_ENTERED.get().unwrap());
    let gpui = offset(*GPUI_STARTED.get().unwrap());
    let run = offset(*RUN_ENTERED.get().unwrap());
    let kit = offset(*KIT_READY.get().unwrap());
    let open = offset(*OPEN_STARTED.get().unwrap());
    let options = offset(*OPTIONS_READY.get().unwrap());
    let window_stages = serde_json::json!({
        "options": options - open,
        "open_to_callback": offset(window) - options,
    });
    let launch_stages = serde_json::json!({
        "launch_to_main": main,
        "prepare": gpui - main,
        "gpui_run": run - gpui,
        "kit_init": kit - run,
        "theme_and_shortcuts": open - kit,
        "open_window": offset(window) - open,
    });
    let stages = serde_json::json!({
        "launch_to_window": offset(window),
        "window_to_probe": offset(probe) - offset(window),
        "git_probe": offset(read) - offset(probe),
        "project_read_and_install": offset(installed) - offset(read),
        "wait_for_idle": offset(idle) - offset(installed),
        "explicit_draw": startup - offset(idle),
    });
    if let Ok(mode) = env::var("GITOK_BENCHMARK_GIT") {
        let expected = PathBuf::from(env::var_os("GITOK_EXPECTED_GIT").unwrap());
        let verified = flow
            .with(|app, _, _| app.git_check.verified.clone())
            .unwrap();
        if verified.path.canonicalize().unwrap() != expected.canonicalize().unwrap() {
            check::fail("unexpected Git executable during startup");
        }
        for repo in [&repos.root, &repos.auth, &repos.core_repo] {
            flow.status(repo);
        }
        println!(
            "GITOK_RESULT {}",
            serde_json::json!({
                "mode": mode, "version": env!("CARGO_PKG_VERSION"), "git": verified.version,
                "startup_us": startup, "startup_stages_us": stages, "launch_stages_us": launch_stages, "window_stages_us": window_stages,
            })
        );
        return;
    }
    let size = flow.with_window(|window, _| window.viewport_size());
    let mut input = Vec::new();
    let mut cached = Vec::new();
    for _ in 0..5 {
        flow.draw();
        let start = Instant::now();
        flow.dispatch_key(shortcuts::PALETTE);
        flow.draw();
        input.push(start.elapsed().as_micros());
        if !flow.palette_state().0 {
            check::fail("palette did not receive focus");
        }
        flow.press("escape");
        flow.pause(Duration::from_millis(350)).await;
        flow.draw();
        if flow.palette_state().0 {
            check::fail("palette still focused");
        }
    }
    for path in [&repos.auth, &repos.root] {
        flow.select(path);
        flow.idle().await;
        flow.draw();
    }
    for path in [&repos.auth, &repos.root].into_iter().cycle().take(10) {
        let start = Instant::now();
        flow.select(path);
        flow.draw();
        cached.push(start.elapsed().as_micros());
        if !flow.with(|app, _, _| app.navigation.repo() == Some(path)) {
            check::fail("repository switch failed");
        }
        flow.status(path);
        flow.idle().await;
    }
    flow.with(|_, _, cx| set_reduce_motion_preference(ReduceMotionPreference::Allow, cx));
    let (_, frames) = flow
        .drawn_while_fetching(repos, Duration::from_secs(1))
        .await;
    flow.pause(Duration::from_secs(2)).await;
    let idle_events = idle_trace(flow).await;
    let fixture = [&repos.root, &repos.auth, &repos.core_repo].map(|path| {
        serde_json::json!({
            "repo": path.file_name().unwrap().to_string_lossy(),
            "tracked_entries": git(path, &["ls-files", "-z"]).split_terminator('\0').count(),
            "commits": git(path, &["rev-list", "--count", "HEAD"]).parse::<usize>().unwrap(),
        })
    });
    println!(
        "GITOK_RESULT {}",
        serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"), "viewport": format!("{size:?}"),
            "fixture": fixture, "startup_us": startup, "startup_stages_us": stages,
            "launch_stages_us": launch_stages, "window_stages_us": window_stages, "palette_us": input,
            "cached_switch_us": cached, "fetch_draws_1s": frames, "idle_draws_9s": idle_events.render_us.len(),
            "idle_events": idle_events,
        })
    );
}

async fn measure_path(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = &repos.root;
    let remote = repos.beside("app.git");
    for (w, h) in [(800., 480.), (1440., 900.)] {
        fs::write(repo.join("measure.txt"), format!("width {w}\n")).unwrap();
        flow.reload().await;
        flow.select(&repos.auth);
        flow.with_window(|window, _| window.resize(gpui_kit::size(px(w), px(h))));
        flow.pause(Duration::from_millis(350)).await;
        let before = head(repo);
        let mut points = [None; 5];
        for (ix, slot) in points.iter_mut().enumerate() {
            if ix == COMMIT_BUTTON {
                flow.write(repo, "Measure commit");
            }
            CENTERS.with(|c| *c.borrow_mut() = Some([None; CONTROL_COUNT]));
            flow.draw();
            *slot = CENTERS.with(|c| c.borrow_mut().take().unwrap()[ix]);
            let Some((x, y)) = *slot else { break };
            flow.left_click(x, y);
            flow.idle().await;
            flow.pause(Duration::from_millis(300)).await;
            let ok = match ix {
                0 => flow.with(|app, _, _| app.navigation.repo() == Some(repo)),
                1 => flow.with(|app, _, _| {
                    app.navigation
                        .tab()
                        .file
                        .as_ref()
                        .is_some_and(|file| file.change.path == Path::new("measure.txt"))
                }),
                2 => flow
                    .status(repo)
                    .staged
                    .iter()
                    .any(|c| c.path == Path::new("measure.txt")),
                3 => head(repo) != before && head(&remote) == before,
                _ => head(repo) != before && head(&remote) == head(repo),
            };
            flow.check(
                "pointer click reaches its target",
                ok,
                format_args!("step {}, ({x}, {y})", ix + 1),
            );
            if !ok {
                break;
            }
        }
        let size = flow.with_window(|window, _| window.viewport_size());
        let path = points.iter().flatten().copied().collect::<Vec<_>>();
        let legs = path
            .windows(2)
            .map(|p| (p[0].0 - p[1].0).hypot(p[0].1 - p[1].1))
            .collect::<Vec<_>>();
        println!(
            "Pointer {size:?} {points:?}, segments {legs:?}, total {:.0} px",
            legs.iter().sum::<f32>()
        );
        flow.check(
            "five targets are visible",
            path.len() == 5
                && path.iter().all(|(x, y)| {
                    *x > 0. && *y > 0. && px(*x) < size.width && px(*y) < size.height
                }),
            path.len(),
        );
        flow.check(
            "Commit and Push are adjacent",
            legs.get(3).is_some_and(|d| *d < 160.),
            format_args!("{legs:?}"),
        );
        flow.with(|app, _, cx| app.close_file(cx));
    }
}

struct Repos {
    root: PathBuf,
    auth: PathBuf,
    core_repo: PathBuf,
}

impl Repos {
    /// Remote dan klon milik orang lain ada di sebelah proyeknya.
    fn beside(&self, name: &str) -> PathBuf {
        self.root.with_file_name(name)
    }
}

/// Jalankan di repo sementara agar kedua versi PNG berbeda dari HEAD.
async fn appearance(flow: &mut Flow<'_>, repos: &Repos) {
    flow.with(|this, _, cx| this.open_settings(cx));
    for (theme, font, dark, size) in [
        (Scheme::Paper, FontSize::Default, false, 14.),
        (Scheme::Light, FontSize::Small, false, 12.),
        (Scheme::Midnight, FontSize::Large, true, 16.),
        (Scheme::Dark, FontSize::Large, true, 16.),
    ] {
        let choice = Appearance { theme, font };
        flow.with(|this, window, cx| this.choose_appearance(choice, window, cx));
        flow.draw();
        let actual = flow.with(|_, window, cx| (cx.theme().is_dark(), window.rem_size()));
        let background = flow.with(|_, _, cx| cx.theme().background);
        let expected = match theme {
            Scheme::Paper => 0xfffaf0,
            Scheme::Midnight => 0x0c1222,
            Scheme::Light => 0xfbfbfc,
            Scheme::Dark => 0x141518,
            Scheme::System => unreachable!(),
        };
        let saved = Settings::load(folders::settings()).0.appearance();
        flow.check(
            "theme and font size apply immediately and persist",
            actual == (dark, px(size))
                && saved == choice
                && background == gpui_kit::rgb(expected).into(),
            format_args!("{actual:?}, {saved:?}"),
        );
    }
    flow.with(|this, window, cx| {
        this.choose_appearance(Appearance::default(), window, cx);
        this.close_settings(cx);
    });

    let name = "preview.png";
    let path = repos.root.join(name);
    let save = |width| {
        image::RgbaImage::from_pixel(width, 4, image::Rgba([25, 120, 229, 255]))
            .save(&path)
            .unwrap()
    };
    save(8);
    git(&repos.root, &["add", "--", name]);
    save(12);
    flow.reload().await;
    flow.open_file(Path::new(name));
    flow.until("the image comparison", |this| {
        this.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|file| file.has_images())
    })
    .await;
    flow.draw();
    let widths = flow.with(|this, _, cx| {
        let file = this.navigation.tab().file.as_ref()?;
        file.parts.is_empty().then(|| file.image_widths(cx))?
    });
    flow.check(
        "PNG compares index and worktree without hunk actions",
        widths == Some([Some(8), Some(12)]),
        format_args!("{widths:?}"),
    );

    flow.with(|this, window, cx| {
        this.panes
            .update(cx, |state, cx| state.resize_panel(0, px(225.), window, cx));
    });
    flow.draw();
    flow.with(|this, window, cx| {
        this.file_panels
            .update(cx, |state, cx| state.resize_panel(0, px(265.), window, cx));
    });
    let saved = Settings::load(folders::settings()).0;
    let sizes = (saved.width(Panel::Sidebar), saved.width(Panel::Files));
    flow.check(
        "both panel widths persist after resizing",
        sizes == (225., 265.),
        format_args!("{sizes:?}"),
    );

    flow.with(|this, _, cx| this.close_file(cx));
    git(&repos.root, &["restore", "--staged", "--", name]);
    fs::remove_file(path).unwrap();
    flow.reload().await;
}

/// Tombol panah, Enter dan Esc dikirim melalui jendela, seperti di daftar lain.
async fn palette(flow: &mut Flow<'_>, repos: &Repos) {
    let root = &repos.root;
    flow.write(root, "unchanged message");
    flow.with(|this, window, cx| {
        let draft = this.draft(root, window, cx);
        draft.focus_handle(cx).focus(window, cx);
    });
    flow.press(shortcuts::PALETTE);
    flow.query("Commit");
    let (focused, matched, selected) = flow.palette_state();
    flow.press("enter");
    flow.press("escape");
    let cleared = flow.palette_state().1 > 1;
    flow.press("escape");
    flow.draw();
    flow.pause(Duration::from_millis(350)).await;
    flow.draw();
    let restored = flow.with(|this, window, cx| {
        this.draft(root, window, cx)
            .focus_handle(cx)
            .is_focused(window)
    });
    let draft = flow.message(root);
    flow.check(
        "the command palette skips disabled actions and returns focus to the draft",
        focused && matched == 1 && !selected && cleared && restored && draft == "unchanged message",
        format_args!("focus {focused} matches {matched} selected {selected} cleared {cleared} restored {restored} draft {draft}"),
    );

    flow.press(shortcuts::PALETTE);
    flow.query("Show Branches");
    flow.press("enter");
    flow.draw();
    let shown = flow.with(|this, _, _| this.navigation.page() == Page::Branches);
    flow.check(
        "a palette command opens its tab",
        shown,
        "Branches did not open",
    );
    flow.pause(Duration::from_millis(300)).await;
    flow.press(shortcuts::PALETTE);
    flow.query("Find files");
    flow.press("enter");
    flow.query("LONG");
    let file = flow.palette_state();
    flow.press("enter");
    let opened = flow.with(|this, _, _| {
        this.navigation.page() == Page::Changes
            && this.navigation.tab().file.as_ref().is_some_and(|file| {
                file.change.path == Path::new("long.txt")
                    && file.source == Source::Area(Area::Unstaged)
            })
    });
    flow.check(
        "file search opens the matching diff",
        opened && file == (true, 1, true),
        format_args!("{file:?} open {opened}"),
    );
    flow.pause(Duration::from_millis(300)).await;

    flow.press(shortcuts::PALETTE);
    flow.query("Find commits");
    flow.press("enter");
    flow.query("Add");
    flow.query("initial app");
    let start = Instant::now();
    while flow.palette_state().1 != 1 && start.elapsed() < Duration::from_secs(5) {
        flow.pause(PAUSE).await;
    }
    flow.press("enter");
    let found = flow.with(|this, _, _| {
        this.navigation
            .tab()
            .commit
            .as_ref()
            .map(|opened| opened.commit.subject.clone())
    });
    flow.check(
        "commit search only opens the latest match",
        found.as_deref() == Some("Initial app"),
        format_args!("{found:?}"),
    );
    flow.with(|this, window, cx| {
        this.show_page(Page::Changes, cx);
        this.close_file(cx);
        this.focus.focus(window, cx);
    });
    flow.pause(Duration::from_millis(300)).await;
    flow.press(shortcuts::PALETTE);
    flow.query("Stage all");
    flow.press("enter");
    flow.idle().await;
    let staged = flow.status(root).staged.len();
    flow.pause(Duration::from_millis(300)).await;
    flow.press(shortcuts::PALETTE);
    flow.query("Unstage all");
    flow.press("enter");
    flow.idle().await;
    let left = flow.status(root).staged.len();
    flow.check(
        "palette actions use the repository queue",
        staged == 1 && left == 0,
        format_args!("{staged} staged, {left} left"),
    );
    flow.write(root, "");
    flow.pause(Duration::from_millis(300)).await;
}

async fn advanced_search(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("advanced-search");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "a", "base");
    git(&repo, &["switch", "-c", "topic"]);
    fs::write(repo.join("a"), "other").unwrap();
    fs::write(repo.join("match file"), "needle42\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-m", "Update"]);
    git(&repo, &["switch", "main"]);
    flow.open_project(&repo).await;
    flow.press(shortcuts::PALETTE);
    flow.query("Find commits");
    flow.press("enter");
    flow.query(r#"branch:topic path:"match file" -Gneedle[0-9]+"#);
    let start = Instant::now();
    while flow.palette_state().1 != 1 && start.elapsed() < Duration::from_secs(6) {
        flow.pause(PAUSE).await;
    }
    flow.press("enter");
    let start = Instant::now();
    let opened = loop {
        let found = flow.with(|app, _, _| {
            app.navigation
                .tab()
                .file
                .as_ref()
                .map(|f| f.change.path.clone())
        });
        if found.is_some() || start.elapsed() > Duration::from_secs(6) {
            break found;
        }
        flow.pause(PAUSE).await;
    };
    flow.check(
        "advanced search opens the matching diff without switching branch",
        opened.as_deref() == Some(Path::new("match file"))
            && git(&repo, &["branch", "--show-current"]) == "main",
        format_args!("{opened:?}"),
    );
    flow.open_project(&repos.root).await;
}

async fn select_lines(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("line-selection");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "lines.txt", "start\nend\n");
    let edited = "start\nfirst\nsecond\nthird\nend\n";
    fs::write(repo.join("lines.txt"), edited).unwrap();
    flow.open_project(&repo).await;
    for area in [Area::Unstaged, Area::Staged] {
        let status = flow.status(&repo);
        let change = if area == Area::Staged {
            status.staged.first()
        } else {
            status.unstaged.first()
        };
        let change = change.cloned().expect("change for line selection");
        flow.with(|this, _, cx| this.open_file(Source::Area(area), change, cx));
        flow.until("line selection hunk", |this| {
            this.navigation
                .tab()
                .file
                .as_ref()
                .is_some_and(|f| f.parts.len() == 1)
        })
        .await;
        flow.click_lines().await;
        if area == Area::Unstaged {
            flow.stage_first_and_third();
        } else {
            flow.click_control(FIRST_LINE);
            flow.click_control(APPLY_LINES);
        }
        flow.pause(PAUSE).await;
        flow.idle().await;
        flow.wait_for_lines_to_close().await;
        let index = git(&repo, &["show", ":lines.txt"]);
        let expected = if area == Area::Unstaged {
            "start\nfirst\nthird\nend"
        } else {
            "start\nthird\nend"
        };
        flow.check(
            if area == Area::Unstaged {
                "keyboard stages two nonadjacent lines without touching the worktree"
            } else {
                "mouse unstages one line without touching the worktree"
            },
            index == expected && fs::read_to_string(repo.join("lines.txt")).unwrap() == edited,
            format_args!("index {index:?}"),
        );
        if index != expected {
            flow.press("escape");
            break;
        }
        flow.with(|this, _, cx| this.close_file(cx));
    }
    let change = flow.status(&repo).unstaged[0].clone();
    flow.with(|app, _, cx| app.open_file(Source::Area(Area::Unstaged), change, cx));
    flow.until("remaining lines", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| !f.parts.is_empty())
    })
    .await;
    flow.click_lines().await;
    flow.click_control(FIRST_LINE);
    flow.click_control(STASH_LINES);
    flow.pause(PAUSE).await;
    flow.click_control(STASH_LINES);
    flow.pause(PAUSE).await;
    flow.idle().await;
    let contents = fs::read_to_string(repo.join("lines.txt")).unwrap();
    let index = git(&repo, &["show", ":lines.txt"]);
    let count = gitok_core::stashes(&repo).unwrap().len();
    let problem = flow.error();
    flow.check(
        "stash selected line keeps the other edits and original staging",
        contents == "start\nsecond\nthird\nend\n" && index == "start\nthird\nend" && count == 1,
        format_args!("{contents:?}, index {index:?}, stashes {count} {problem}"),
    );
    flow.open_project(&repos.root).await;
}

/// Stage satu bagian dari sebuah file, lalu commit.
async fn part_of_a_file(flow: &mut Flow<'_>, repos: &Repos) {
    let file = Path::new("long.txt");
    for keyboard in [true, false] {
        flow.draw();
        let position = flow.with(|this, window, cx| {
            let rows = this.shown_rows().unwrap();
            let ix = rows.iter().position(|row| {
                matches!(row, super::changes::Row::File { change, .. } if change.path == file)
            }).unwrap();
            let place = &this.navigation.tab().changes_place;
            if keyboard {
                place.rows.of(ix, cx).focus(window, cx);
            } else {
                this.focus.focus(window, cx);
            }
            let scroll = place.scroll.0.borrow();
            let bounds = scroll.base_handle.bounds();
            point(
                bounds.center().x,
                bounds.origin.y + scroll.base_handle.offset().y + px((ix as f32 + 0.5) * ROW),
            )
        });
        if keyboard {
            flow.press("shift-f10");
        } else {
            flow.draw();
            flow.send(PlatformInput::MouseDown(gpui_kit::MouseDownEvent {
                button: MouseButton::Right,
                position,
                click_count: 1,
                ..Default::default()
            }));
            flow.send(PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Right,
                position,
                click_count: 1,
                ..Default::default()
            }));
        }
        flow.pause(PAUSE).await;
        flow.press("down");
        flow.press("enter");
        flow.pause(PAUSE).await;
        let opened = flow.with(|this, _, _| {
            this.navigation
                .tab()
                .file
                .as_ref()
                .is_some_and(|f| f.change.path == file)
        });
        let name = if keyboard {
            "Shift+F10 opens the diff for the focused file"
        } else {
            "right-click opens the same file diff"
        };
        flow.check(
            name,
            opened,
            format_args!("wrong menu target at {position:?}"),
        );
        if !opened {
            flow.press("escape");
            flow.open_file(file);
        }
        if keyboard {
            flow.with(|this, _, cx| this.close_file(cx));
            flow.pause(PAUSE).await;
        }
    }
    flow.until("both parts of the file", |this| {
        let opened = this.navigation.tab().file.as_ref();
        opened.is_some_and(|opened| opened.parts.len() == 2)
    })
    .await;
    flow.draw();
    flow.with(|this, _, cx| this.set_diff_mode(DiffMode::Split, cx));
    flow.draw();
    let split = flow.with(|this, _, cx| this.navigation.tab().file.as_ref().unwrap().mode(cx));
    flow.check(
        "side-by-side diff is saved",
        split == DiffMode::Split && Settings::load(folders::settings()).0.split_diff(),
        format_args!("{split:?}"),
    );
    flow.with(|this, window, cx| {
        let opened = this.navigation.tab().file.as_ref();
        let first = opened.map(|opened| opened.toggles.of(0, cx));
        first.expect("hunk button").focus(window, cx);
    });
    flow.press("enter");
    let is_waiting = flow.with(|this, _, _| {
        let opened = this.navigation.tab().file.as_ref();
        opened.is_some_and(|opened| opened.parts[0].is_busy)
    });
    flow.idle().await;
    flow.until("the part that is left", |this| {
        let opened = this.navigation.tab().file.as_ref();
        opened.is_some_and(|opened| opened.parts.len() == 1)
    })
    .await;
    flow.draw();
    let focused = flow.with(|this, window, _| {
        let opened = this.navigation.tab().file.as_ref();
        opened.and_then(|opened| opened.toggles.focused(window))
    });
    flow.check(
        "staging a part with the keyboard moves on to the next part",
        is_waiting && focused == Some(0),
        format_args!("waiting: {is_waiting}, focused: {focused:?}"),
    );
    let status = flow.status(&repos.root);
    let has = |changes: &[Change]| changes.iter().any(|change| change.path == file);
    flow.check(
        "a staged part leaves the rest unstaged",
        has(&status.staged) && has(&status.unstaged),
        format_args!("{status:?}"),
    );
    flow.with(|this, _, cx| this.set_diff_mode(DiffMode::Unified, cx));
    flow.draw();
    let unified = flow.with(|this, _, cx| this.navigation.tab().file.as_ref().unwrap().mode(cx));
    flow.check(
        "unified diff is restored",
        unified == DiffMode::Unified && !Settings::load(folders::settings()).0.split_diff(),
        format_args!("{unified:?}"),
    );
    flow.write(&repos.root, "Edit the first hunk");
    flow.commit().await;
    let committed = git(&repos.root, &["show", "HEAD:long.txt"]);
    let left = fs::read_to_string(repos.root.join(file)).unwrap_or_default();
    let subject = git(&repos.root, &["log", "-1", "--format=%s"]);
    flow.check(
        "only the staged part is committed",
        subject == "Edit the first hunk"
            && committed.contains("edited start")
            && !committed.contains("edited end")
            && left.contains("edited end"),
        format_args!("{subject:?}: {committed:?}"),
    );
    let (message, error) = (flow.message(&repos.root), flow.error());
    flow.check(
        "the message is cleared after its commit",
        message.is_empty() && error.is_empty(),
        format_args!("{message:?}, error {error:?}"),
    );
}

/// Tombol panah ditekan lebih cepat daripada git membaca diff-nya.
async fn arrows(flow: &mut Flow<'_>, repos: &Repos) {
    let core_repo = &repos.core_repo;
    let names = ["b1.txt", "b2.txt", "b3.txt", "b4.txt"];
    for name in names {
        fs::write(core_repo.join(name), format!("content {name}\n")).expect("test file");
    }
    flow.select(core_repo);
    flow.reload().await;
    flow.slow_down(&["core", " diff "]);
    for _ in names {
        flow.press("down");
    }
    flow.press("up");
    let opened = |this: &mut Gitok, cx: &mut Context<Gitok>| {
        let opened = this.navigation.tab().file.as_ref()?;
        Some((opened.change.path.clone(), opened.shown_path(cx)))
    };
    flow.slow_started().await;
    let before = flow.with(|this, _, cx| opened(this, cx));
    flow.slow_finished().await;
    let after = flow.with(|this, _, cx| opened(this, cx));
    let is_third = |found: &Option<(PathBuf, _)>| {
        let path = found.as_ref().map(|(path, _)| path.as_path());
        path == Some(Path::new("b3.txt"))
    };
    let shown = |found: Option<(PathBuf, Option<_>)>| found.and_then(|(_, shown)| shown);
    flow.check(
        "arrow keys open the last file, and never show another one in it",
        is_third(&before)
            && is_third(&after)
            && shown(before.clone()).is_none()
            && shown(after.clone()).is_some_and(|path: gpui_kit::SharedString| path == "b3.txt"),
        format_args!("{before:?} → {after:?}"),
    );
    for name in names {
        fs::remove_file(core_repo.join(name)).expect("test file");
    }
    flow.select(&repos.root);
    flow.reload().await;
}

/// Yang selesai dibaca setelah pengguna berpindah tidak boleh muncul.
async fn late_results(flow: &mut Flow<'_>, repos: &Repos) {
    flow.slow_down(&["project ", " log "]);
    let instant = flow.with(|this, _, cx| {
        this.show_page(Page::History, cx);
        this.navigation.tab().pending.visible()
    });
    flow.slow_started().await;
    flow.pause(super::queue::QUIET + PAUSE).await;
    flow.draw();
    let delayed = flow.with(|this, _, _| this.navigation.tab().pending.visible());
    let before = flow.listing();
    flow.select(&repos.auth);
    flow.listed().await;
    let shown = flow.listing();
    flow.slow_finished().await;
    let after = flow.listing();
    flow.check(
        "a late history does not replace another repository",
        before == "unread" && shown.contains("Initial auth") && shown == after,
        format_args!("{before} → {shown} → {after}"),
    );

    flow.slow_down_by(Duration::from_millis(900), &[" log "]);
    flow.with(|this, _, cx| this.load_listing(cx));
    flow.slow_started().await;
    flow.pause(super::queue::QUIET + PAUSE).await;
    flow.draw();
    let refreshing = flow.with(|this, _, _| this.navigation.tab().pending.visible());
    let retained = flow.listing() == shown;
    flow.slow_finished().await;
    flow.check(
        "only slow initial reads show a skeleton and refresh keeps the old list",
        !instant && delayed && !refreshing && retained,
        format_args!(
            "instant {instant}, delayed {delayed}, refreshing {refreshing}, retained {retained}"
        ),
    );

    flow.slow_down(&["project ", " log "]);
    flow.select(&repos.root);
    flow.slow_started().await;
    flow.with(|this, _, cx| this.show_page(Page::Branches, cx));
    flow.listed().await;
    let shown = flow.listing();
    flow.slow_finished().await;
    let after = flow.listing();
    flow.check(
        "a late history does not replace another tab",
        shown.starts_with("branches: ") && shown == after,
        format_args!("{shown} → {after}"),
    );

    flow.with(|this, _, cx| this.show_page(Page::Changes, cx));
    flow.slow_down(&["project ", " diff "]);
    flow.open_file(Path::new("long.txt"));
    flow.slow_started().await;
    let is_open = |this: &mut Gitok| this.navigation.tab().file.is_some();
    let before = flow.with(|this, _, _| is_open(this));
    flow.select(&repos.auth);
    flow.slow_finished().await;
    let after = flow.with(|this, _, _| is_open(this));
    flow.check(
        "a late diff does not open in another repository",
        before && !after,
        format_args!("open: {before} → {after}"),
    );

    flow.with(|this, _, cx| this.show_page(Page::Worktrees, cx));
    flow.slow_down(&["rev-parse"]);
    let other = repos.core_repo.clone();
    flow.with(|this, window, cx| this.open_worktree(other, window, cx));
    flow.slow_started().await;
    flow.with(|this, _, cx| this.show_page(Page::Changes, cx));
    flow.slow_finished().await;
    let shown = flow.with(|this, _, _| this.navigation.repo().cloned());
    flow.check(
        "a worktree left behind is not opened",
        shown.as_ref() == Some(&repos.auth),
        format_args!("{shown:?}"),
    );
}

async fn drafts(flow: &mut Flow<'_>, repos: &Repos) {
    flow.write(&repos.root, "parent message");
    flow.write(&repos.auth, "auth message");
    for repo in [&repos.root, &repos.core_repo, &repos.auth, &repos.root] {
        flow.select(repo);
        flow.pause(PAUSE).await;
    }
    let all = [&repos.root, &repos.auth, &repos.core_repo].map(|repo| flow.message(repo));
    flow.check(
        "every repository keeps its own message",
        all == ["parent message", "auth message", ""],
        format_args!("{all:?}"),
    );
}

/// Pintasan keyboard bisa ditekan walau tombolnya redup.
async fn refusals(flow: &mut Flow<'_>, repos: &Repos) {
    flow.with(|this, window, cx| this.commit(window, cx));
    let error = flow.error();
    flow.check(
        "a commit without staged changes is explained",
        error == "Stage a change first.",
        &error,
    );

    flow.with(|this, _, cx| this.show_page(Page::Branches, cx));
    flow.listed().await;
    flow.with(|this, window, cx| {
        this.branch_name
            .update(cx, |input, cx| input.set_value("main", window, cx));
        this.create_branch(window, cx);
    });
    let error = flow.error();
    flow.check(
        "an existing branch is explained",
        error.starts_with("This branch already exists"),
        &error,
    );
    flow.with(|this, window, cx| {
        this.clear_names(window, cx);
        this.show_page(Page::Changes, cx);
    });
    flow.select(&repos.root);
}

/// Pesan yang sudah ditulis tidak boleh hilang bila commit-nya tidak jadi.
async fn failed_commits(flow: &mut Flow<'_>, repos: &Repos) {
    let root = &repos.root;
    let before = head(root);
    hook(
        root,
        "pre-commit",
        "echo rejected by hook >&2; echo GH_TOKEN=ghp_dummy_value >&2; exit 1",
    );
    flow.stage(root).await;
    flow.commit().await;
    let (message, error) = (flow.message(root), flow.error());
    flow.check(
        "a refused commit keeps its message",
        message == "parent message" && error.contains("rejected by hook") && head(root) == before,
        format_args!("{message:?}, error {error:?}"),
    );

    let safe = flow.with(|app, window, cx| {
        let Some(notice::Notice {
            kind:
                notice::Kind::Operation {
                    step: "commit",
                    expanded,
                    ..
                },
            ..
        }) = &mut app.notice
        else {
            return false;
        };
        *expanded = true;
        let rendered = !app.render_notices(cx).is_empty();
        app.refresh(window, cx);
        rendered
    });
    flow.idle().await;
    flow.check(
        "commit details hide hook tokens and Check again only reads",
        safe && !error.contains("dummy_value")
            && error.contains("[hidden]")
            && head(root) == before,
        format_args!("details available: {safe}"),
    );
    if gitok_core::CAN_CANCEL_COMMIT {
        hook(root, "pre-commit", "sleep 30");
        flow.with(|this, window, cx| this.commit(window, cx));
        flow.pause(Duration::from_secs(1)).await;
        flow.with(|this, _, _| this.operations.cancel(root));
        flow.idle().await;
        let (message, staged) = (flow.message(root), flow.status(root).staged.len());
        flow.check(
            "a cancelled commit keeps its message",
            message == "parent message" && staged > 0 && head(root) == before,
            format_args!("{message:?}, {staged} staged"),
        );
    } else {
        println!("skipped  a cancelled commit keeps its message (not offered here)");
    }

    // Berpindah dan menulis lagi selagi commit-nya berjalan.
    hook(root, "pre-commit", "sleep 1");
    flow.with(|this, window, cx| this.commit(window, cx));
    flow.write(root, "next message");
    flow.select(&repos.auth);
    flow.idle().await;
    let (next, other) = (flow.message(root), flow.message(&repos.auth));
    flow.check(
        "a commit leaves newer and other messages alone",
        next == "next message" && other == "auth message" && head(root) != before,
        format_args!("{next:?}, {other:?}"),
    );
    hook(root, "pre-commit", "exit 0");
    flow.write(root, "");
    flow.write(&repos.auth, "");
}

/// Git yang terhenti meninggalkan kunci; setelah dihapus, semuanya bisa lagi.
async fn locked(flow: &mut Flow<'_>, repos: &Repos) {
    let core_repo = &repos.core_repo;
    flow.select(core_repo);
    fs::write(core_repo.join("a.txt"), "one\ntwo\nthree\nfour\n").expect("test file");
    flow.reload().await;
    let lock = git_dir(core_repo).join("index.lock");
    fs::write(&lock, "").expect("test lock");
    flow.stage(core_repo).await;
    let (error, staged) = (flow.error(), flow.status(core_repo).staged.len());
    let is_reported = error.contains("index.lock") && staged == 0;
    let auth = &repos.auth;
    let other_lock = git_dir(auth).join("index.lock");
    let edit = auth.join("locked-test.txt");
    fs::write(&edit, "keep this change").unwrap();
    flow.select(auth);
    flow.reload().await;
    flow.write(auth, "Draft with a locked index");
    fs::write(&other_lock, "").unwrap();
    flow.stage(auth).await;
    let appearance = flow.with(|app, _, _| app.settings.appearance());
    for theme in [Scheme::Light, Scheme::Dark] {
        flow.with(|app, window, cx| {
            app.choose_appearance(
                Appearance {
                    theme,
                    ..appearance
                },
                window,
                cx,
            );
            app.select(core_repo.clone(), window, cx);
            app.show_page(Page::History, cx);
            app.clear_news();
        });
        CENTERS.with(|c| *c.borrow_mut() = Some([None; CONTROL_COUNT]));
        flow.draw();
        let point = CENTERS.with(|c| c.borrow_mut().take().unwrap()[5]);
        if let Some((x, y)) = point {
            flow.left_click(x, y);
        }
        flow.draw();
        let mouse = flow.error().contains("index.lock");
        flow.with(|app, window, cx| {
            app.clear_news();
            let ix = app.sidebar_index(core_repo, cx).unwrap();
            app.repositories_place.rows.of(ix, cx).focus(window, cx);
        });
        flow.press("tab");
        let trigger = flow.with(|_, window, cx| window.focused(cx));
        flow.press("enter");
        let keyboard = flow.error().contains("index.lock");
        CENTERS.with(|c| *c.borrow_mut() = Some([None; CONTROL_COUNT]));
        flow.draw();
        let minimize = CENTERS.with(|c| c.borrow_mut().take().unwrap()[6]);
        if let Some((x, y)) = minimize {
            flow.left_click(x, y);
        }
        flow.draw();
        let refocused = flow.with(|app, window, _| {
            app.notice.is_none() && trigger.is_some_and(|handle| handle.is_focused(window))
        });
        flow.check(
            "Minimize returns keyboard focus to the repository indicator",
            refocused,
            format_args!("{theme:?}, minimize {minimize:?}"),
        );
        flow.check(
            "mouse and keyboard reopen a minimized repository problem",
            mouse && keyboard,
            format_args!("{theme:?}, point {point:?}, mouse {mouse}, keyboard {keyboard}"),
        );
    }
    let restored = flow.with(|app, window, cx| {
        app.choose_appearance(appearance, window, cx);
        app.navigation.repo() == Some(core_repo) && app.project.problems.for_repo(auth).count() == 1
    });
    flow.select(auth);
    flow.with(|app, _, cx| app.show_page(Page::Changes, cx));
    let old = std::time::SystemTime::now() - Duration::from_secs(30);
    fs::File::options()
        .write(true)
        .open(&other_lock)
        .unwrap()
        .set_modified(old)
        .unwrap();
    flow.reload().await;
    flow.open_file(Path::new("locked-test.txt"));
    flow.draw();
    let blocked = flow.with(|app, _, _| {
        app.refusal(auth, super::queue::Kind::Edit)
            .is_some_and(|why| why.contains("index lock"))
    });
    flow.with(|app, window, cx| {
        app.draft(auth, window, cx)
            .focus_handle(cx)
            .focus(window, cx);
    });
    fs::remove_file(&lock).expect("test lock");
    flow.reload().await;
    let independent = flow.with(|app, window, cx| {
        app.project.problems.for_repo(core_repo).next().is_none()
            && app.project.problems.for_repo(auth).count() == 1
            && app
                .draft(auth, window, cx)
                .focus_handle(cx)
                .is_focused(window)
    });
    let selected = flow.with(|app, _, _| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| f.change.path == Path::new("locked-test.txt"))
    });
    flow.check(
        "a locked index leaves the selected diff readable across refresh",
        selected && blocked && other_lock.exists(),
        format_args!("selected {selected}, blocked {blocked}"),
    );
    let draft = flow.message(auth);
    fs::remove_file(other_lock).unwrap();
    fs::remove_file(edit).unwrap();
    flow.reload().await;
    let cleared = flow.with(|app, _, _| app.project.problems.for_repo(auth).next().is_none());
    flow.check(
        "two locked repositories keep independent notices, draft and focus across tabs",
        restored && independent && cleared && draft == "Draft with a locked index",
        format_args!("restored {restored}, independent {independent}, cleared {cleared}"),
    );
    flow.write(auth, "");
    flow.select(core_repo);
    // Tab History tetap diingat per repo. Kembali ke editor sebelum
    // skenario berikutnya mengirim pintasan Undo ke kotak pesan.
    flow.with(|app, _, cx| app.show_page(Page::Changes, cx));
    flow.stage(core_repo).await;
    flow.write(core_repo, "Add four");
    flow.commit().await;
    let subject = git(core_repo, &["log", "-1", "--format=%s"]);
    flow.check(
        "work continues after a lock is removed",
        is_reported && subject == "Add four",
        format_args!("{error:?}, then {subject:?}"),
    );
}

/// Tanpa AI. Tidak ada agent yang boleh dipanggil, dan yang menjalankan commit
/// tetap pengguna.
async fn auto_commit(flow: &mut Flow<'_>, repos: &Repos) {
    const WRITTEN: &str = "Update 1 file, delete 1 file\n\n- Update a.txt\n- Delete long.txt";
    const UNDO: &str = if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    };
    let core_repo = &repos.core_repo;
    flow.select(core_repo);
    flow.agent_answers(Duration::ZERO, 0, "must not be used");
    fs::write(core_repo.join("a.txt"), "modified\n").expect("test file");
    fs::remove_file(core_repo.join("long.txt")).expect("test file");
    fs::write(core_repo.join("new.txt"), "new\n").expect("test file");
    flow.write(core_repo, "my draft");
    flow.reload().await;
    let before = head(core_repo);
    // Klik kedua datang sebelum tombolnya sempat dimatikan.
    flow.with(|this, window, cx| {
        for _ in 0..2 {
            this.auto_commit(core_repo.clone(), this.settings.agent(), window, cx);
        }
    });
    flow.idle().await;
    let (message, error) = (flow.message(core_repo), flow.error());
    let staged = flow.status(core_repo).staged.len();
    flow.check(
        "Auto Commit only fills the message box, without an agent",
        message == WRITTEN
            && staged == 0
            && head(core_repo) == before
            && error.is_empty()
            && !flow.agent_has_started(),
        format_args!("{message:?}, {staged} staged, error {error:?}"),
    );

    flow.with(|this, window, cx| {
        let draft = this.draft(core_repo, window, cx);
        draft.update(cx, |draft, cx| draft.focus(window, cx));
    });
    flow.press(UNDO);
    let draft = flow.message(core_repo);
    flow.check(
        "undo brings back what Auto Commit replaced",
        draft == "my draft",
        format_args!("{draft:?}"),
    );

    flow.with(|this, window, cx| this.auto_commit(core_repo.clone(), None, window, cx));
    flow.idle().await;
    let mut changes = flow.status(core_repo).unstaged;
    changes.retain(|change| change.path != Path::new("new.txt"));
    flow.with(|this, window, cx| this.act_here(Some(Action::Stage(changes)), window, cx));
    flow.idle().await;
    flow.commit().await;
    let written = git(core_repo, &["log", "-1", "--format=%B"]);
    let (draft, left) = (
        flow.message(core_repo),
        flow.status(core_repo).unstaged.len(),
    );
    flow.check(
        "the user commits with that message",
        written.trim() == WRITTEN && draft.is_empty() && left == 1,
        format_args!("{written:?}, draft {draft:?}, {left} left"),
    );

    flow.with(|this, window, cx| this.auto_commit(core_repo.clone(), None, window, cx));
    let error = flow.error();
    flow.check(
        "Auto Commit explains that only new files are left",
        error.starts_with("Stage the new files first"),
        &error,
    );
    fs::remove_file(core_repo.join("new.txt")).expect("test file");
}

async fn auto_commit_with_agent(flow: &mut Flow<'_>, repos: &Repos) {
    const WRITING: Duration = Duration::from_millis(1500);
    let core_repo = &repos.core_repo;
    flow.with(|this, _, cx| {
        this.open_settings(cx);
        this.choose_agent(Some(Agent::Claude), cx);
    });
    agent_checked(flow).await;
    flow.draw();
    let saved = Settings::load(folders::settings()).0.agent();
    flow.select(core_repo);
    let is_closed = flow.with(|this, _, _| this.preferences.is_none());
    flow.check(
        "the chosen agent is saved",
        saved == Some(Agent::Claude) && is_closed,
        format_args!("{saved:?}"),
    );

    // Pengguna berpindah repo sebelum agent selesai menulis.
    fs::write(core_repo.join("a.txt"), "for the agent\n").expect("test file");
    flow.reload().await;
    let before = head(core_repo);
    flow.agent_answers(WRITING, 0, "Message from the agent");
    flow.start_auto_commit(core_repo).await;
    flow.select(&repos.auth);
    let writing = flow.progress(core_repo).await;
    flow.idle().await;
    let (message, other) = (flow.message(core_repo), flow.message(&repos.auth));
    let (done, runs) = (flow.done(), flow.agent_runs());
    let expected = "libs/core: The message is ready. Stage the changes, then commit";
    flow.check(
        "the agent's message waits in the repository it is for",
        writing == "Claude is writing the message..."
            && message == "Message from the agent"
            && other.is_empty()
            && done == Some((Place::Footer, expected.to_owned()))
            && runs == 1,
        format_args!("{writing:?}, {message:?}, {other:?}, then {done:?}, {runs} runs"),
    );
    let input = fs::read_to_string(flow.agent.with_extension("input")).unwrap_or_default();
    let error = flow.error();
    flow.check(
        "the agent reads the changes, and nothing is committed",
        input.contains("+for the agent") && error.is_empty() && head(core_repo) == before,
        format_args!("error {error:?}, input {input:?}"),
    );

    // Menulis ulang, sambil men-stage selagi agent menulis.
    flow.select(core_repo);
    flow.agent_answers(WRITING, 0, "Second message");
    flow.start_auto_commit(core_repo).await;
    let changes = flow.status(core_repo).unstaged;
    flow.with(|this, window, cx| this.act_here(Some(Action::Stage(changes)), window, cx));
    flow.idle().await;
    let (message, error) = (flow.message(core_repo), flow.error());
    let staged = flow.status(core_repo).staged.len();
    flow.check(
        "staging continues while the agent writes",
        message == "Second message" && staged == 1 && error.is_empty(),
        format_args!("{message:?}, {staged} staged, error {error:?}"),
    );

    flow.start_auto_commit(core_repo).await;
    flow.write(core_repo, "my text");
    flow.idle().await;
    let (message, error) = (flow.message(core_repo), flow.error());
    flow.check(
        "what the user writes in the meantime is kept",
        message == "my text" && error.contains("your text was kept"),
        format_args!("{message:?}, error {error:?}"),
    );

    flow.agent_answers(Duration::from_secs(30), 0, "late");
    flow.start_auto_commit(core_repo).await;
    flow.with(|this, _, _| this.operations.cancel(core_repo));
    flow.idle().await;
    let (message, error) = (flow.message(core_repo), flow.error());
    flow.check(
        "Auto Commit can be cancelled while the agent writes",
        message == "my text" && error.contains("cancelled"),
        format_args!("{message:?}, error {error:?}"),
    );

    flow.agent_answers(Duration::ZERO, 1, "invalid key");
    flow.start_auto_commit(core_repo).await;
    flow.idle().await;
    let offers = flow.with(|this, _, _| {
        let kind = this.notice.as_ref().map(|notice| notice.kind.clone());
        kind == Some(notice::Kind::NoMessage(core_repo.clone()))
    });
    let (kept, error) = (flow.message(core_repo), flow.error());
    flow.with(|this, window, cx| this.auto_commit(core_repo.clone(), None, window, cx));
    flow.idle().await;
    let message = flow.message(core_repo);
    flow.check(
        "a failing agent leaves the choice to the user",
        offers
            && kept == "my text"
            && error.contains("exited with")
            && !error.contains("invalid key")
            && message == "Update a.txt"
            && head(core_repo) == before,
        format_args!("{kept:?}, error {error:?}, then {message:?}"),
    );
    flow.commit().await;
    let (subject, draft) = (subject(core_repo), flow.message(core_repo));
    flow.check(
        "the last message is the one that is committed",
        subject == "Update a.txt" && draft.is_empty(),
        format_args!("{subject:?}, draft {draft:?}"),
    );
    flow.with(|this, _, cx| this.choose_agent(None, cx));
}

/// Mulai di sidebar. Sesudah itu navigasi hanya lewat peristiwa keyboard.
async fn keyboard_commit(flow: &mut Flow<'_>, repos: &Repos) {
    let root = repos.beside("keyboard");
    fs::create_dir(&root).unwrap();
    git(&root, &["init", "-qb", "main"]);
    git(
        &root,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            repos.auth.to_str().unwrap(),
            "child",
        ],
    );
    git(&root, &["commit", "-qm", "Add child"]);
    let before = head(&root);
    let child = root.join("child");
    fs::write(child.join("keyboard.txt"), "typed\n").unwrap();
    flow.open_project(&root).await;
    use super::repositories::Filter;
    let (collapsed, matching, none, found) = flow.with(|app, window, cx| {
        app.edit_sidebar(
            |layout| {
                layout.folded.insert(root.clone());
            },
            cx,
        );
        let collapsed = app.visible_repos(cx);
        app.show_filters = true;
        app.sidebar_filter = Filter::Changed;
        app.repo_query
            .update(cx, |query, cx| query.set_value("CHILD", window, cx));
        let matching = app.visible_repos(cx);
        app.sidebar_filter = Filter::Conflicts;
        let none = app.visible_repos(cx);
        app.sidebar_filter = Filter::Changed;
        app.select_first_result(window, cx);
        (
            collapsed,
            matching,
            none,
            app.navigation.repo() == Some(&child),
        )
    });
    flow.check(
        "sidebar search finds a changed child inside a closed group",
        collapsed == [0] && matching == [1] && none.is_empty() && found,
        format_args!("{collapsed:?} {matching:?} {none:?} {found}"),
    );
    flow.with(|app, window, cx| {
        app.edit_sidebar(|layout| layout.folded.clear(), cx);
        app.clear_repo_filters(window, cx);
        app.select(root.clone(), window, cx);
    });
    flow.with(|this, window, cx| this.repositories_place.rows.of(0, cx).focus(window, cx));
    flow.press("down");
    flow.draw();
    let selected = flow.with(|this, _, _| this.navigation.repo() == Some(&child));
    flow.check(
        "Down selects the linked repository",
        selected,
        "child not selected",
    );
    if selected {
        let row_focused = |flow: &mut Flow<'_>| {
            flow.with(|this, window, _| {
                this.navigation
                    .tab()
                    .changes_place
                    .rows
                    .focused(window)
                    .is_some()
            })
        };
        for _ in 0..60 {
            if row_focused(flow) {
                break;
            }
            flow.press("tab");
        }
        let focused = row_focused(flow);
        flow.check(
            "Tab reaches the first changed file",
            focused,
            "no row focused",
        );
        if focused {
            flow.press("space");
            flow.draw();
            let preview = flow.with(|this, _, _| {
                this.navigation
                    .tab()
                    .file
                    .as_ref()
                    .is_some_and(|f| f.change.path == Path::new("keyboard.txt"))
            });
            flow.press("escape");
            flow.draw();
            let back =
                row_focused(flow) && flow.with(|this, _, _| this.navigation.tab().file.is_none());
            flow.check(
                "Space previews the focused file and Esc returns to its row",
                preview && back,
                format_args!("preview {preview}, back {back}"),
            );
            flow.press("enter");
            flow.idle().await;
            let diff = flow.with(|this, _, _| {
                this.navigation
                    .tab()
                    .file
                    .as_ref()
                    .is_some_and(|f| f.change.path == Path::new("keyboard.txt"))
            });
            flow.press(shortcuts::PALETTE);
            flow.pause(PAUSE).await;
            flow.press("escape");
            flow.pause(Duration::from_millis(350)).await;
            flow.draw();
            let restored = row_focused(flow);
            flow.check(
                "closing the palette returns focus to the file that opened the diff",
                diff && restored,
                format_args!("diff {diff}, focus {restored}"),
            );
            if restored {
                flow.press("shift-f10");
                flow.pause(PAUSE).await;
                flow.press("down");
                flow.press("down");
                flow.press("enter");
                flow.idle().await;
                let staged = git(&child, &["diff", "--cached", "--name-only"]) == "keyboard.txt";
                let draft_focused = |flow: &mut Flow<'_>| {
                    flow.with(|this, window, cx| {
                        this.draft(&child, window, cx)
                            .focus_handle(cx)
                            .is_focused(window)
                    })
                };
                for _ in 0..60 {
                    if draft_focused(flow) {
                        break;
                    }
                    flow.press("tab");
                }
                let ready = draft_focused(flow);
                if ready && staged {
                    flow.draw();
                    for letter in ["k", "e", "y", "space", "b", "o", "a", "r", "d"] {
                        flow.with_window(|window, cx| {
                            window.dispatch_keystroke(Keystroke::parse(letter).unwrap(), cx);
                        });
                    }
                    flow.press(shortcuts::COMMIT);
                    flow.idle().await;
                }
                flow.check(
                    "the keyboard stages and commits only in the selected repository",
                    ready
                        && staged
                        && head(&root) == before
                        && git(&child, &["log", "-1", "--format=%s"]) == "key board"
                        && git(&child, &["status", "--porcelain"]).is_empty(),
                    format_args!("staged {staged}, draft focus {ready}"),
                );
            }
        }
    }
    layout_per_repository(flow, &root, &child).await;
    flow.open_project(&repos.root).await;
}

async fn layout_per_repository(flow: &mut Flow<'_>, root: &Path, child: &Path) {
    let file = Path::new("temporary.txt");
    fs::write(child.join(file), "change").unwrap();
    flow.reload().await;
    flow.select(child);
    flow.open_file(file);
    flow.draw();
    flow.with(|this, window, cx| {
        this.panes
            .update(cx, |state, cx| state.resize_panel(0, px(235.), window, cx));
        this.file_panels
            .update(cx, |state, cx| state.resize_panel(0, px(248.), window, cx));
    });
    flow.draw();
    flow.select(root);
    flow.with(|this, _, cx| this.show_page(Page::History, cx));
    flow.listed().await;
    flow.draw();
    flow.with(|this, window, cx| {
        this.panes
            .update(cx, |state, cx| state.resize_panel(0, px(190.), window, cx));
    });
    flow.select(child);
    flow.draw();
    flow.pause(PAUSE).await;
    flow.draw();
    let (opened, sidebar, files) = flow.with(|this, _, cx| {
        (
            this.navigation
                .tab()
                .file
                .as_ref()
                .is_some_and(|f| f.change.path == file),
            this.panes.read(cx).sizes().first().copied(),
            this.file_panels.read(cx).sizes().first().copied(),
        )
    });
    flow.check(
        "returning restores the repository's diff and panel widths",
        opened && sidebar == Some(px(235.)) && files == Some(px(248.)),
        format_args!("diff {opened}, sidebar {sidebar:?}, files {files:?}"),
    );
    let original = flow.with_window(|window, _| window.viewport_size());
    flow.with(|this, window, cx| {
        this.file_panels
            .update(cx, |state, cx| state.resize_panel(0, px(560.), window, cx));
    });
    flow.draw();
    flow.with_window(|window, _| window.resize(gpui_kit::size(px(800.), px(500.))));
    flow.pause(Duration::from_millis(300)).await;
    flow.draw();
    // ResizableState menyimpan preferensi, sedangkan batas panel diterapkan
    // saat layout. Ukur area yang digambar setelah dikurangi gutter dan garis.
    let widths = flow.with(|this, _, _| {
        let tab = &this.navigation.tab();
        let list = tab
            .changes_place
            .scroll
            .0
            .borrow()
            .base_handle
            .bounds()
            .size
            .width;
        (
            list + crate::theme::GUTTER * 2.,
            tab.file.as_ref().unwrap().painted_width(),
        )
    });
    flow.check(
        "a smaller window keeps the file list and diff usable",
        widths.0 >= px(160.) && widths.1 >= px(220.),
        format_args!("{widths:?}"),
    );
    flow.with_window(|window, _| window.resize(original));
    flow.pause(Duration::from_millis(300)).await;
    flow.draw();
    visit_history(flow, root, child, file).await;
    flow.select(root);
    flow.draw();
    let history = flow.with(|this, _, _| this.navigation.page() == Page::History);
    fs::remove_file(child.join(file)).unwrap();
    flow.reload().await;
    flow.select(child);
    let no_file = flow.with(|this, _, _| {
        this.navigation.page() == Page::Changes && this.navigation.tab().file.is_none()
    });
    flow.check(
        "tabs are independent and removed files stay closed",
        history && no_file,
        format_args!("history {history}, closed {no_file}"),
    );
}

async fn visit_history(flow: &mut Flow<'_>, root: &Path, child: &Path, file: &Path) {
    let state = || {
        [root, child].map(|repo| {
            (
                head(repo),
                git(repo, &["status", "--porcelain", "--branch"]),
            )
        })
    };
    let before = state();
    flow.select(root);
    flow.listed().await;
    let commit = gitok_core::commit_by_oid(root, &before[0].0).unwrap();
    let change = gitok_core::details(root, &commit)
        .unwrap()
        .changes
        .into_iter()
        .find(|c| c.path == Path::new(".gitmodules"))
        .unwrap();
    flow.with(|this, window, cx| {
        this.open_details(commit.clone(), None, cx);
        this.open_file(Source::Commit(commit), change, cx);
        this.focus.focus(window, cx);
    });
    flow.draw();
    flow.press("alt-left");
    let commit_only = flow.with(|this, _, _| {
        this.navigation.tab().commit.is_some() && this.navigation.tab().file.is_none()
    });
    flow.press("alt-left");
    let listing = flow.with(|this, _, _| {
        this.navigation.tab().commit.is_none() && this.navigation.page() == Page::History
    });
    flow.press("alt-left");
    let returned = flow.with(|this, _, _| {
        this.navigation.repo().is_some_and(|p| p == child)
            && this
                .navigation
                .tab()
                .file
                .as_ref()
                .is_some_and(|f| f.change.path == file)
    });
    for _ in 0..3 {
        flow.press("alt-right");
    }
    let forward = flow.with(|this, _, _| {
        this.navigation.repo().is_some_and(|p| p == root)
            && this
                .navigation
                .tab()
                .file
                .as_ref()
                .is_some_and(|f| f.change.path == Path::new(".gitmodules"))
    });
    flow.check(
        "Back and Forward revisit repositories, commits and diffs without changing Git",
        commit_only && listing && returned && forward && state() == before,
        format_args!(
            "commit {commit_only}, list {listing}, returned {returned}, forward {forward}"
        ),
    );
    flow.press("alt-left");
    flow.with(|this, _, cx| this.show_page(Page::Branches, cx));
    let cleared = flow.with(|this, _, _| !this.navigation.can_visit(true));
    flow.check(
        "a new destination clears forward history",
        cleared,
        "a stale forward target remains",
    );
    flow.with(|this, _, cx| this.show_page(Page::History, cx));
    flow.select(child);
}

async fn compare_revisions(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("comparison");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "word.rs", "first\n");
    git(&repo, &["tag", "start"]);
    save(&repo, "word.rs", "second\n");
    save(&repo, "other.txt", "other\n");
    fs::write(repo.join("word.rs"), "in index").unwrap();
    git(&repo, &["add", "word.rs"]);
    fs::write(repo.join("word.rs"), "local").unwrap();
    let state = || {
        [
            head(&repo),
            git(&repo, &["diff"]),
            git(&repo, &["diff", "--cached"]),
        ]
    };
    let before = state();
    flow.open_project(&repo).await;
    flow.with(|this, _, cx| this.show_page(Page::History, cx));
    flow.listed().await;
    let picker = flow.with(|this, window, cx| {
        this.compare_revisions(window, cx);
        this.comparison_dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .unwrap()
    });
    flow.draw();
    flow.with_window(|window, cx| {
        picker.update(cx, |picker, cx| {
            for (input, value) in picker.fields.iter().zip(["start", "main", "word", ".rs"]) {
                input.update(cx, |field, cx| field.set_value(value, window, cx));
            }
            picker.kind = Some(gitok_core::ChangeKind::Modified);
            picker.submit(window, cx);
        })
    });
    flow.until("comparison details", |this| {
        this.navigation
            .tab()
            .commit
            .as_ref()
            .is_some_and(|c| c.comparison.is_some() && c.details.is_some())
    })
    .await;
    flow.pause(Duration::from_millis(350)).await;
    flow.draw();
    let count = flow.with(|this, window, cx| {
        this.focus.focus(window, cx);
        this.navigation
            .tab()
            .commit
            .as_ref()
            .unwrap()
            .details
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .changes
            .len()
    });
    flow.press("down");
    flow.until("comparison diff", |this| {
        this.navigation.tab().file.is_some()
    })
    .await;
    let start = Instant::now();
    while flow.with(|this, _, cx| {
        this.navigation
            .tab()
            .file
            .as_ref()
            .unwrap()
            .shown_path(cx)
            .is_none()
    }) && start.elapsed() < Duration::from_secs(5)
    {
        flow.pause(PAUSE).await;
    }
    flow.with(|this, _, cx| this.toggle_full_screen(cx));
    flow.draw();
    let view = flow.with(|app, _, _| app.navigation.tab().file.as_ref().unwrap().view.clone());
    // Full Screen menjadwalkan pemulihan posisi setelah ukuran panel stabil.
    for _ in 0..3 {
        flow.pause(PAUSE).await;
        flow.draw();
    }
    check_diff_theme(flow, &view);
    let lines = flow.with(|this, _, cx| {
        let file = this.navigation.tab().file.as_ref().unwrap();
        file.view
            .read(cx)
            .files()
            .iter()
            .flat_map(|f| f.source_lines().map(|(_, s)| s.to_string()))
            .collect::<Vec<_>>()
    });
    flow.press("escape");
    let restored =
        flow.with(|this, _, _| !this.full_screen() && this.navigation.tab().file.is_some());
    flow.check(
        "filtered tag-to-branch comparison and Full Screen ignore local edits",
        count == 1 && lines == ["first", "second"] && restored && state() == before,
        format_args!("{count} files, {lines:?}, restored {restored}"),
    );
    let other = Source::Compare(std::sync::Arc::new(
        gitok_core::Comparison::read(&repo, "HEAD^", "HEAD").unwrap(),
    ));
    let labels = flow.with(|app, _, cx| {
        app.toggle_review(cx);
        let f = app.navigation.tab().file.as_ref().unwrap();
        (
            app.review_label(&f.source, &f.change),
            app.review_label(&other, &f.change),
        )
    });
    flow.check(
        "a different comparison base has its own review scope",
        labels == (Some("Reviewed"), Some("Review scope changed")) && state() == before,
        format_args!("{labels:?}"),
    );
    flow.open_project(&repos.root).await;
}

fn check_diff_theme(
    flow: &mut Flow<'_>,
    view: &gpui_kit::Entity<gpui_kit::component::diff::DiffState>,
) {
    use gpui_kit::component::diff::DiffSide;
    let original = flow.with(|app, _, cx| {
        (
            app.settings.diff_theme(),
            cx.theme().background,
            view.read(cx).top_visible_line(DiffSide::Modified),
        )
    });
    for scheme in [
        Scheme::Midnight,
        Scheme::Paper,
        Scheme::Dark,
        Scheme::Light,
        Scheme::System,
    ] {
        super::diff_theme::PAINTED.set(None);
        flow.with(|app, w, cx| {
            app.choose_diff_theme(scheme, cx);
            w.refresh();
        });
        flow.draw();
        let ok = flow.with(|app, _, cx| {
            let scoped = super::diff_theme::palette(scheme, cx);
            let expected = match scheme {
                Scheme::System => original.1,
                Scheme::Paper => gpui_kit::rgb(0xfffaf0).into(),
                Scheme::Midnight => gpui_kit::rgb(0x0c1222).into(),
                Scheme::Light => gpui_kit::rgb(0xfbfbfc).into(),
                Scheme::Dark => gpui_kit::rgb(0x141518).into(),
            };
            original.2.is_some()
                && app.settings.diff_theme() == scheme
                && cx.theme().background == original.1
                && super::diff_theme::PAINTED.get() == Some(expected)
                && scoped.success != scoped.danger
                && scoped.highlight_theme.appearance == scoped.mode
                && view.read(cx).top_visible_line(DiffSide::Modified) == original.2
        });
        flow.check(
            "diff theme paints locally and preserves the reading position",
            ok,
            format_args!(
                "{scheme:?} · painted {:?} · original {:?}",
                super::diff_theme::PAINTED.get(),
                original.2
            ),
        );
    }
    flow.with(|app, _, cx| app.choose_diff_theme(original.0, cx));
}

async fn word_changes(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("word-changes");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    let contents = |word: &str, spaces: &str| {
        let mut content = format!("keep{spaces}spaces\njudul {word} 共同 🦀\n");
        for i in 0..90 {
            content.push_str(&format!("row {i} changed to {word}\n"));
        }
        content.push_str(&format!(
            "{} {word}\n{} {word}\n",
            "long ".repeat(450),
            "limit ".repeat(850)
        ));
        content
    };
    save(&repo, "words.rs", &contents("café", " "));
    let changed = contents("東京", "   ");
    fs::write(repo.join("words.rs"), &changed).unwrap();
    flow.open_project(&repo).await;
    flow.open_file(Path::new("words.rs"));
    flow.until("word diff", |this| {
        this.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| !f.parts.is_empty())
    })
    .await;
    for mode in [DiffMode::Split, DiffMode::Unified] {
        flow.with(|this, _, cx| this.set_diff_mode(mode, cx));
        flow.draw();
        let words = flow.with(|this, _, cx| {
            this.navigation
                .tab()
                .file
                .as_ref()
                .is_some_and(|f| f.mode(cx) == mode && f.compares_words(cx))
        });
        flow.check(
            "Unicode, whitespace and long lines render with bounded word comparison",
            words,
            format_args!("{mode:?}"),
        );
        use gpui_kit::component::diff::{DiffLinePosition, DiffSide};
        let view =
            flow.with(|this, _, _| this.navigation.tab().file.as_ref().unwrap().view.clone());
        flow.with_window(|_, cx| {
            view.update(cx, |state, cx| {
                state.scroll_to_line(
                    DiffLinePosition::new("words.rs", DiffSide::Modified, 50),
                    cx,
                )
            })
        });
        flow.draw();
        let top = |flow: &mut Flow<'_>| {
            flow.with_window(|_, cx| {
                view.read(cx)
                    .top_visible_line(DiffSide::Modified)
                    .map(|p| p.line())
            })
        };
        check_diff_theme(flow, &view);
        let before = top(flow);
        flow.with(|this, window, cx| {
            this.focus.focus(window, cx);
            this.toggle_full_screen(cx);
        });
        flow.draw();
        // Dua kali tata letak lalu satu frame untuk memulihkan baris.
        for _ in 0..3 {
            flow.draw();
            flow.pause(PAUSE).await;
        }
        let expanded = flow.with(|this, _, _| this.full_screen());
        flow.draw();
        let during = top(flow);
        if mode == DiffMode::Split {
            let options = |flow: &mut Flow<'_>| {
                flow.with(|app, _, _| {
                    app.navigation
                        .tab()
                        .file
                        .as_ref()
                        .unwrap()
                        .display_options()
                })
            };
            let (bounds, _, _, _) = options(flow);
            let start = bounds.center();
            let end = point(bounds.origin.x + bounds.size.width * 0.65, start.y);
            flow.send(PlatformInput::MouseDown(gpui_kit::MouseDownEvent {
                position: start,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }));
            for position in [start + point(px(12.), px(0.)), end] {
                flow.send(PlatformInput::MouseMove(gpui_kit::MouseMoveEvent {
                    position,
                    pressed_button: Some(MouseButton::Left),
                    ..Default::default()
                }));
                flow.draw();
            }
            flow.send(PlatformInput::MouseUp(MouseUpEvent {
                position: end,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }));
            flow.draw();
            let toggle = |flow: &mut Flow<'_>| {
                flow.with(|app, _, cx| {
                    app.toggle_diff_wrap(cx);
                    app.toggle_diff_syntax(cx);
                });
                flow.draw();
                flow.draw();
            };
            toggle(flow);
            let (_, ratio, wrapped, syntax) = options(flow);
            toggle(flow);
            let (_, restored, wrap_on, syntax_on) = options(flow);
            let aligned = flow.with_window(|_, cx| {
                let line = |side| view.read(cx).top_visible_line(side).map(|p| p.line());
                line(DiffSide::Modified) == line(DiffSide::Original)
                    && line(DiffSide::Original).is_some()
            });
            flow.check(
                "dragging the split keeps paired lines aligned across wrap and syntax toggles",
                (ratio - 0.65).abs() < 0.02
                    && ratio == restored
                    && !wrapped
                    && !syntax
                    && wrap_on
                    && syntax_on
                    && aligned,
                format_args!(
                    "ratio={ratio}, aligned={aligned}, wrap={wrap_on}, syntax={syntax_on}"
                ),
            );
        }
        if mode == DiffMode::Split {
            flow.press("escape");
        } else {
            flow.with(|this, _, cx| this.toggle_full_screen(cx));
        }
        flow.draw();
        // Dua kali tata letak lalu satu frame untuk memulihkan baris.
        for _ in 0..3 {
            flow.draw();
            flow.pause(PAUSE).await;
        }
        flow.draw();
        let after = top(flow);
        let same = flow.with(|this, _, cx| {
            !this.full_screen()
                && this.navigation.tab().file.as_ref().is_some_and(|f| {
                    f.view == view && f.mode(cx) == mode && f.change.path == Path::new("words.rs")
                })
        });
        flow.check(
            "Full Screen preserves the selected file, mode and reading position",
            expanded
                && same
                && before.is_some_and(|line| line > 1)
                && before == during
                && before == after,
            format_args!("{mode:?}, {expanded}, {same}, {before:?} -> {during:?} -> {after:?}"),
        );
    }
    flow.with(|app, window, cx| {
        app.focus.focus(window, cx);
        app.toggle_full_screen(cx);
    });
    flow.press(shortcuts::FIND_DIFF);
    flow.draw();
    let search = |flow: &mut Flow<'_>| {
        flow.with(|app, _, _| {
            app.navigation
                .tab()
                .file
                .as_ref()
                .and_then(|f| f.search_state())
        })
    };
    if let Some((input, ..)) = search(flow) {
        flow.with_window(|window, cx| input.update(cx, |f, cx| f.replace_all("東京", window, cx)));
        flow.draw();
    }
    let first = search(flow);
    flow.press("enter");
    let next = search(flow);
    flow.press("escape");
    let closed = search(flow).is_none() && flow.with(|app, _, _| app.full_screen());
    flow.check(
        "find in diff highlights Unicode, advances and closes without exiting Full Screen",
        matches!(first, Some((_, 0, 93, 1..=80))) && matches!(next, Some((_, 1, 93, _))) && closed,
        format_args!("first={first:?}, next={next:?}, closed={closed}"),
    );
    flow.with(|app, _, cx| {
        if app.full_screen() {
            app.toggle_full_screen(cx);
        }
    });
    flow.with(|app, _, cx| {
        app.toggle_full_screen(cx);
        app.display_diff(
            gitok_core::DiffOptions {
                ignore_whitespace: true,
                context: gitok_core::DiffContext::Full,
            },
            cx,
        );
    });
    flow.until("filtered patch", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| f.patch_text().is_some())
    })
    .await;
    flow.draw();
    let protected = flow.with(|app, _, _| {
        let f = app.navigation.tab().file.as_ref().unwrap();
        let target = vec![f.change.clone()];
        f.parts.is_empty()
            && f.patch_text()
                .is_some_and(|p| !p.contains("+keep   spaces"))
            && app
                .refusal_of(&repo, &Action::Stage(target.clone()))
                .is_some()
            && app.refusal_of(&repo, &Action::Discard(target)).is_some()
    });
    flow.with(|app, _, cx| app.toggle_full_screen(cx));
    flow.until("original patch", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| !f.parts.is_empty())
    })
    .await;
    flow.draw();
    let restored = flow.with(|app, _, _| {
        let f = app.navigation.tab().file.as_ref().unwrap();
        !f.reviewing() && f.patch_text().is_some_and(|p| p.contains("+keep   spaces"))
    });
    flow.check(
        "hidden whitespace blocks stage and discard until the original patch returns",
        protected && restored,
        format_args!("protected={protected}, restored={restored}"),
    );
    let top = |flow: &mut Flow<'_>| {
        flow.with(|app, _, cx| {
            app.navigation
                .tab()
                .file
                .as_ref()?
                .view
                .read(cx)
                .top_visible_line(gpui_kit::component::diff::DiffSide::Modified)
                .map(|p| p.line())
        })
    };
    flow.with(|app, _, cx| {
        use gpui_kit::component::diff::{DiffLinePosition, DiffSide};
        app.navigation
            .tab()
            .file
            .as_ref()
            .unwrap()
            .view
            .update(cx, |view, cx| {
                view.scroll_to_line(
                    DiffLinePosition::new("words.rs", DiffSide::Modified, 40),
                    cx,
                )
            });
    });
    flow.draw();
    let marked = top(flow);
    flow.with(|app, _, cx| {
        app.toggle_review(cx);
        app.close_file(cx);
    });
    flow.open_file(Path::new("words.rs"));
    flow.until("reviewed patch", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| f.patch_text().is_some())
    })
    .await;
    let start = Instant::now();
    loop {
        flow.draw();
        if top(flow) == marked || start.elapsed() >= SLOW {
            break;
        }
        flow.pause(PAUSE).await;
    }
    let resumed = top(flow);
    let label = flow.with(|app, _, _| {
        let f = app.navigation.tab().file.as_ref()?;
        app.review_label(&f.source, &f.change)
    });
    flow.check(
        "an unchanged reviewed file opens at the marked line",
        marked.is_some_and(|n| n > 1) && resumed == marked && label == Some("Reviewed"),
        format_args!("{marked:?} -> {resumed:?}, {label:?}"),
    );
    flow.stage(&repo).await;
    flow.check(
        "word highlighting leaves the staged bytes intact",
        git(&repo, &["show", ":words.rs"]) == changed.trim_end(),
        "unexpected staged text",
    );
    flow.open_project(&repos.root).await;
}

async fn dragging_files(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("dragging");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "test", "before");
    fs::write(repo.join("test"), "after").unwrap();
    flow.open_project(&repo).await;
    for (cancel, stage) in [(true, true), (false, true), (false, false)] {
        flow.draw();
        let bounds = flow.with(|this, _, _| {
            this.navigation
                .tab()
                .changes_place
                .scroll
                .0
                .borrow()
                .base_handle
                .bounds()
        });
        let start = point(bounds.center().x, bounds.origin.y + px(1.5 * ROW));
        flow.send(PlatformInput::MouseDown(gpui_kit::MouseDownEvent {
            position: start,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        }));
        let move_to = |position| {
            PlatformInput::MouseMove(gpui_kit::MouseMoveEvent {
                position,
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            })
        };
        flow.send(move_to(start + point(px(14.), px(5.))));
        flow.draw();
        let active = flow.with_window(|_, cx| cx.has_active_drag());
        let end = point(
            bounds.origin.x + bounds.size.width * if stage { 0.75 } else { 0.25 },
            bounds.origin.y + bounds.size.height - px(16.),
        );
        flow.send(move_to(end));
        flow.draw();
        if cancel {
            flow.press("escape");
        }
        flow.send(PlatformInput::MouseUp(MouseUpEvent {
            position: end,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        }));
        flow.idle().await;
        let staged = git(&repo, &["show", ":test"]) == "after";
        flow.check(
            if cancel {
                "Esc cancels file dragging"
            } else if stage {
                "drop stages the first file"
            } else {
                "drop unstages the last file"
            },
            active && staged == (stage && !cancel),
            format_args!("active {active}, staged {staged}"),
        );
    }
    flow.open_project(&repos.root).await;
}

/// Agent yang masih terdaftar tetapi programnya telah dihapus.
fn remove_agent(flow: &mut Flow<'_>, repos: &Repos) -> crate::settings::MessageStyle {
    let missing = repos.beside("deleted-claude");
    fs::write(&missing, "removed").unwrap();
    flow.with(|this, _, _| {
        this.settings.set_agent(Some(Agent::Claude)).unwrap();
        let original = this.settings.messages().clone();
        let mut style = original.clone();
        style
            .set_program(Agent::Claude, missing.to_str().unwrap())
            .unwrap();
        this.settings.set_messages(style).unwrap();
        fs::remove_file(missing).unwrap();
        original
    })
}

async fn agent_worktree(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("agent-project");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "file.txt", "before");
    let path = repos.beside("agent-task");
    gitok_core::add_worktree(&repo, &path, "task").unwrap();
    flow.open_project(&repo).await;
    flow.with(|this, _, cx| {
        this.settings.set_agent(Some(Agent::Claude)).unwrap();
        this.show_page(Page::Worktrees, cx);
    });
    flow.listed().await;
    flow.draw();
    let original = remove_agent(flow, repos);
    flow.agent_answers(Duration::ZERO, 0, "unexpected");
    let target = gitok_core::worktrees(&repo, &repo)
        .unwrap()
        .entries
        .pop()
        .unwrap();
    let dialog = flow.with(|this, window, cx| {
        this.assign(target, window, cx);
        let dialog = this
            .assignment
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .unwrap();
        dialog.update(cx, |v, cx| {
            v.file
                .update(cx, |field, cx| field.set_value("file.txt", window, cx));
            v.instructions
                .update(cx, |field, cx| field.set_value("Edit", window, cx));
            v.start(cx);
        });
        dialog
    });
    let started = Instant::now();
    while flow.with(|_, _, cx| dialog.read(cx).result.is_none()) && started.elapsed() < PATIENCE {
        flow.pause(PAUSE).await;
    }
    flow.draw();
    let result = flow.with(|this, window, cx| {
        this.settings.set_messages(original).unwrap();
        dialog.update(cx, |view, cx| {
            view.close(window, cx);
            view.result.take()
        })
    });
    flow.check(
        "a missing agent leaves the task file untouched",
        matches!(&result, Some(Err(e)) if e.contains("deleted-claude"))
            && !flow.agent_has_started()
            && fs::read(path.join("file.txt")).unwrap() == b"before",
        format_args!("{result:?}"),
    );
    drop(dialog);
    flow.pause(Duration::from_millis(350)).await;
    for stop in [true, false] {
        let target = gitok_core::worktrees(&repo, &repo)
            .unwrap()
            .entries
            .pop()
            .unwrap();
        let delay = if stop {
            Duration::from_secs(20)
        } else {
            Duration::ZERO
        };
        flow.agent_answers(delay, 0, "BEGIN_FILE\nafter\nEND_FILE");
        let dialog = flow.with(|this, window, cx| {
            this.assign(target, window, cx);
            this.assignment
                .as_ref()
                .and_then(WeakEntity::upgrade)
                .unwrap()
        });
        flow.with_window(|window, cx| {
            dialog.update(cx, |v, cx| {
                v.file
                    .update(cx, |field, cx| field.set_value("file.txt", window, cx));
                v.instructions
                    .update(cx, |field, cx| field.set_value("Change text", window, cx));
            })
        });
        flow.draw();
        let private = !flow.agent_has_started();
        flow.with_window(|_, cx| dialog.update(cx, |v, cx| v.start(cx)));
        flow.draw();
        let start = Instant::now();
        while !flow.agent_has_started() && start.elapsed() < PATIENCE {
            flow.pause(PAUSE).await;
        }
        if stop {
            flow.with_window(|window, cx| dialog.update(cx, |v, cx| v.close(window, cx)));
        }
        while flow.with(|_, _, cx| dialog.read(cx).result.is_none()) && start.elapsed() < PATIENCE {
            flow.pause(PAUSE).await;
        }
        let result = flow.with(|_, _, cx| dialog.read(cx).result.clone());
        if stop {
            flow.check(
                "stopping an agent task leaves the file untouched",
                private
                    && flow.agent_has_started()
                    && matches!(result, Some(Err(_)))
                    && fs::read(path.join("file.txt")).unwrap() == b"before",
                format_args!("{result:?}"),
            );
            flow.pause(Duration::from_millis(350)).await;
        } else {
            flow.draw();
            flow.check(
                "an approved agent task only edits its linked worktree",
                private
                    && result == Some(Ok(()))
                    && git(&path, &["diff"]).contains("+after")
                    && fs::read(repo.join("file.txt")).unwrap() == b"before",
                format_args!("{result:?}"),
            );
            flow.with_window(|window, cx| dialog.update(cx, |v, cx| v.review(window, cx)));
        }
    }
    flow.until("agent worktree review", |this| {
        this.navigation.repo() == Some(&path) && this.selected_repo().is_some()
    })
    .await;
    flow.idle().await;
    flow.draw();
    flow.open_file(Path::new("file.txt"));
    flow.until("reviewable agent diff", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| f.patch_text().is_some())
    })
    .await;
    flow.with(|app, _, cx| app.toggle_review(cx));
    let label = |flow: &mut Flow<'_>| {
        flow.with(|app, _, _| {
            let file = app.navigation.tab().file.as_ref()?;
            app.review_label(&file.source, &file.change)
        })
    };
    let reviewed = label(flow);
    // Windows menolak pemotongan file yang masih dipetakan pembaca diff.
    // Simulasikan editor yang menyimpan melalui penggantian atomik.
    let edit = |text: &str| {
        use std::io::Write as _;
        let mut file = tempfile::NamedTempFile::new_in(&path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
        file.persist(path.join("file.txt")).unwrap();
    };
    edit("updated again");
    flow.reload().await;
    let changed = label(flow);
    flow.check(
        "only the edited worktree file needs review again",
        reviewed == Some("Reviewed") && changed == Some("Changed since review"),
        format_args!("{reviewed:?} to {changed:?}"),
    );
    edit("after");
    flow.reload().await;
    flow.stage(&path).await;
    flow.write(&path, "Reviewed task");
    flow.commit().await;
    flow.open_project(&repo).await;
    flow.with(|this, _, cx| this.show_page(Page::Branches, cx));
    flow.listed().await;
    let source = gitok_core::branches(&repo)
        .unwrap()
        .into_iter()
        .find(|b| b.name == "task")
        .unwrap();
    confirm_merge(flow, source, false).await;
    flow.idle().await;
    flow.check(
        "reviewed agent changes can be committed and merged",
        git(&repo, &["show", "HEAD:file.txt"]) == "after",
        "unexpected result on main",
    );
    flow.with(|this, _, cx| this.choose_agent(None, cx));
    flow.open_project(&repos.root).await;
}

async fn cleanup_branches(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("cleanup");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "a", "base");
    git(&repo, &["branch", "merged"]);
    git(&repo, &["update-ref", "refs/remotes/origin/merged", "HEAD"]);
    flow.open_project(&repo).await;
    let view = flow.with(|app, window, cx| app.cleanup(window, cx).unwrap());
    let start = Instant::now();
    while !flow.with_window(|_, cx| view.update(cx, |v, cx| v.review_named("merged", cx)))
        && start.elapsed() < Duration::from_secs(8)
    {
        flow.pause(PAUSE).await
    }
    flow.draw();
    let before = git(&repo, &["branch", "--list", "merged"]);
    flow.with_window(|window, cx| view.update(cx, |v, cx| v.submit(window, cx)));
    flow.idle().await;
    flow.check(
        "cleanup waits for approval and leaves the remote ref intact",
        !before.is_empty()
            && git(&repo, &["branch", "--list", "merged"]).is_empty()
            && git(&repo, &["rev-parse", "refs/remotes/origin/merged"]) == head(&repo),
        "unexpected branch state",
    );
    flow.pause(Duration::from_millis(350)).await;
    flow.open_project(&repos.root).await;
}

async fn editing_history(flow: &mut Flow<'_>, repos: &Repos) {
    use gitok_core::Operation;
    let repo = repos.beside("editing-history");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "base", "base");
    git(&repo, &["switch", "-qc", "topic"]);
    save(&repo, "topic", "topic");
    let topic = head(&repo);
    git(&repo, &["switch", "-q", "main"]);
    flow.open_project(&repo).await;
    for op in [Operation::CherryPick, Operation::Revert, Operation::Rebase] {
        let oid = match op {
            Operation::CherryPick => topic.clone(),
            Operation::Rebase => {
                save(&repo, "first", "one");
                let start = head(&repo);
                save(&repo, "second", "two");
                start
            }
            _ => head(&repo),
        };
        let commit = gitok_core::commit_by_oid(&repo, &oid).unwrap();
        let dialog = flow.with(|this, window, cx| {
            this.show_page(Page::History, cx);
            this.open_details(commit, None, cx);
            this.preview_history(op, window, cx);
            this.replay_dialog
                .as_ref()
                .and_then(WeakEntity::upgrade)
                .expect("history preview")
        });
        let start = Instant::now();
        while flow.with(|_, _, cx| dialog.read(cx).plan.is_none())
            && start.elapsed() < Duration::from_secs(10)
        {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        flow.with_window(|window, cx| {
            dialog.update(cx, |view, cx| {
                if op == Operation::Rebase {
                    view.order.swap(0, 1);
                }
                view.submit(window, cx);
            })
        });
        flow.idle().await;
        flow.pause(Duration::from_millis(350)).await;
        let ok = match op {
            Operation::CherryPick => repo.join("topic").exists(),
            Operation::Rebase => {
                git(&repo, &["log", "-2", "--format=%s"]).trim() == "Edit first\nEdit second"
            }
            _ => !repo.join("topic").exists(),
        };
        flow.check(op.label(), ok, "history preview failed to apply");
    }
    let base = git(&repo, &["rev-parse", "HEAD^"]);
    let commit = gitok_core::commit_by_oid(&repo, &base).unwrap();
    let dialog = flow.with(|app, window, cx| {
        app.show_page(Page::History, cx);
        app.open_details(commit, None, cx);
        app.preview_history(Operation::Rebase, window, cx);
        app.replay_dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .unwrap()
    });
    let start = Instant::now();
    while flow.with_window(|_, cx| dialog.read(cx).plan.is_none())
        && start.elapsed() < Duration::from_secs(10)
    {
        flow.pause(PAUSE).await
    }
    flow.with_window(|window, cx| {
        dialog.update(cx, |view, cx| {
            view.set_step(
                0,
                gitok_core::RebaseAction::Reword(String::new()),
                window,
                cx,
            );
            view.set_step(1, gitok_core::RebaseAction::Fixup, window, cx);
        })
    });
    flow.draw();
    flow.with_window(|window, cx| dialog.update(cx, |view, cx| view.submit(window, cx)));
    flow.idle().await;
    let log = git(&repo, &["log", "-1", "--format=%s"]);
    flow.check(
        "history preview folds the second change and keeps the first message",
        log == "Edit second"
            && repo.join("first").exists()
            && repo.join("second").exists()
            && git(&repo, &["rev-parse", "HEAD^"])
                == git(&repo, &["rev-parse", &format!("{base}^")]),
        format_args!("{log:?}"),
    );
    flow.pause(Duration::from_millis(350)).await;
    flow.open_project(&repos.root).await;
}

async fn changelists(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("changelists");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "login", "base");
    for name in ["login", "README.md", "other"] {
        fs::write(repo.join(name), "staged").unwrap();
    }
    git(&repo, &["add", "-A"]);
    fs::write(repo.join("login"), "private edit").unwrap();
    fs::write(repo.join("helper"), "new file").unwrap();
    flow.open_project(&repo).await;
    flow.write(&repo, "unrelated draft");
    let initial = git(&repo, &["write-tree"]);
    let view = flow.with(|app, w, cx| app.open_lists(w, cx).unwrap());
    flow.with_window(|w, cx| {
        view.update(cx, |v, cx| {
            for (name, files) in [
                ("Login", &["login", "helper", "README.md"][..]),
                ("Docs", &["README.md"][..]),
            ] {
                v.name.update(cx, |input, cx| input.set_value(name, w, cx));
                v.create(w, cx);
                for path in files {
                    v.assign(Path::new(path), cx);
                }
            }
            v.suggest(cx);
            v.select("Login".into(), cx);
        })
    });
    flow.draw();
    let settings = Settings::load(folders::settings()).0;
    let saved = settings.changelists(&repo, "refs/heads/main");
    flow.check(
        "moving files and grouping unassigned changes preserves manual lists and the index",
        saved.lists.len() == 3
            && saved.lists["Login"].len() == 2
            && saved.lists["Docs"].contains(Path::new("README.md"))
            && settings
                .changelists(&repo, "refs/heads/side")
                .lists
                .is_empty()
            && settings
                .changelists(&repos.root, "refs/heads/main")
                .lists
                .is_empty()
            && git(&repo, &["write-tree"]) == initial,
        format_args!("{saved:?}"),
    );
    flow.with_window(|w, cx| view.update(cx, |v, cx| v.proceed(true, w, cx)));
    flow.idle().await;
    flow.draw();
    flow.check(
        "Stage list adds new files and leaves partially staged files unchanged",
        git(&repo, &["show", ":helper"]) == "new file"
            && git(&repo, &["show", ":login"]) == "staged",
        "unexpected staged content",
    );
    flow.with_window(|w, cx| view.update(cx, |v, cx| v.close(w, cx)));
    for (name, count) in [("Login", 2), ("Docs", 1)] {
        let view = flow.with(|app, w, cx| app.open_lists(w, cx).unwrap());
        flow.with_window(|w, cx| {
            view.update(cx, |v, cx| {
                v.select(name.into(), cx);
                v.proceed(false, w, cx);
            })
        });
        let dialog = flow
            .with(|app, _, _| app.group_dialog.as_ref().and_then(WeakEntity::upgrade))
            .expect("list review");
        let start = Instant::now();
        while flow.with(|_, _, cx| dialog.read(cx).selected(cx).is_empty())
            && start.elapsed() < PATIENCE
        {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        flow.with_window(|w, cx| {
            dialog.update(cx, |v, cx| {
                let selected = v.selected(cx);
                assert_eq!(selected.len(), 1);
                assert_eq!(selected[0].files.len(), count);
                v.edit_message(0, name, w, cx);
                v.submit(w, cx);
            })
        });
        flow.idle().await;
    }
    let log = git(&repo, &["log", "-2", "--format=%s"]);
    let left = git(&repo, &["diff", "--cached", "--name-only"]);
    let draft = flow.message(&repo);
    flow.check(
        "each list creates its own commit and keeps unrelated staging, draft and unstaged edits",
        log.lines().eq(["Docs", "Login"])
            && left == "other"
            && draft == "unrelated draft"
            && git(&repo, &["show", "HEAD:login"]) == "staged"
            && fs::read(repo.join("login")).unwrap() == b"private edit"
            && git(&repo, &["diff", "--name-only", "HEAD^", "HEAD"]) == "README.md",
        format_args!("{log:?} {left:?} {draft:?}"),
    );
    flow.open_project(&repos.root).await;
}

async fn issue_branches(flow: &mut Flow<'_>, repos: &Repos) {
    let mut paths = vec![];
    for slug in ["org/upstream", "user/fork"] {
        let repo = repos.beside(&slug.replace('/', "-"));
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-qb", "main"]);
        save(&repo, "file", "first");
        git(&repo, &["branch", "start"]);
        save(&repo, "file", "second");
        git(
            &repo,
            &[
                "remote",
                "add",
                "upstream",
                &format!("https://github.com/{slug}.git"),
            ],
        );
        let remote = gitok_core::remotes(&repo).unwrap().remove(0);
        flow.open_project(&repo).await;
        let panel = flow.with(|app, window, cx| {
            app.settings.set_hosting_source(&repo, &remote).unwrap();
            app.hosting_panel(
                &remote,
                std::sync::Arc::new(super::hosting::fixture::Fixture),
                gitok_core::Cancel::default(),
                false,
                window,
                cx,
            )
            .unwrap()
        });
        for step in 0..=2 {
            let start = Instant::now();
            while !flow.with_window(|_, cx| {
                if step == 2 {
                    panel.read(cx).bases_ready()
                } else {
                    panel.read(cx).loaded()
                }
            }) && start.elapsed() < PATIENCE
            {
                flow.pause(PAUSE).await
            }
            flow.draw();
            flow.with_window(|window, cx| {
                panel.update(cx, |p, cx| match step {
                    0 => {
                        assert!(p.check_step(0, cx));
                    }
                    1 => p.begin_branch(window, cx),
                    _ => {
                        p.edit_issue_branch(window, cx);
                        p.submit_branch(window, cx);
                    }
                })
            });
        }
        flow.idle().await;
        let branch = git(&repo, &["branch", "--show-current"]);
        let error = flow.error();
        flow.check(
            "issue branch uses the edited name and chosen base",
            branch == "feat/1-edited" && head(&repo) == git(&repo, &["rev-parse", "start"]),
            format_args!("{branch:?} {error}"),
        );
        paths.push((repo, slug));
        flow.pause(Duration::from_millis(350)).await;
    }
    let saved = Settings::load(folders::settings()).0;
    for (repo, slug) in paths {
        let link = saved.linked_issue(&repo, "feat/1-edited");
        flow.check(
            "equal issue numbers retain their original repository",
            link == Some(format!("{slug}#1")) && saved.linked_issue(&repo, "main").is_none(),
            format_args!("{link:?}"),
        );
    }
    flow.open_project(&repos.root).await;
}

async fn guided_message(flow: &mut Flow<'_>, repos: &Repos) {
    guided_templates(flow, repos).await;
    let repo = repos.beside("guided");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "base", "base");
    fs::write(repo.join("base"), "edited").unwrap();
    git(&repo, &["add", "base"]);
    let before = git(&repo, &["write-tree"]);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    flow.open_project(&repo).await;
    flow.write(&repo, "fix: old draft");
    let view = flow.with(|app, window, cx| app.guide(&repo, window, cx).unwrap());
    flow.draw();
    flow.with_window(|window, cx| {
        view.update(cx, |guide, cx| {
            guide.fields[1].update(cx, |input, cx| input.set_value("discard me", window, cx));
            guide.close(window, cx);
        })
    });
    flow.pause(Duration::from_millis(350)).await;
    let draft = flow.message(&repo);
    flow.check(
        "cancel keeps the original draft",
        draft == "fix: old draft",
        format_args!("{draft:?}"),
    );
    let view = flow.with(|app, window, cx| app.guide(&repo, window, cx).unwrap());
    flow.with_window(|window, cx| {
        view.update(cx, |guide, cx| {
            for (field, value) in guide.fields.iter().zip([
                "ui",
                "keep draft",
                "first\nsecond",
                "new input",
                "Refs: #1",
                "8",
            ]) {
                field.update(cx, |input, cx| input.set_value(value, window, cx));
            }
            guide.apply(window, cx);
        })
    });
    flow.draw();
    let draft = flow.message(&repo);
    flow.check(
        "overlong titles cannot replace the draft",
        draft == "fix: old draft",
        format_args!("{draft:?}"),
    );
    flow.with_window(|window, cx| {
        view.update(cx, |guide, cx| {
            guide.fields[5].update(cx, |input, cx| input.set_value("50", window, cx));
            guide.add_author("Ada", "ada@example.org", window, cx);
            guide.add_author("Ada again", "ADA@example.org", window, cx);
            guide.apply(window, cx);
        })
    });
    flow.pause(Duration::from_millis(350)).await;
    let draft = flow.message(&repo);
    let saved = Settings::load(folders::settings()).0;
    flow.check(
        "guide only fills the draft and remembers the repository limit",
        draft == "fix(ui)!: keep draft\n\nfirst\nsecond\n\nBREAKING CHANGE: new input\nRefs: #1\nCo-authored-by: Ada <ada@example.org>"
            && saved.title_limit(&repo) == 50
            && saved.title_limit(&repos.root) == 72
            && head == git(&repo, &["rev-parse", "HEAD"])
            && before == git(&repo, &["write-tree"]),
        format_args!("{draft:?}"),
    );
    let view = flow.with(|app, window, cx| app.guide(&repo, window, cx).unwrap());
    flow.write(&repo, "newer draft");
    flow.with_window(|window, cx| {
        view.update(cx, |guide, cx| {
            guide.apply(window, cx);
            guide.close(window, cx);
        })
    });
    let draft = flow.message(&repo);
    flow.check(
        "guide preserves concurrent edits",
        draft == "newer draft",
        format_args!("{draft:?}"),
    );
    flow.pause(Duration::from_millis(350)).await;
    let view = flow.with(|app, window, cx| app.guide(&repo, window, cx).unwrap());
    flow.with_window(|window, cx| {
        view.update(cx, |guide, cx| {
            for (field, value) in guide.options.iter().zip([
                "ship 🚀, fix",
                "api, ui",
                "release = ship(api,ui): release",
                "PROJ-",
                "^task/([0-9]+)-",
            ]) {
                field.update(cx, |state, cx| state.set_value(value, window, cx));
            }
            guide.configure(cx);
            guide.alias("ship(api,ui): release", window, cx);
        })
    });
    flow.draw();
    flow.with_window(|window, cx| view.update(cx, |guide, cx| guide.apply(window, cx)));
    let saved = Settings::load(folders::settings()).0;
    let draft = flow.message(&repo);
    flow.check(
        "custom types, scope lists, aliases and emoji stay local to the repository",
        draft == "ship(api,ui): 🚀 release"
            && saved.commit_templates(&repo).current().prefix == "PROJ-"
            && saved.commit_templates(&repos.root).current().prefix == "#",
        format_args!("{draft:?}"),
    );
    flow.pause(Duration::from_millis(350)).await;
    git(
        &repo,
        &[
            "remote",
            "add",
            "upstream",
            "https://github.com/example/guide.git",
        ],
    );
    let remote = gitok_core::remotes(&repo).unwrap().remove(0);
    let fake = PathBuf::from(env::var_os(FAKE_PROGRAMS).unwrap())
        .with_file_name(format!("guide-gh{}", env::consts::EXE_SUFFIX));
    let previous = flow.with(|app, _, _| {
        let old = app.settings.github_cli().map(Path::to_owned);
        app.settings.set_github_cli(Some(fake)).unwrap();
        app.settings.set_hosting_source(&repo, &remote).unwrap();
        old
    });
    let view = flow.with(|app, window, cx| app.guide(&repo, window, cx).unwrap());
    for (n, action) in [(7, "Fixes"), (8, "Refs")] {
        flow.with_window(|window, cx| {
            view.read(cx)
                .search_input()
                .update(cx, |state, cx| state.replace_all("#login", window, cx))
        });
        let start = Instant::now();
        while flow.with_window(|_, cx| view.read(cx).result_count()) != 2
            && start.elapsed() < PATIENCE
        {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        flow.with_window(|window, cx| {
            view.update(cx, |guide, cx| {
                if n == 8 {
                    guide.insert_reference(n, "Closes", window, cx)
                }
                guide.insert_reference(n, action, window, cx);
            })
        });
        flow.pause(PAUSE).await;
    }
    flow.with_window(|w, cx| {
        view.read(cx)
            .search_input()
            .update(cx, |field, cx| field.replace_all("@ada", w, cx))
    });
    let start = Instant::now();
    while flow.with_window(|_, cx| view.read(cx).result_count()) != 1 && start.elapsed() < PATIENCE
    {
        flow.pause(PAUSE).await;
    }
    flow.draw();
    flow.with_window(|w, cx| view.update(cx, |guide, cx| guide.pick_author(w, cx)));
    flow.with_window(|window, cx| view.update(cx, |guide, cx| guide.apply(window, cx)));
    let draft = flow.message(&repo);
    flow.check(
        "GitHub search allows closing an issue but only referencing a PR",
        draft == "ship(api,ui): 🚀 release\n\nFixes: #7\nRefs: #8\nCo-authored-by: Ada <42+ada@users.noreply.github.com>",
        format_args!("{draft:?}"),
    );
    flow.with(|app, _, _| app.settings.set_github_cli(previous).unwrap());
    flow.pause(Duration::from_millis(350)).await;
    hook(&repo, "pre-commit", "echo rejected-by-hook >&2; exit 1");
    flow.commit().await;
    let kept = flow.message(&repo);
    let error = flow.error();
    flow.check(
        "a rejecting hook keeps the guided draft and staging for retry",
        kept == draft
            && error.contains("rejected-by-hook")
            && head == git(&repo, &["rev-parse", "HEAD"])
            && before == git(&repo, &["write-tree"]),
        format_args!("{kept:?} {error}"),
    );
    hook(&repo, "pre-commit", "exit 0");
    flow.commit().await;
    let committed = git(&repo, &["log", "-1", "--format=%B"]);
    let cleared = flow.message(&repo);
    flow.check(
        "explicit retry commits the reviewed message once",
        committed.trim_end() == draft
            && cleared.is_empty()
            && git(&repo, &["rev-parse", "HEAD^"]) == head,
        format_args!("{committed:?} {cleared:?}"),
    );
    flow.write(&repo, "");
    flow.pause(Duration::from_millis(350)).await;
    flow.open_project(&repos.root).await;
}

async fn guided_templates(flow: &mut Flow<'_>, repos: &Repos) {
    use crate::settings::TemplateId;
    let repo = repos.beside("templates");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "base", "base");
    fs::write(repo.join("README.md"), "new docs").unwrap();
    git(&repo, &["add", "README.md"]);
    flow.open_project(&repo).await;
    flow.write(
        &repo,
        "fix(api): keep draft\n\nDetails\n\nRefs: #1\nCo-authored-by: Ada <ada@example.org>",
    );
    let view = flow.with(|app, window, cx| app.guide(&repo, window, cx).unwrap());
    flow.with_window(|window, cx| {
        view.update(cx, |guide, cx| {
            guide.select_template(TemplateId::Plain, window, cx);
            guide.select_template(TemplateId::Gitmoji, window, cx);
            guide.begin_edit(window, cx);
            guide
                .copy_name
                .update(cx, |input, cx| input.set_value("plain", window, cx));
            guide.configure(cx);
        })
    });
    flow.draw();
    flow.with_window(|window, cx| {
        view.update(cx, |guide, cx| {
            guide
                .copy_name
                .update(cx, |input, cx| input.set_value("Release", window, cx));
            guide.options[3].update(cx, |input, cx| input.set_value("REL-", window, cx));
            guide.configure(cx);
            guide.toggle_auto_template(cx);
        })
    });
    flow.draw();
    flow.with_window(|window, cx| view.update(cx, |guide, cx| guide.apply(window, cx)));
    flow.pause(Duration::from_millis(350)).await;
    let saved = Settings::load(folders::settings()).0;
    let templates = saved.commit_templates(&repo);
    let draft = flow.message(&repo);
    flow.check(
        "switching templates preserves the scope and trailers and saves a separate named copy",
        draft
            == "🐛 (api): keep draft\n\nDetails\n\nRefs: #1\nCo-authored-by: Ada <ada@example.org>"
            && templates.selected == TemplateId::Named("Release".into())
            && templates.current().prefix == "REL-"
            && templates.ids().count() == 4
            && saved.auto_template(&repo) == Some(templates.current())
            && saved.auto_template(&repos.root).is_none()
            && saved.commit_templates(&repos.root).selected == TemplateId::Czg,
        format_args!("{draft:?} {templates:?}"),
    );
    let view = flow.with(|app, window, cx| app.guide(&repo, window, cx).unwrap());
    flow.with_window(|window, cx| {
        view.update(cx, |guide, cx| {
            guide.select_template(TemplateId::Gitmoji, window, cx);
            assert_eq!(guide.template.prefix, "#");
            guide.select_template(TemplateId::Plain, window, cx);
            guide.toggle_auto_template(cx);
            guide.close(window, cx);
        })
    });
    flow.pause(Duration::from_millis(350)).await;
    let unchanged = flow.message(&repo);
    flow.check(
        "cancel preserves both the saved selection and the original draft",
        unchanged == draft
            && Settings::load(folders::settings())
                .0
                .commit_templates(&repo)
                == templates,
        format_args!("{unchanged:?}"),
    );
    flow.with(|app, window, cx| app.auto_commit(repo.clone(), None, window, cx));
    flow.idle().await;
    let generated = flow.message(&repo);
    flow.check(
        "local Auto Commit uses the selected template and preserves the issue decision once",
        generated.starts_with("📝 ")
            && generated.ends_with("README.md\n\nRefs: #1\nCo-authored-by: Ada <ada@example.org>")
            && generated.matches("Refs: #1").count() == 1,
        format_args!("{generated:?}"),
    );
    flow.agent_answers(Duration::ZERO, 0, "docs(api): update examples");
    flow.with(|app, window, cx| app.auto_commit(repo.clone(), Some(Agent::Claude), window, cx));
    flow.idle().await;
    let generated = flow.message(&repo);
    let input = fs::read_to_string(flow.agent.with_extension("input")).unwrap_or_default();
    flow.check(
        "agent results use the repository format locally without sending template details",
        generated == "📝 (api): update examples\n\nRefs: #1\nCo-authored-by: Ada <ada@example.org>"
            && input.contains("Conventional Commits")
            && !input.contains("REL-")
            && !input.contains("Release"),
        format_args!("{generated:?}"),
    );
    flow.write(&repo, "🐛 (api): keep draft\n\nDetails\n\nRefs: #1");
    let view = flow.with(|app, window, cx| app.guide(&repo, window, cx).unwrap());
    flow.with_window(|window, cx| {
        view.update(cx, |guide, cx| {
            guide.select_template(TemplateId::Plain, window, cx);
            guide.toggle_auto_template(cx);
        })
    });
    flow.draw();
    flow.with_window(|window, cx| view.update(cx, |guide, cx| guide.apply(window, cx)));
    let draft = flow.message(&repo);
    let saved = Settings::load(folders::settings())
        .0
        .commit_templates(&repo);
    flow.check(
        "plain omits the header without losing the named template, body or footer",
        draft == "keep draft\n\nDetails\n\nRefs: #1"
            && saved.selected == TemplateId::Plain
            && !saved.use_for_auto_commit
            && saved.ids().any(|id| id == templates.selected),
        format_args!("{draft:?} {saved:?}"),
    );
    flow.pause(Duration::from_millis(350)).await;
    flow.write(&repo, "fix(api): keep prefix once\n\nRefs: #1");
    let view = flow.with(|app, window, cx| app.guide(&repo, window, cx).unwrap());
    flow.with_window(|window, cx| {
        view.update(cx, |guide, cx| {
            guide.select_template(TemplateId::Czg, window, cx);
            guide.apply(window, cx);
        })
    });
    let draft = flow.message(&repo);
    flow.check(
        "switching a preformatted plain draft to czg does not repeat the prefix",
        draft == "fix(api): keep prefix once\n\nRefs: #1",
        format_args!("{draft:?}"),
    );
    flow.write(&repo, "");
    flow.pause(Duration::from_millis(350)).await;
}

async fn commit_groups(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("groups");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "base", "base");
    for name in ["a.txt", "b.txt", "README.md", "test/example"] {
        let path = repo.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "staged").unwrap();
    }
    git(&repo, &["add", "-A"]);
    fs::write(repo.join("a.txt"), "unstaged").unwrap();
    flow.open_project(&repo).await;
    let options = flow.with(|this, window, cx| {
        this.open_settings(cx);
        this.message_options(window, cx);
        this.message_dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .expect("message preferences")
    });
    flow.draw();
    flow.with_window(|window, cx| {
        options.update(cx, |view, cx| {
            view.style.indonesian = true;
            view.style.conventional = true;
            view.instructions
                .update(cx, |input, cx| input.set_value("Keep it short", window, cx));
            view.save(window, cx);
        })
    });
    flow.pause(Duration::from_millis(350)).await;
    flow.draw();
    let saved = Settings::load(folders::settings()).0;
    let style = saved.messages();
    flow.check(
        "message language, convention and instructions survive reloading settings",
        style.indonesian && style.conventional && style.instructions == "Keep it short",
        format_args!("{style:?}"),
    );
    flow.with(|this, _, cx| {
        this.close_settings(cx);
    });
    flow.draw();
    let view = flow.with(|this, window, cx| {
        this.group_staged(window, cx);
        this.group_dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .expect("groups")
    });
    let start = Instant::now();
    while flow.with(|_, _, cx| view.read(cx).selected(cx).is_empty()) && start.elapsed() < PATIENCE
    {
        flow.pause(PAUSE).await;
    }
    flow.draw();
    let count = flow.with(|_, window, cx| {
        view.update(cx, |dialog, cx| {
            let before = dialog.selected(cx);
            let count = before.len();
            assert_eq!(before[1].message, "docs: Tambah README.md");
            dialog.edit_message(0, "First group", window, cx);
            dialog.move_file(before[0].files[1], None, window, cx);
            dialog.move_file(before[2].files[0], Some(1), window, cx);
            assert_eq!(dialog.selected(cx)[1].message, "chore: Perbarui 2 file");
            count
        })
    });
    flow.draw();
    flow.with_window(|window, cx| view.update(cx, |dialog, cx| dialog.submit(window, cx)));
    flow.idle().await;
    let left = git(&repo, &["diff", "--cached", "--name-only"]);
    let log = git(&repo, &["log", "--format=%s"]);
    let error = flow.error();
    flow.check(
        "grouped commits keep skipped files staged and preserve partial edits",
        count == 3
            && log.lines().count() == 3
            && log.lines().nth(1) == Some("First group")
            && left == "b.txt"
            && git(&repo, &["show", "HEAD:a.txt"]) == "staged"
            && fs::read(repo.join("a.txt")).unwrap() == b"unstaged",
        format_args!("{log:?} left {left} error {error}"),
    );
    flow.with(|this, _, _| this.settings.set_messages(Default::default()).unwrap());
    flow.open_project(&repos.root).await;
}

async fn code_review(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = &repos.core_repo;
    flow.select(repo);
    let path = repo.join("a.txt");
    let original = fs::read(&path).unwrap();
    fs::write(&path, "review this\n").unwrap();
    flow.reload().await;
    flow.write(repo, "keep this draft");
    let before = git(repo, &["status", "--porcelain"]);
    let index = git(repo, &["write-tree"]);
    flow.agent_answers(Duration::ZERO, 0, "2|Check this change");
    let style = remove_agent(flow, repos);
    flow.with(|this, window, cx| this.auto_commit(repo.clone(), this.settings.agent(), window, cx));
    flow.idle().await;
    let error = flow.error();
    let draft = flow.message(repo);
    let offers = flow.with(|this, _, _| {
        matches!(this.notice.as_ref().map(|n| &n.kind),
        Some(notice::Kind::NoMessage(path)) if path == repo)
    });
    flow.check(
        "a missing agent keeps the draft and offers a local message",
        offers
            && draft == "keep this draft"
            && error.contains("deleted-claude")
            && !flow.agent_has_started(),
        &error,
    );
    let dialog = flow.with(|this, window, cx| {
        this.code_review(window, cx);
        let dialog = this
            .code_review_dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .unwrap();
        dialog.update(cx, |view, cx| view.start(cx));
        dialog
    });
    let started = Instant::now();
    while flow.with(|_, _, cx| dialog.read(cx).result.is_none()) && started.elapsed() < PATIENCE {
        flow.pause(PAUSE).await;
    }
    flow.draw();
    let result = flow.with(|this, window, cx| {
        this.settings.set_messages(style).unwrap();
        dialog.update(cx, |view, cx| {
            view.close(window, cx);
            view.result.take()
        })
    });
    let draft = flow.message(repo);
    flow.check(
        "a missing agent stops review before sending data",
        matches!(&result, Some(Err(e)) if e.contains("deleted-claude"))
            && !flow.agent_has_started()
            && draft == "keep this draft"
            && git(repo, &["write-tree"]) == index
            && git(repo, &["status", "--porcelain"]) == before,
        format_args!("{result:?}"),
    );
    drop(dialog);
    flow.pause(Duration::from_millis(350)).await;
    let dialog = flow.with(|this, window, cx| {
        this.settings.set_agent(Some(Agent::Claude)).unwrap();
        this.code_review(window, cx);
        this.code_review_dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .expect("review dialog")
    });
    flow.draw();
    let private = !flow.agent_has_started();
    flow.with(|_, _, cx| dialog.update(cx, |view, cx| view.start(cx)));
    let start = Instant::now();
    while flow.with(|_, _, cx| dialog.read(cx).result.is_none()) && start.elapsed() < PATIENCE {
        flow.pause(PAUSE).await;
    }
    flow.draw();
    let result = flow.with(|_, window, cx| {
        dialog.update(cx, |view, cx| {
            view.close(window, cx);
            view.result.take()
        })
    });
    let shown = matches!(&result, Some(Ok(review)) if review.findings.len()==1 && review.findings[0].path.as_ref() == Path::new("a.txt") && review.findings[0].line==1 && !review.findings[0].removed);
    let draft = flow.message(repo);
    flow.check(
        "code review waits for confirmation and preserves the draft, index and worktree",
        private
            && shown
            && draft == "keep this draft"
            && git(repo, &["write-tree"]) == index
            && git(repo, &["status", "--porcelain"]) == before
            && fs::read(&path).unwrap() == b"review this\n",
        format_args!("{result:?}"),
    );
    drop(dialog);
    flow.write(repo, "");
    flow.with(|this, _, cx| this.choose_agent(None, cx));
    fs::write(&path, original).unwrap();
    flow.reload().await;
    flow.pause(Duration::from_millis(300)).await;
}

async fn worktree(flow: &mut Flow<'_>, repos: &Repos) {
    let root = &repos.root;
    let before = head(root);
    flow.select(root);
    flow.with(|this, _, cx| this.show_page(Page::Worktrees, cx));
    flow.listed().await;
    flow.with(|this, window, cx| {
        this.worktree_name
            .update(cx, |input, cx| input.set_value("side", window, cx));
        this.create_worktree(window, cx);
    });
    // Notifikasi berakhir setelah empat detik. Pembacaan ulang daftar
    // worktree dapat memakan waktu lebih lama saat mesin sedang sibuk.
    flow.until("worktree creation", |this| this.operations.is_idle())
        .await;
    let result = flow.done();
    flow.idle().await;
    flow.until("both worktrees", |this| {
        matches!(&this.navigation.tab().listing, Some(Ok(Listing::Worktrees(all))) if all.entries.len() == 2)
    })
    .await;
    flow.until("the worktree notification to expire", |this| {
        this.done.is_none()
    })
    .await;
    flow.check(
        "successful operations are announced briefly",
        result == Some((Place::Footer, "Created worktree for side".into())),
        format_args!("{result:?}"),
    );
    let path = flow.with(|this, _, _| match &this.navigation.tab().listing {
        Some(Ok(Listing::Worktrees(all))) => {
            let mut other = all.entries.iter().filter(|one| !one.is_current);
            other.next().map(|one| one.path.clone())
        }
        _ => None,
    });
    let path = path.expect("new worktree");
    let target = path.clone();
    flow.with(|this, window, cx| this.open_worktree(target, window, cx));
    flow.until("the new worktree", |this| {
        this.navigation.repo() == Some(&path) && this.selected_repo().is_some()
    })
    .await;
    fs::write(path.join("side.txt"), "content\n").expect("test file");
    flow.reload().await;
    flow.stage(&path).await;
    flow.write(&path, "From worktree");
    flow.commit().await;
    let subject = git(&path, &["log", "-1", "--format=%s"]);
    let branch = git(&path, &["branch", "--show-current"]);
    flow.check(
        "a new worktree has its own branch and commits",
        subject == "From worktree" && branch == "side" && head(root) == before,
        format_args!("{subject:?} on {branch:?}"),
    );
    flow.open_project(root).await;
    let was_listed = flow.projects().contains(&project_name(&path));
    let removal = Action::RemoveWorktree(path.clone());
    flow.with(|this, window, cx| this.act_here(Some(removal), window, cx));
    flow.idle().await;
    let (projects, error) = (flow.projects(), flow.error());
    flow.check(
        "a removed worktree also leaves the project list",
        was_listed && !projects.contains(&project_name(&path)) && !path.exists(),
        format_args!("listed {was_listed}, then {projects:?}, error {error:?}"),
    );
}

/// Pull lalu push, sedangkan remote dan repo ini sama-sama punya commit baru.
async fn sync(flow: &mut Flow<'_>, repos: &Repos) {
    let (auth, friend) = (&repos.auth, repos.beside("friend"));
    save(&friend, "friend.txt", "from friend\n");
    git(&friend, &["push", "--quiet"]);
    save(auth, "here.txt", "from here\n");
    flow.reload().await;
    flow.select(auth);
    flow.with(|app, window, cx| {
        app.show_page(Page::Changes, cx);
        app.act_here(Some(Action::Fetch), window, cx);
    });
    flow.idle().await;
    let refs = git(auth, &["show-ref"]);
    let upstream = flow.status(auth).branch.upstream.unwrap();
    let recorded = flow.with(|app, _, _| {
        let fetching = &app.project.fetching;
        fetching
            .last_fetch(auth, &upstream, None)
            .starts_with("Fetched")
            && fetching.last_fetch(auth, "another/main", None) == "Last fetch unknown"
    });
    flow.check(
        "fetch time belongs to the fetched branch only",
        recorded,
        upstream,
    );
    for (control, oid, text) in [
        (INCOMING, head(&friend), "from friend"),
        (OUTGOING, head(auth), "from here"),
    ] {
        flow.click_control(control);
        flow.listed().await;
        flow.draw();
        let found = flow.with(|app, _, cx| {
            let Some(Ok(Listing::History { rows, .. })) = &app.navigation.tab().listing else {
                return false;
            };
            let Some(commit) = rows.iter().find_map(|row| match row {
                HistoryRow::Commit(c) if c.oid == oid => Some(c.clone()),
                _ => None,
            }) else {
                return false;
            };
            app.open_details(commit, None, cx);
            true
        });
        flow.check(
            "preview opens the expected commit without pulling or pushing",
            found && git(auth, &["show-ref"]) == refs,
            &oid,
        );
        if found {
            flow.until("preview commit details", |app| {
                app.navigation
                    .tab()
                    .commit
                    .as_ref()
                    .is_some_and(|c| c.details.is_some())
            })
            .await;
            flow.with(|app, _, cx| {
                let opened = app.navigation.tab().commit.as_ref().unwrap();
                let change = opened.details.as_ref().unwrap().as_ref().unwrap().changes[0].clone();
                app.open_file(Source::Commit(opened.commit.clone()), change, cx);
            });
            flow.until("preview patch", |app| {
                app.navigation
                    .tab()
                    .file
                    .as_ref()
                    .is_some_and(|f| f.patch_text().is_some())
            })
            .await;
            let correct = flow.with(|app, _, _| {
                app.navigation
                    .tab()
                    .file
                    .as_ref()
                    .unwrap()
                    .patch_text()
                    .unwrap()
                    .contains(text)
            });
            flow.check("preview diff uses the selected commit", correct, text);
        }
        flow.with(|app, _, cx| app.show_page(Page::Changes, cx));
    }
    flow.sync().await;
    let (error, remote) = (flow.error(), head(&repos.beside("auth.git")));
    flow.check(
        "Sync brings both sides together",
        error.is_empty() && remote == head(auth) && auth.join("friend.txt").exists(),
        format_args!("error {error:?}"),
    );
}

async fn check_failed_push(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = &repos.auth;
    let remote = repos.beside("auth.git");
    let hook = remote.join("hooks/pre-receive");
    let old = head(&remote);
    flow.select(repo);
    flow.with(|app, _, cx| app.show_page(Page::Changes, cx));
    git(repo, &["config", "push.default", "matching"]);
    flow.reload().await;
    let local = head(repo);
    let blocked = flow.with(|app, _, _| {
        let status = app.selected_repo().unwrap().status().unwrap();
        let sync = Action::Pull {
            branch: "main".into(),
            strategy: app.settings.pull().strategy(),
            then_push: Some(status.branch.push_config.clone()),
        };
        app.refusal_of(repo, &sync) == Some("Review the push destination before syncing")
    });
    flow.click_control(REVIEW_PUSH);
    let reviewed = flow.with(|app, _, _| app.navigation.page() == Page::Remotes);
    flow.check(
        "ambiguous Push opens Remotes and blocks Sync before Pull",
        blocked && reviewed && head(repo) == local && head(&remote) == old,
        format_args!("blocked {blocked}, reviewed {reviewed}"),
    );
    git(repo, &["config", "--unset", "push.default"]);
    flow.with(|app, _, cx| app.show_page(Page::Changes, cx));
    fs::write(repo.join("receipt.txt"), "verify\n").unwrap();
    flow.reload().await;
    flow.stage(repo).await;
    flow.write(repo, "Verify receipt");
    let before = head(repo);
    gitok_core::set_git_program(Some(repos.beside("git-moved")));
    flow.commit().await;
    let paused = flow.with(|app, window, cx| {
        let paused = !app.git_ready() && app.activity.last_failed(repo, "commit");
        app.probe_git(true, window, cx);
        paused
    });
    flow.idle().await;
    let staged = flow.status(repo).staged.len();
    let draft = flow.message(repo);
    flow.check(
        "Git recovery after interrupted Commit keeps HEAD, staging, draft and Activity",
        paused && staged == 1 && head(repo) == before && draft == "Verify receipt",
        format_args!("paused {paused}, staged {staged}"),
    );
    flow.commit().await;
    flow.reload().await;
    let target = flow.status(repo).branch.push_target().unwrap();
    gitok_core::set_git_program(Some(repos.beside("git-moved")));
    flow.with(|app, window, cx| app.act(repo.clone(), Action::Push(target.clone()), window, cx));
    flow.idle().await;
    flow.click_control(GIT_SETTINGS);
    let paused = flow.with(|app, window, cx| {
        let paused =
            !app.git_ready() && app.activity.last_failed(repo, "push") && app.preferences.is_some();
        app.reset_git_program(window, cx);
        paused
    });
    flow.idle().await;
    let recovered = flow.with(|app, _, cx| {
        app.close_settings(cx);
        app.git_ready()
            && matches!(
                app.notice.as_ref().map(|n| &n.kind),
                Some(notice::Kind::Operation { push: Some(_), .. })
            )
    });
    flow.check(
        "Use PATH after interrupted Push keeps Check remote without repeating Push",
        paused && recovered && head(&remote) == old,
        format_args!("paused {paused}, recovered {recovered}"),
    );
    write_hook(&hook, "echo refused >&2; exit 1");
    flow.with(|app, window, cx| app.act(repo.clone(), Action::Push(target.clone()), window, cx));
    flow.select(&repos.core_repo);
    flow.idle().await;
    fs::remove_file(hook).unwrap();
    let summary = |app: &Gitok| {
        let notice::Kind::Operation {
            push: Some(check), ..
        } = &app.notice.as_ref()?.kind
        else {
            return None;
        };
        (!check.checking()).then(|| check.summary())
    };
    let failed = flow.with(|app, window, cx| {
        let failed = app.notice.clone();
        app.check_remote(window, cx);
        app.notice = Some("Newer message".to_owned().into());
        failed
    });
    flow.pause(Duration::from_millis(400)).await;
    let kept = flow.error() == "Newer message";
    flow.with(|app, window, cx| {
        app.notice = failed;
        app.check_remote(window, cx);
    });
    flow.until("the missing remote commit", |app| summary(app).is_some())
        .await;
    let missing = flow.with(|app, _, _| summary(app).unwrap());
    flow.check(
        "Check remote reads the server without replaying Push or replacing newer notices",
        kept && missing.contains("not found") && head(&remote) == old,
        format_args!("{missing}"),
    );
    let shown = flow.with(|app, _, _| {
        app.health_lines(repo)
            .iter()
            .any(|line| line.contains("Commit not found"))
    });
    flow.check(
        "Repository Health shows the same missing Push receipt",
        shown,
        &missing,
    );
    flow.click_control(COMPARE_PUSH);
    flow.until("comparison from the failed push", |app| {
        app.navigation
            .tab()
            .commit
            .as_ref()
            .is_some_and(|c| c.comparison.is_some() && c.details.is_some())
    })
    .await;
    let correct = flow.with(|app, _, cx| {
        let pair = &app
            .navigation
            .tab()
            .commit
            .as_ref()
            .unwrap()
            .comparison
            .as_ref()
            .unwrap()
            .pair;
        let correct = app.navigation.repo() == Some(repo)
            && pair.before().oid == old
            && pair.after().oid == target.commit;
        app.close_commit(cx);
        correct
    });
    flow.check(
        "one click compares the failed push in its original repository",
        correct && head(&remote) == old,
        "wrong repo, revisions or remote changed",
    );
    flow.with(|app, window, cx| app.show_problem(repo.clone(), window, cx));
    // Server menerima commit tetapi tracking ref lokal masih lama.
    git(
        repo,
        &["push", "--quiet", remote.to_str().unwrap(), &target.branch],
    );
    if env::var_os("GITOK_CHECK_HEALTH").is_some() {
        let url = git(repo, &["remote", "get-url", "origin"]);
        flow.slow_down_by(Duration::from_secs(2), &["ls-remote --heads"]);
        flow.with(|app, window, cx| app.check_remote(window, cx));
        flow.slow_started().await;
        git(
            repo,
            &[
                "remote",
                "set-url",
                "origin",
                repos.beside("core.git").to_str().unwrap(),
            ],
        );
        flow.slow_finished().await;
        flow.until("the changed push target", |app| summary(app).is_some())
            .await;
        let stale = flow.with(|app, _, _| {
            !app.confirmed_pushes.contains_key(repo)
                && app
                    .health_lines(repo)
                    .iter()
                    .any(|line| line.contains("Push status unknown"))
        });
        flow.check(
            "A changed destination cannot confirm a delayed Push receipt",
            stale,
            "stale remote check",
        );
        git(repo, &["remote", "set-url", "origin", &url]);
    }
    flow.with(|app, window, cx| app.check_remote(window, cx));
    flow.until("confirmed push", |app| summary(app).is_some())
        .await;
    let (found, blocked) = flow.with(|app, _, _| {
        (
            summary(app).unwrap(),
            app.refusal_of(repo, &Action::Push(target.clone())),
        )
    });
    flow.check(
        "confirmed Push is not offered twice",
        found.contains("Commit found") && blocked == Some("Commit already confirmed on the remote"),
        format_args!("{found}, {blocked:?}"),
    );
    git(repo, &["fetch", "--quiet", "origin"]);
    flow.reload().await;
}

async fn overwrite_review(flow: &mut Flow<'_>, repos: &Repos) {
    let source = repos.beside("overwrite-source");
    let repo = repos.beside("overwrite-local");
    fs::create_dir(&source).unwrap();
    git(&source, &["init", "--initial-branch=main"]);
    save(&source, "base.txt", "base\n");
    git(&source, &["clone", "--quiet", ".", repo.to_str().unwrap()]);
    save(&source, "incoming.txt", "incoming\n");
    git(&repo, &["fetch", "origin"]);
    git(&repo, &["branch", "feature", "origin/main"]);
    let before = head(&repo);
    let path = Path::new("incoming.txt");
    fs::write(repo.join(path), "keep this draft\n").unwrap();
    flow.open_project(&repo).await;
    flow.write(&repo, "Unfinished work");
    for area in [Area::Unstaged, Area::Staged] {
        let action = if area == Area::Staged {
            flow.stage(&repo).await;
            Action::Pull {
                branch: "main".into(),
                strategy: None,
                then_push: None,
            }
        } else {
            let branch = gitok_core::branches(&repo)
                .unwrap()
                .into_iter()
                .find(|b| b.name == "feature")
                .unwrap();
            Action::Switch(branch)
        };
        flow.with(|app, window, cx| {
            app.show_page(Page::History, cx);
            app.act_here(Some(action), window, cx);
        });
        flow.idle().await;
        let error = flow.error();
        flow.click_control(REVIEW_LOCAL);
        let opened = flow.with(|app, _, _| {
            app.navigation.page() == Page::Changes
                && app
                    .navigation
                    .tab()
                    .file
                    .as_ref()
                    .is_some_and(|f| f.source == Source::Area(area) && f.change.path == path)
        });
        let draft = flow.message(&repo);
        flow.check(
            "Review changes opens the affected local file without switching, pulling or stashing",
            opened
                && head(&repo) == before
                && git(&repo, &["branch", "--show-current"]) == "main"
                && git(&repo, &["stash", "list"]).is_empty()
                && draft == "Unfinished work"
                && fs::read_to_string(repo.join(path)).unwrap() == "keep this draft\n",
            format_args!("{area:?}, opened {opened}, {error:?}"),
        );
    }
    flow.open_project(&repos.root).await;
}

async fn sync_with_conflicts(flow: &mut Flow<'_>, repos: &Repos) {
    let (auth, friend) = (&repos.auth, repos.beside("friend"));
    git(&friend, &["pull", "--quiet"]);
    save(&friend, "a.txt", "remote version\n");
    git(&friend, &["push", "--quiet"]);
    save(auth, "a.txt", "local version\n");
    flow.reload().await;
    let remote = head(&repos.beside("auth.git"));
    flow.start_sync();
    flow.select(&repos.core_repo);
    flow.idle().await;
    let (message, error) = (flow.message(auth), flow.error());
    let conflicts = flow.status(auth).conflicts;
    let sidebar = flow.with(|app, _, _| app.sidebar_conflicts(auth));
    flow.check(
        "a conflict stops Sync before anything is pushed",
        conflicts.len() == 1
            && sidebar == Some((1, 1))
            && message.starts_with("Merge")
            && !error.is_empty()
            && head(&repos.beside("auth.git")) == remote,
        format_args!("{conflicts:?}, {message:?}, error {error:?}"),
    );

    flow.click_control(RESOLVE_CONFLICT);
    let resolver = flow.with(|this, _, _| {
        assert_eq!(this.navigation.repo(), Some(auth));
        assert_eq!(
            this.navigation.tab().file.as_ref().unwrap().change.path,
            conflicts[0].path
        );
        this.resolver
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .expect("resolver")
    });
    let start = Instant::now();
    while flow.with(|_, _, cx| resolver.read(cx).conflict.is_none()) && start.elapsed() < PATIENCE {
        flow.pause(PAUSE).await;
    }
    flow.draw();
    flow.with_window(|window, cx| {
        resolver.update(cx, |view, cx| {
            view.editor.update(cx, |input, cx| {
                input.set_value("combined version\n", window, cx)
            });
            view.compare(false, cx);
        })
    });
    let start = Instant::now();
    while flow.with(|_, _, cx| resolver.read(cx).preview.is_none()) && start.elapsed() < PATIENCE {
        flow.pause(PAUSE).await;
    }
    flow.draw();
    let preview = flow.with_window(|window, cx| {
        resolver.update(cx, |view, cx| {
            let preview = view.preview.as_ref().is_some_and(|(_, patch, _)| {
                patch.contains("-local version") && patch.contains("+combined version")
            });
            view.editor
                .update(cx, |input, cx| input.set_value("different", window, cx));
            view.submit(window, cx);
            preview
        })
    });
    let still_unmerged = !git(auth, &["ls-files", "-u"]).is_empty();
    flow.with_window(|window, cx| {
        resolver.update(cx, |view, cx| {
            view.editor.update(cx, |input, cx| {
                input.set_value("combined version\n", window, cx)
            });
            view.submit(window, cx);
        })
    });
    flow.idle().await;
    flow.check(
        "the resolver requires a matching preview before staging",
        preview && still_unmerged && git(auth, &["show", ":a.txt"]) == "combined version",
        format_args!("preview {preview}, unmerged before approval {still_unmerged}"),
    );
    flow.idle().await;
    flow.commit().await;
    let parents = git(auth, &["log", "-1", "--format=%p"]);
    flow.sync().await;
    let error = flow.error();
    let sidebar = flow.with(|app, _, _| app.sidebar_conflicts(auth));
    flow.check(
        "resolving the conflict finishes the merge",
        parents.split(' ').count() == 2
            && sidebar == Some((0, 0))
            && error.is_empty()
            && head(&repos.beside("auth.git")) == head(auth),
        format_args!("parents {parents:?}, error {error:?}"),
    );
}

/// Submodule dikirim lebih dulu, supaya induknya tidak menunjuk ke commit yang
/// belum ada di remote.
async fn push_all(flow: &mut Flow<'_>, repos: &Repos) {
    let remotes = ["auth.git", "core.git", "app.git"].map(|name| repos.beside(name));
    let order = repos.beside("order");
    for remote in &remotes {
        let name = remote.file_name().unwrap_or_default().display();
        let script = format!("echo {name} >> ../order");
        write_hook(&remote.join("hooks/post-receive"), &script);
    }
    save(&repos.auth, "end.txt", "end\n");
    git(&repos.root, &["add", "libs"]);
    git(
        &repos.root,
        &["commit", "--quiet", "-m", "Record submodules"],
    );
    flow.reload().await;
    flow.select(&repos.auth);

    // Proyek lain juga punya sesuatu untuk dikirim. Tombol lama tidak
    // boleh menjalankan Push All di sana.
    let other = repos.beside("initial-core");
    save(&other, "own.txt", "not pushed\n");
    let before = remotes.each_ref().map(|remote| head(remote));
    let refuse = remotes[0].join("hooks/pre-receive");
    write_hook(
        &refuse,
        "sleep 1; echo rejected by remote ghp_batchSecret >&2; exit 1",
    );
    flow.with(|this, window, cx| this.run_all(&repos.root, super::notice::Batch::Push, window, cx));
    flow.select(&repos.root);
    let progress = flow.progress(&repos.auth).await;
    let turn = flow.with(|this, _, _| {
        let (_, turn) = this.operations.pushing_all()?;
        Some(turn.to_string())
    });
    flow.open_project(&other).await;
    let retained = flow.with(|this, window, cx| {
        let targets = this.push_all_targets();
        this.run_all(&repos.root, super::notice::Batch::Push, window, cx);
        this.batch_failure
            .as_ref()
            .is_some_and(|failure| failure.project == repos.root && failure.repo == repos.auth)
            && this.operations.is_idle()
            && targets.len() == 1
            && targets[0].0 == other
    });
    flow.with(|this, window, cx| this.show_job(&repos.root, &repos.auth, window, cx));
    flow.idle().await;
    let returned = flow.with(|this, _, _| this.navigation.repo() == Some(&repos.auth));
    flow.check(
        "a failed Push all still belongs to its original project",
        retained && returned,
        format_args!("kept {retained}, returned {returned}"),
    );
    // Kegagalannya harus tetap terlihat, dan menyebut repo yang gagal.
    flow.select(&repos.core_repo);
    flow.with(|this, _, cx| this.show_page(Page::History, cx));
    flow.with(|this, _, cx| this.open_settings(cx));
    flow.draw();
    flow.with(|this, _, cx| {
        this.close_settings(cx);
        this.show_page(Page::Changes, cx);
    });
    let (error, done) = (flow.error(), flow.done());
    let sent = remotes.each_ref().map(|remote| head(remote));
    flow.check(
        "a refused push stops the repositories after it",
        error.contains("auth")
            && error.contains("rejected by remote")
            && error.contains("Not pushed yet")
            && before[2] == sent[2],
        format_args!("error {error:?}"),
    );
    flow.check(
        "Push all counts its repositories, and keeps the failure in sight",
        progress == "Pushing..."
            && turn.as_deref() == Some("1 of 3")
            && error.contains("(1 of 3)")
            && done.is_none(),
        format_args!("{progress:?}, turn {turn:?}, error {error:?}, done {done:?}"),
    );

    flow.with(|app, window, cx| {
        app.batch_failure.as_mut().unwrap().expanded = true;
        app.check_batch_remote(window, cx);
    });
    flow.draw();
    flow.until("Push all receipt", |app| {
        app.batch_failure
            .as_ref()
            .and_then(|f| f.push.as_ref())
            .is_some_and(|check| !check.checking())
    })
    .await;
    let summary = flow.with(|app, _, _| {
        app.batch_failure
            .as_ref()
            .unwrap()
            .push
            .as_ref()
            .unwrap()
            .summary()
    });
    flow.check(
        "Push all checks the failed destination without resending or leaking hook tokens",
        summary.contains("not found")
            && !error.contains("batchSecret")
            && error.contains("[hidden]")
            && before == remotes.each_ref().map(|remote| head(remote)),
        format_args!("{summary}"),
    );

    fs::remove_file(refuse).expect("test hook");
    // Kembali ke proyek yang gagal juga mempertahankan repo lain di sidebar.
    // Keluarkan repo itu agar percobaan ulang hanya menyasar tiga repo awal.
    flow.with(|this, window, cx| this.close_repository(&other, window, cx));
    flow.idle().await;
    flow.with(|this, window, cx| this.run_all(&repos.root, super::notice::Batch::Push, window, cx));
    flow.idle().await;
    let (error, done) = (flow.error(), flow.done());
    let sent = remotes.each_ref().map(|remote| head(remote));
    let local = [&repos.auth, &repos.core_repo, &repos.root].map(|repo| head(repo));
    let order = fs::read_to_string(order).unwrap_or_default();
    flow.check(
        "Push all sends every submodule before its parent",
        sent == local
            && order.trim_end().ends_with("app.git")
            && error.is_empty()
            && done == Some((Place::PushAll, "Pushed 3 repos".into())),
        format_args!("order {order:?}, error {error:?}, done {done:?}"),
    );
}

/// Pratinjau tidak mengubah apa pun. Hook induk menolak commit setelah
/// push anak berhasil. Rencana baru tidak boleh mengirim ulang anak.
async fn compare_files(flow: &mut Flow<'_>, repos: &Repos) {
    use gpui_kit::component::diff::DiffSide;
    let (project, nav) = flow.with(|app, _, _| {
        (
            std::mem::take(&mut app.project),
            std::mem::take(&mut app.navigation),
        )
    });
    let projects = flow.projects();
    flow.draw();
    let dialog = flow.with(|app, w, cx| app.compare_files(w, cx).unwrap());
    flow.draw();
    let left = repos.beside("outside one.txt");
    let right = repos.beside("outside two.txt");
    let text = |side: &str| {
        (1..=200)
            .map(|n| {
                if n == 2 || n == 110 {
                    format!("{side} {n}\n")
                } else {
                    format!("line {n}\n")
                }
            })
            .collect::<String>()
    };
    fs::write(&left, text("left")).unwrap();
    fs::write(&right, text("right")).unwrap();
    let a = repos.beside("compare-left");
    let b = repos.beside("compare-right");
    for (repo, side) in [(&a, "left"), (&b, "right")] {
        fs::create_dir(repo).unwrap();
        git(repo, &["init", "-qb", "main"]);
        save(repo, "shared.txt", &text(side));
    }
    for (name, paths) in [
        ("compare files outside any repository", [left, right]),
        (
            "compare files from separate repositories",
            [a.join("shared.txt"), b.join("shared.txt")],
        ),
    ] {
        flow.with_window(|_, cx| {
            dialog.update(cx, |v, cx| {
                for (i, path) in paths.iter().enumerate() {
                    v.select(i, path.clone(), cx);
                }
            })
        });
        let start = Instant::now();
        while flow.with_window(|_, cx| dialog.read(cx).loading.is_some())
            && start.elapsed() < PATIENCE
        {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        let (state, message) = flow.with_window(|_, cx| {
            let v = dialog.read(cx);
            let view = v.view.read(cx);
            (
                view.mode() == DiffMode::Split
                    && view.files().first().is_some_and(|file| {
                        file.additions() == 2
                            && file.deletions() == 2
                            && file.source_lines().any(|(pos, line)| {
                                pos.side() == DiffSide::Original && line.as_ref() == "left 2"
                            })
                            && file.source_lines().any(|(pos, line)| {
                                pos.side() == DiffSide::Modified && line.as_ref() == "right 2"
                            })
                    }),
                v.message.clone(),
            )
        });
        flow.check(name, state, message);
        let mut positions = vec![];
        for forward in [true, true, false] {
            flow.with_window(|_, cx| {
                let view = dialog.read(cx).view.clone();
                view.update(cx, |v, cx| {
                    if forward {
                        v.next_change(cx)
                    } else {
                        v.previous_change(cx)
                    }
                });
            });
            flow.draw();
            positions.push(flow.with_window(|_, cx| {
                dialog
                    .read(cx)
                    .view
                    .read(cx)
                    .top_visible_line(DiffSide::Modified)
                    .map(|l| l.line())
            }));
        }
        flow.check(
            "previous and next navigate between changed blocks",
            positions == [Some(2), Some(110), Some(2)],
            format_args!("{positions:?}"),
        );
        let view = flow.with_window(|_, cx| dialog.read(cx).view.clone());
        check_diff_theme(flow, &view);
        flow.check(
            "comparison leaves both files unchanged",
            fs::read_to_string(&paths[0]).unwrap() == text("left")
                && fs::read_to_string(&paths[1]).unwrap() == text("right"),
            "file changed",
        );
    }
    for swap in [true, false] {
        if !swap {
            fs::write(b.join("shared.txt"), text("left")).unwrap();
        }
        flow.with_window(|_, cx| {
            dialog.update(cx, |v, cx| if swap { v.swap(cx) } else { v.refresh(cx) })
        });
        let start = Instant::now();
        while flow.with_window(|_, cx| dialog.read(cx).loading.is_some())
            && start.elapsed() < PATIENCE
        {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        let correct = flow.with_window(|_, cx| {
            let v = dialog.read(cx);
            v.view.read(cx).files().first().is_some_and(|file| {
                if swap {
                    file.source_lines().any(|(pos, line)| {
                        pos.side() == DiffSide::Original && line.as_ref() == "right 2"
                    })
                } else {
                    !file.has_changes() && v.message.contains("identical")
                }
            })
        });
        flow.check(
            if swap {
                "swap reverses the two files"
            } else {
                "reload sees edits on disk"
            },
            correct,
            "unexpected diff",
        );
    }
    flow.press("escape");
    let still_home = flow.with(|app, w, cx| {
        app.shows_chooser()
            && app.project.workspace().is_none()
            && app.navigation.repo().is_none()
            && !w.has_active_dialog(cx)
    });
    let same = flow.projects() == projects;
    flow.check(
        "comparison opens no project and adds no recent entry",
        still_home && same,
        "unexpected project or dialog",
    );
    flow.with(|app, _, cx| {
        app.project = project;
        app.navigation = nav;
        cx.notify();
    });
    flow.draw();
}

async fn workspace_sessions(flow: &mut Flow<'_>, repos: &Repos) {
    let [a, b] = ["session-one", "session-two"].map(|name| repos.beside(name));
    for repo in [&a, &b] {
        fs::create_dir(repo).unwrap();
        git(repo, &["init", "-qb", "main"]);
        save(repo, "a.txt", "base\n");
    }
    fs::write(b.join("a.txt"), "local\n").unwrap();
    let saved = flow.with(|app, _, _| {
        app.chooser
            .projects
            .save_workspace(None, "Test workspace", &[a.clone(), b.clone()])
            .unwrap()
    });
    flow.with(|app, w, cx| app.open_workspace(saved, w, cx));
    flow.idle().await;
    flow.select(&a);
    flow.write(&a, "first draft");
    flow.write(&b, "second draft");
    let commit = gitok_core::log(&a, 1).unwrap().commits.remove(0);
    flow.with(|app, _, cx| {
        app.show_page(Page::History, cx);
        app.open_details(commit.clone(), None, cx);
    });
    flow.with(|app, w, cx| app.open_repo_tab(&b, w, cx));
    flow.with(|app, _, cx| app.show_page(Page::Changes, cx));
    flow.open_file(Path::new("a.txt"));
    flow.until("session diff", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| !f.parts.is_empty())
    })
    .await;
    let dialog = flow.with(|app, w, cx| app.sessions(w, cx).unwrap());
    flow.draw();
    dialog
        .update_in(flow.cx, |v, w, cx| {
            v.name
                .update(cx, |input, cx| input.set_value("Kantor", w, cx));
            v.edit(super::sessions::Edit::New, cx);
        })
        .unwrap();
    let note = flow.with_window(|_, cx| dialog.read(cx).note.clone().unwrap_or_default());
    flow.check(
        "a named session persists to disk",
        note.contains("saved locally"),
        note,
    );
    flow.press("escape");
    flow.open_project(&repos.root).await;
    flow.write(&a, "");
    flow.write(&b, "newer draft");
    git(&a, &["switch", "-c", "other"]);
    let dialog = flow.with(|app, w, cx| app.sessions(w, cx).unwrap());
    flow.draw();
    dialog
        .update_in(flow.cx, |v, w, cx| v.restore(0, false, w, cx))
        .unwrap();
    flow.idle().await;
    flow.draw();
    let state = flow.with(|app, _, _| {
        app.navigation.repo() == Some(&b)
            && app.navigation.tabs.0 == [a.clone(), b.clone()]
            && app
                .navigation
                .tab()
                .file
                .as_ref()
                .is_some_and(|f| f.change.path == Path::new("a.txt"))
    });
    let note = flow.error();
    flow.check(
        "session restores workspace, tab order and open diff",
        state,
        &note,
    );
    let drafts = flow.message(&a) == "first draft" && flow.message(&b) == "newer draft";
    flow.check(
        "session restores missing drafts and keeps newer edits",
        drafts,
        &note,
    );
    flow.check(
        "changed branch is shown without checkout",
        git(&a, &["branch", "--show-current"]) == "other" && note.contains("other"),
        &note,
    );
    flow.select(&a);
    flow.until("saved history review", |app| {
        app.navigation.tab().commit.is_some()
    })
    .await;
    let restored = flow.with(|app, _, _| {
        app.navigation.page() == Page::History
            && app
                .navigation
                .tab()
                .commit
                .as_ref()
                .is_some_and(|c| c.commit.oid == commit.oid)
    });
    flow.check(
        "session restores a pinned History commit",
        restored,
        "wrong revision",
    );
    fs::write(b.join("a.txt"), "base\n").unwrap();
    let dialog = flow.with(|app, w, cx| app.sessions(w, cx).unwrap());
    dialog
        .update_in(flow.cx, |v, w, cx| v.restore(0, true, w, cx))
        .unwrap();
    flow.idle().await;
    let missing = flow.with(|app, _, _| app.navigation.tab().file.is_none());
    let replaced = flow.message(&b) == "second draft";
    flow.check(
        "explicit draft replacement skips a vanished diff",
        missing && replaced,
        "stale review or incorrect draft",
    );
    // Tunggu sampai lapisan dialog dilepas sebelum mengklik All Changes.
    let closing = dialog.downgrade();
    drop(dialog);
    flow.until("session dialog dismissal", |_| closing.upgrade().is_none())
        .await;
    flow.open_project(&repos.root).await;
}

async fn external_diff(flow: &mut Flow<'_>, repos: &Repos) {
    use crate::settings::DiffTool;
    let repo = repos.beside("external-diff");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    let name = "two words.txt";
    save(&repo, name, "committed\n");
    fs::write(repo.join(name), "index\n").unwrap();
    git(&repo, &["add", "."]);
    fs::write(repo.join(name), "working\n").unwrap();
    flow.open_project(&repo).await;
    flow.open_file(Path::new(name));
    flow.until("the external diff source", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| !f.parts.is_empty())
    })
    .await;
    let log = PathBuf::from(env::var_os(FAKE_PROGRAMS).unwrap()).with_extension("gitok-test-diff");
    let fake = log
        .parent()
        .unwrap()
        .join("bin")
        .join(format!("gitok-test-diff{}", env::consts::EXE_SUFFIX));
    let previous = flow.with(|app, _, cx| {
        let previous = app.settings.diff_tool().cloned();
        app.settings.set_diff_tool(None).unwrap();
        app.toggle_full_screen(cx);
        app.external_diff(cx);
        previous
    });
    let error = flow.error();
    flow.check(
        "unconfigured diff explains where to select a tool",
        error.contains("Settings"),
        error,
    );
    flow.with(|app, _, cx| {
        app.settings
            .set_diff_tool(Some(DiffTool::Custom(fake)))
            .unwrap();
        app.external_diff(cx);
    });
    flow.until("external diff tool", |app| {
        !app.outside.comparisons.is_empty() || app.notice.is_some()
    })
    .await;
    let received = fs::read_to_string(&log).unwrap_or_default();
    let args = received
        .lines()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let good = matches!(args.as_slice(),[a,b] if a.ends_with("Before/two words.txt") && b.ends_with("After/two words.txt") &&
        fs::read_to_string(a).unwrap()=="index\n" && fs::read_to_string(b).unwrap()=="working\n");
    let error = flow.error();
    flow.check(
        "external diff receives the index then working tree as separate copies",
        good && error.is_empty(),
        format_args!("{received:?} {error}"),
    );
    if good {
        fs::write(&args[1], "edited copy").unwrap();
        flow.check(
            "editing a copy preserves the working tree and index",
            fs::read_to_string(repo.join(name)).unwrap() == "working\n"
                && git(&repo, &["show", ":two words.txt"]) == "index",
            "source changed",
        );
    }
    flow.with(|app, _, cx| {
        app.settings.set_diff_tool(previous).unwrap();
        app.toggle_full_screen(cx);
    });
    flow.open_project(&repos.root).await;
}

async fn browse_commit(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("browse-test");
    fs::create_dir_all(repo.join("docs")).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "docs/a.txt", "original\n");
    fs::write(repo.join("docs/a.txt"), "local\n").unwrap();
    let view = flow.with(|_, w, cx| super::browse::open(repo.clone(), head(&repo), w, cx).unwrap());
    for step in 0..4 {
        let start = Instant::now();
        while flow.with_window(|_, cx| view.read(cx).task.is_some()) && start.elapsed() < PATIENCE {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        if step >= 2 {
            let text = flow.with_window(|_, cx| view.read(cx).text.clone().unwrap_or_default());
            if step == 2 {
                flow.check(
                    "browse shows committed content",
                    text == "original\n",
                    "unexpected blob",
                );
            } else {
                flow.check(
                    "browse compares against working tree",
                    text.contains("-original") && text.contains("+local"),
                    "unexpected diff",
                );
            }
        }
        flow.with_window(|w, cx| {
            view.update(cx, |v, cx| match step {
                0 | 1 => v.select(0, w, cx),
                2 => v.toggle(w, cx),
                _ => {
                    w.close_dialog(cx);
                }
            })
        });
    }
}

async fn daily_summary(flow: &mut Flow<'_>) {
    flow.agent_answers(Duration::ZERO, 0, "Standup rewritten");
    let runs = flow.agent_runs();
    let (view, old) = flow.with(|app, w, cx| {
        let old = app.settings.agent();
        app.settings.set_agent(Some(Agent::Claude)).unwrap();
        (app.daily(w, cx).unwrap(), old)
    });
    flow.draw();
    for rewrite in [false, true] {
        flow.with_window(|w, cx| {
            view.update(cx, |v, cx| {
                if rewrite {
                    v.draft
                        .update(cx, |input, cx| input.set_value("Only approved text", w, cx));
                }
                v.start(w, cx);
            })
        });
        let start = Instant::now();
        while flow.with_window(|_, cx| view.read(cx).task.is_some()) && start.elapsed() < PATIENCE {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        let text = flow.with_window(|_, cx| view.read(cx).draft.read(cx).value().to_string());
        let copied = flow.with_window(|_, cx| view.read(cx).markdown(cx).text());
        flow.check(
            "Copy Markdown uses the current draft",
            copied.as_ref() == Some(&text),
            "clipboard item differs",
        );
        if rewrite {
            let sent = fs::read_to_string(flow.agent.with_extension("input")).unwrap_or_default();
            flow.check(
                "daily summary sends only the edited report after approval",
                sent.contains("Only approved text")
                    && !sent.contains("## Local changes")
                    && text == "Standup rewritten",
                "unexpected input or output",
            );
        } else {
            flow.check(
                "daily summary starts locally without contacting the configured agent",
                text.contains("## Committed today")
                    && text.contains("## Local changes")
                    && flow.agent_runs() == runs
                    && !flow.agent_has_started(),
                "unexpected local report or agent call",
            );
        }
    }
    flow.with_window(|w, cx| view.update(cx, |v, cx| v.close(w, cx)));
    flow.with(|app, _, _| app.settings.set_agent(old).unwrap());
    flow.agent_answers(Duration::ZERO, 0, "");
}

async fn workspace_sync(flow: &mut Flow<'_>, repos: &Repos) {
    let paths = ["sync-a", "sync-b", "sync-outside"].map(|name| repos.beside(name));
    let [a, b, outside] = &paths;
    for repo in &paths {
        fs::create_dir(repo).unwrap();
        git(repo, &["init", "-qb", "main"]);
        save(repo, "initial", "base");
        let bare = repo.with_extension("git");
        let url = bare.to_str().unwrap();
        git(repo, &["init", "--bare", "-qb", "main", url]);
        git(repo, &["remote", "add", "origin", url]);
        git(repo, &["push", "-qu", "origin", "main"]);
    }
    let friend = repos.beside("sync-peer");
    git(
        a,
        &[
            "clone",
            "-q",
            a.with_extension("git").to_str().unwrap(),
            friend.to_str().unwrap(),
        ],
    );
    save(&friend, "remote", "incoming");
    git(&friend, &["push", "-q"]);
    git(a, &["fetch", "-q"]);
    fs::write(b.join("local"), "reviewed").unwrap();
    git(b, &["add", "local"]);
    fs::write(b.join("local"), "private").unwrap();
    save(outside, "other", "leave local");
    let old = paths.each_ref().map(|path| head(path));
    let remote = |path: &Path| head(&path.with_extension("git"));
    let untouched = remote(outside);
    flow.with(|app, window, cx| {
        let saved = app
            .chooser
            .projects
            .save_workspace(None, "Sync selection", &paths)
            .unwrap();
        app.open_workspace(saved, window, cx);
    });
    flow.idle().await;
    flow.select(a);
    let view = flow.with(|app, w, cx| {
        app.workspace_sync(w, cx);
        app.sync_dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .unwrap()
    });
    flow.draw();
    flow.with_window(|_, cx| {
        view.update(cx, |v, cx| {
            v.toggle(1, false, cx);
            v.toggle(1, true, cx);
        })
    });
    let report = |flow: &mut Flow<'_>| {
        flow.with_window(|_, cx| {
            view.read(cx)
                .report()
                .map(|(n, total, e)| (n, total, e.map(str::to_owned)))
        })
    };
    for phase in 0..3 {
        flow.with_window(|_, cx| view.update(cx, |v, cx| v.read_plan(cx)));
        let start = Instant::now();
        while report(flow).is_none() && start.elapsed() < PATIENCE {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        let before = report(flow);
        let ready = before == Some((0, 1, None))
            && (phase > 0 || head(a) == old[0])
            && (phase > 1 || head(b) == old[1])
            && remote(b) == old[1];
        flow.check(
            "workspace sync waits for approval of each phase",
            ready,
            format_args!("{phase} {before:?}"),
        );
        if !ready {
            break;
        }
        flow.with_window(|w, cx| view.update(cx, |v, cx| v.submit(w, cx)));
        flow.idle().await;
        let after = report(flow);
        flow.check(
            "workspace sync finishes only the approved step",
            after == Some((1, 1, None)),
            format_args!("{phase} {after:?}"),
        );
    }
    flow.with_window(|w, cx| view.update(cx, |v, cx| v.close(w, cx)));
    flow.check(
        "workspace sync pulls, commits staged content and pushes only selected repositories",
        head(a) == head(&friend)
            && remote(b) == head(b)
            && head(b) != old[1]
            && git(b, &["show", "HEAD:local"]) == "reviewed"
            && fs::read(b.join("local")).unwrap() == b"private"
            && remote(outside) == untouched
            && head(outside) == old[2],
        "unexpected workspace state",
    );
    flow.open_project(&repos.root).await;
}

async fn smart_sync(flow: &mut Flow<'_>, repos: &Repos) {
    let root = &repos.root;
    let auth = &repos.auth;
    let remote = repos.beside("auth.git");
    let before = head(root);
    let published = head(&remote);
    save(auth, "sync.txt", "preview\n");
    flow.reload().await;
    flow.select(auth);
    let recorded = git(root, &["rev-parse", "HEAD:libs/auth"]);
    let preview = flow.with(|app, window, cx| {
        app.review_sync(root, window, cx);
        app.sync_dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .unwrap()
    });
    let start = Instant::now();
    while flow.with_window(|_, cx| preview.read(cx).report().is_none())
        && start.elapsed() < PATIENCE
    {
        flow.pause(PAUSE).await;
    }
    flow.with_window(|window, cx| {
        preview.update(cx, |dialog, cx| dialog.compare_pointer(1, 0, window, cx))
    });
    flow.until("sync pointer comparison", |app| {
        app.navigation
            .tab()
            .commit
            .as_ref()
            .is_some_and(|c| c.comparison.is_some() && c.details.is_some())
    })
    .await;
    flow.draw();
    let matches = flow.with(|app, _, _| {
        app.navigation
            .tab()
            .commit
            .as_ref()
            .and_then(|c| c.comparison.as_ref())
            .is_some_and(|r| r.pair.before().oid == recorded && r.pair.after().oid == head(auth))
    });
    flow.check(
        "preview compares recorded and planned commits without pushing",
        matches && head(root) == before && head(&remote) == published,
        matches,
    );
    flow.with(|app, window, cx| {
        app.show_page(Page::Changes, cx);
        app.focus.focus(window, cx);
    });
    flow.pause(Duration::from_millis(350)).await;
    flow.press(shortcuts::PALETTE);
    flow.query("Smart Submodule Sync");
    flow.press("enter");
    flow.draw();
    let view = flow
        .with(|this, _, _| this.sync_dialog.as_ref().and_then(WeakEntity::upgrade))
        .expect("Smart Submodule Sync dialog");
    let report = |flow: &mut Flow<'_>| {
        flow.with_window(|_, cx| {
            view.read(cx)
                .report()
                .map(|(done, count, error)| (done, count, error.map(str::to_owned)))
        })
    };
    for expected in [3, 2] {
        let start = Instant::now();
        while report(flow).is_none() && start.elapsed() < PATIENCE {
            flow.pause(PAUSE).await;
        }
        let preview = report(flow);
        flow.check(
            "Smart Submodule Sync waits for review before writing",
            preview == Some((0, expected, None))
                && head(root) == before
                && head(&remote)
                    == if expected == 3 {
                        published.clone()
                    } else {
                        head(auth)
                    },
            format_args!("expected {expected} steps, got {preview:?}"),
        );
        if expected == 3 {
            hook(root, "pre-commit", "echo rejected-by-hook >&2; exit 1");
        }
        flow.with_window(|window, cx| {
            view.update(cx, |dialog, cx| {
                dialog.submit(window, cx);
                dialog.submit(window, cx);
            })
        });
        let reserved = flow.with(|this, _, _| {
            this.operations.waiting() == expected - 1
                && [root, auth].into_iter().all(|repo| {
                    this.refusal(repo, super::queue::Kind::Edit).is_some()
                        && this.operations.blocks_auto_fetch(repo)
                })
                && this
                    .refusal(&repos.core_repo, super::queue::Kind::Edit)
                    .is_none()
        });
        flow.check(
            "sync reserves its repositories once and leaves others available",
            reserved,
            expected,
        );
        flow.idle().await;
        let result = report(flow);
        if expected == 3 {
            flow.check(
                "a rejected pointer commit keeps the successful push and stops its parent",
                matches!(&result, Some((1, 3, Some(error))) if error.contains("rejected-by-hook"))
                    && head(&remote) == head(auth)
                    && head(root) == before
                    && head(&repos.beside("app.git")) == before,
                format_args!("{result:?}"),
            );
            fs::remove_file(git_dir(root).join("hooks/pre-commit")).unwrap();
            flow.with_window(|_, cx| view.update(cx, |dialog, cx| dialog.read_plan(cx)));
        } else {
            flow.check(
                "reviewing the remaining steps publishes the exact submodule commit",
                result == Some((2, 2, None))
                    && head(root) != before
                    && head(&repos.beside("app.git")) == head(root)
                    && git(root, &["rev-parse", "HEAD:libs/auth"]) == head(auth),
                format_args!("{result:?}"),
            );
        }
    }
    flow.with_window(|window, cx| view.update(cx, |dialog, cx| dialog.close(window, cx)));
    flow.draw();
    let pair = std::sync::Arc::new(gitok_core::Comparison::read(root, &before, "HEAD").unwrap());
    let pointer = pair
        .changes(root)
        .unwrap()
        .into_iter()
        .find(|c| c.is_submodule)
        .unwrap();
    flow.select(root);
    flow.with(|app, _, cx| {
        app.show_page(Page::History, cx);
        app.open_comparison(
            super::compare::Range {
                pair: pair.clone(),
                filter: Default::default(),
            },
            cx,
        );
        app.open_file(super::diff::Source::Compare(pair), pointer, cx);
    });
    flow.until("pointer details", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| f.pointer_pair().is_some())
    })
    .await;
    flow.draw();
    let same = flow.with(|app, _, _| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .and_then(|f| f.pointer_pair())
            .is_some_and(|pair| pair.before().oid == recorded && pair.after().oid == head(auth))
    });
    flow.check(
        "parent comparison shows the exact submodule range from preview",
        same,
        same,
    );
    flow.select(auth);
}

/// Semua repo workspace diambil satu per satu. Yang remote-nya tidak bisa
/// dijangkau menghentikan yang di belakangnya, dan ulangannya menyapu semuanya.
async fn fetch_all(flow: &mut Flow<'_>, repos: &Repos) {
    let (auth, core) = (&repos.auth, &repos.core_repo);
    let remotes = ["auth.git", "core.git", "app.git"].map(|name| repos.beside(name));

    // Orang lain mengirim commit baru ke auth dan core.
    let friend = repos.beside("friend");
    git(&friend, &["pull", "--quiet"]);
    save(&friend, "their.txt", "from friend\n");
    git(&friend, &["push", "--quiet"]);
    let pal = repos.beside("core-friend");
    let _ = fs::remove_dir_all(&pal);
    let core_git = repos.beside("core.git");
    git(
        &repos.root,
        &[
            "clone",
            "--quiet",
            core_git.to_str().unwrap(),
            pal.to_str().unwrap(),
        ],
    );
    save(&pal, "their.txt", "from pal\n");
    git(&pal, &["push", "--quiet"]);

    flow.reload().await;
    flow.with(|this, window, cx| {
        this.run_all(&repos.root, super::notice::Batch::Fetch, window, cx)
    });
    flow.idle().await;
    let (error, done) = (flow.error(), flow.done());
    // Ref yang mengikuti remote hanya berubah setelah pengambilannya selesai.
    let (tracked_auth, tracked_core) = (
        git(auth, &["rev-parse", "origin/main"]),
        git(core, &["rev-parse", "origin/main"]),
    );
    flow.check(
        "Fetch all takes every remote, and counts its repositories",
        error.is_empty()
            && done == Some((Place::FetchAll, "Fetched 3 repos".into()))
            && tracked_auth == head(&remotes[0])
            && tracked_core == head(&remotes[1]),
        format_args!("error {error:?}, done {done:?}"),
    );

    // Seperti saat jaringannya putus.
    let (auth_remote, away) = (remotes[0].clone(), repos.beside("away.git"));
    fs::rename(&auth_remote, &away).expect("test remote");
    flow.with(|this, window, cx| {
        this.run_all(&repos.root, super::notice::Batch::Fetch, window, cx)
    });
    flow.idle().await;
    let (error, done) = (flow.error(), flow.done());
    flow.with(|this, _, cx| this.open_settings(cx));
    flow.draw();
    flow.with(|this, _, cx| this.close_settings(cx));
    let retained = flow.with(|this, _, _| {
        this.batch_failure
            .as_ref()
            .map(|failure| (failure.batch, failure.repo.clone()))
    });
    fs::rename(&away, &auth_remote).expect("test remote");
    flow.check(
        "an unreachable remote stops the repositories after it",
        error.contains("auth")
            && error.contains("Not fetched yet")
            && done.is_none()
            && retained == Some((Batch::Fetch, auth.clone())),
        format_args!("error {error:?}, done {done:?}, kept {retained:?}"),
    );
    // Tombolnya boleh ditekan lagi begitu remote-nya kembali.
    flow.with(|this, window, cx| {
        this.run_all(&repos.root, super::notice::Batch::Fetch, window, cx)
    });
    flow.idle().await;
    let (error, done) = (flow.error(), flow.done());
    flow.check(
        "Fetch all again reaches every repository",
        error.is_empty() && done == Some((Place::FetchAll, "Fetched 3 repos".into())),
        format_args!("error {error:?}, done {done:?}"),
    );
    // Isi remote sudah masuk ke kedua repo, jadi kepala keduanya ikut maju
    // supaya skenario berikutnya menjumpai keadaan yang bersih.
    git(auth, &["merge", "--quiet", "--ff-only", "origin/main"]);
    git(core, &["merge", "--quiet", "--ff-only", "origin/main"]);
}

/// Auto Commit all: pratinjau dan pilihan per repo, lalu kotak pesannya diisi
/// satu per satu. Commit tetap milik pengguna.
async fn auto_commit_all(flow: &mut Flow<'_>, repos: &Repos) {
    let (auth, core, root) = (&repos.auth, &repos.core_repo, &repos.root);
    // Isi berkas disimpan dulu, supaya bisa dikembalikan setelah percobaan
    // supaya skenario berikutnya mulai dari kondisi yang bersih.
    let keep = |path: &Path| fs::read_to_string(path).unwrap_or_default();
    let (was_auth, was_core, was_root) = (
        keep(&auth.join("a.txt")),
        keep(&core.join("a.txt")),
        keep(&root.join("long.txt")),
    );
    fs::write(auth.join("a.txt"), "changed by Auto Commit all\n").expect("test file");
    fs::write(core.join("a.txt"), "changed by Auto Commit all\n").expect("test file");
    fs::write(root.join("long.txt"), "changed by Auto Commit all\n").expect("test file");
    flow.with(|this, _, cx| {
        this.open_settings(cx);
        this.choose_agent(Some(Agent::Claude), cx);
    });
    agent_checked(flow).await;
    flow.draw();
    let saved = Settings::load(folders::settings()).0.agent();
    flow.select(root);
    flow.reload().await;
    let ready = flow.with(|this, _, cx| {
        let agent = this.settings.agent();
        let all = this.project.workspace()?;
        Some(
            all.repos
                .iter()
                .filter(|repo| {
                    this.new_auto_commit(&repo.path, agent, cx)
                        .is_some_and(|action| this.refusal_of(&repo.path, &action).is_none())
                })
                .count(),
        )
    });
    flow.with(|this, window, cx| this.edit_compose_all(window, cx));
    let (rows, chosen) = flow.with(|this, _, cx| {
        this.compose_all_editor
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .map(|view| view.read(cx).preview())
            .unwrap_or((0, 0))
    });
    flow.check(
        "Auto Commit all previews every repository, choosing the ready ones",
        saved == Some(Agent::Claude)
            && rows == 3
            && Some(chosen) == ready
            && ready.is_some_and(|ready| ready >= 2),
        format_args!("saved {saved:?}, rows {rows}, chosen {chosen}, ready {ready:?}"),
    );
    let (before_auth, before_root) = (flow.message(auth), flow.message(root));

    // Satu repo tidak dipilih, dan satu lagi menolak. Baris dialognya
    // mengikuti urutan workspace: repo utama, auth, core. Dialognya
    // memperbarui Gitok saat disetujui, jadi tidak berjalan di dalam `with`.
    let editor = flow.with(|this, _, _| {
        this.compose_all_editor
            .as_ref()
            .and_then(WeakEntity::upgrade)
    });
    flow.with_window(|_, cx| {
        if let Some(view) = &editor {
            view.update(cx, |dialog, cx| dialog.toggle(1, cx));
        }
    });
    // Jawaban pertama untuk repo utamanya, yang ditolak. Aturannya harus
    // sempat ditelan sebelum diganti jawaban yang berhasil untuk repo
    // berikutnya, sebab aturan itu dibaca sekali di awal tiap pemanggilan.
    flow.agent_answers(Duration::from_millis(300), 1, "invalid key");
    flow.with_window(|window, cx| {
        if let Some(view) = &editor {
            view.update(cx, |dialog, cx| dialog.submit(window, cx));
        }
    });
    let started = Instant::now();
    while !flow.agent_has_started() {
        if started.elapsed() > PATIENCE {
            check::fail("the agent never started");
        }
        flow.pause(PAUSE).await;
    }
    flow.agent_answers(Duration::ZERO, 0, "Message from the agent");
    flow.idle().await;
    let closed = flow.with_window(|window, cx| !window.has_active_dialog(cx));
    let (after_auth, after_core, after_root) =
        (flow.message(auth), flow.message(core), flow.message(root));
    let (done, error) = (flow.done(), flow.error());
    let name = flow.with(|this, _, _| this.repo_name(root));
    let expected =
        format!("The messages are ready for 1 of 2 repositories.\nWithout a message: {name}");
    flow.check(
        "Auto Commit all fills the chosen ones and reports the failure",
        closed
            && after_auth == before_auth
            && after_core == "Message from the agent"
            && after_root == before_root
            && done == Some((Place::ComposeAll, expected))
            && error.contains("exited with")
            && !error.contains("invalid key"),
        format_args!("closed {closed}, {after_auth:?} {after_core:?} {after_root:?}, done {done:?}, error {error:?}"),
    );
    // Kembalikan berkas percobaan supaya skenario berikutnya mulai bersih.
    fs::write(auth.join("a.txt"), was_auth).expect("test file");
    fs::write(core.join("a.txt"), was_core).expect("test file");
    fs::write(root.join("long.txt"), was_root).expect("test file");
    flow.with(|this, _, cx| this.choose_agent(None, cx));
}

/// Yang dikenal git kembali ke versi lamanya, dan yang belum pindah ke Trash.
async fn discard(flow: &mut Flow<'_>, repos: &Repos) {
    let root = &repos.root;
    flow.select(root);
    let known = "a.txt";
    let before = fs::read_to_string(root.join(known)).expect("test file");
    let (count, error) = flow.discard(root, known).await;
    let after = fs::read_to_string(root.join(known)).unwrap_or_default();
    flow.check(
        "discarding an edit brings back what was committed",
        count == 1 && error.is_empty() && after == before,
        format_args!("{count} changes, error {error:?}, {after:?}"),
    );

    // Benar-benar masuk ke Trash milik sistem, jadi hanya di CI.
    const NAME: &str = "an untracked file moves to the system Trash";
    if env::var_os("CI").is_none() {
        println!("skipped  {NAME} (only in CI)");
        return;
    }
    let new = "discarded.txt";
    let (count, error) = flow.discard(root, new).await;
    flow.check(
        NAME,
        count == 1 && error.is_empty() && !root.join(new).exists(),
        format_args!("{count} changes, error {error:?}"),
    );
}

/// Ditekan lagi sebelum yang sebelumnya selesai.
async fn in_a_hurry(flow: &mut Flow<'_>, repos: &Repos) {
    let all = [&repos.root, &repos.core_repo, &repos.auth];
    let own = |repo: &Path| {
        let name = repo.file_name().unwrap_or_default();
        PathBuf::from(format!("owned-{}.txt", name.display()))
    };
    for repo in all {
        fs::write(repo.join(own(repo)), "new\n").expect("test file");
    }
    flow.reload().await;
    flow.slow_down(&[" diff "]);
    for repo in all.into_iter().cycle().take(12) {
        flow.select(repo);
        flow.open_file(&own(repo));
        flow.draw();
    }
    flow.slow_started().await;
    flow.slow_finished().await;
    let last = &repos.auth;
    let (shown, path) = flow.with(|this, _, cx| {
        let opened = this.navigation.tab().file.as_ref();
        let path = opened.and_then(|opened| opened.shown_path(cx));
        (this.navigation.repo().cloned(), path)
    });
    flow.check(
        "switching repositories quickly shows the last one, with its own file",
        shown.as_ref() == Some(last) && path.as_deref().map(Path::new) == Some(own(last).as_path()),
        format_args!("{shown:?}, {path:?}"),
    );

    let count = |repo: &Path| git(repo, &["rev-list", "--count", "HEAD"]);
    let before = count(last);
    flow.stage(last).await;
    flow.write(last, "Only once");
    for _ in 0..3 {
        flow.press(shortcuts::COMMIT);
    }
    flow.idle().await;
    let (after, error) = (count(last), flow.error());
    let [first, second] = [&before, &after].map(|count| count.parse::<usize>().unwrap_or(0));
    flow.check(
        "pressing commit three times makes one commit",
        second == first + 1 && error.is_empty(),
        format_args!("{before} → {after}, error {error:?}"),
    );
    for repo in [&repos.root, &repos.core_repo] {
        fs::remove_file(repo.join(own(repo))).expect("test file");
    }
    flow.reload().await;
}

/// Stage beruntun dengan keyboard di tengah daftar yang sudah digulir.
async fn long_list(flow: &mut Flow<'_>, repo: &Path) {
    /// Baris pertama adalah judulnya, jadi ini file ke-30.
    const START: usize = 30;
    let folder = repo.join("long");
    fs::create_dir(&folder).expect("test folder");
    for ix in 1..=80 {
        fs::write(folder.join(format!("{ix:02}.txt")), "new\n").expect("test file");
    }
    flow.select(repo);
    flow.reload().await;
    flow.with(|this, window, cx| {
        let place = &this.navigation.tab().changes_place;
        place.scroll.scroll_to_item(START, ScrollStrategy::Center);
        place.buttons.of(START, cx).focus(window, cx);
    });
    flow.draw();
    // Letak tombol yang terfokus di layar.
    let spot = |this: &mut Gitok, window: &mut Window, _: &mut Context<Gitok>| {
        let place = &this.navigation.tab().changes_place;
        let offset = place.scroll.0.borrow().base_handle.offset().y;
        place
            .buttons
            .focused(window)
            .map(|ix| offset + px(ROW) * ix as f32)
    };
    let before = flow.with(spot);
    for _ in 0..4 {
        flow.press("enter");
        flow.idle().await;
        flow.draw();
    }
    // Yang ini semuanya masih berarti baris yang sama.
    for _ in 0..3 {
        flow.press("enter");
    }
    flow.idle().await;
    flow.draw();
    let after = flow.with(spot);
    let staged = git(repo, &["diff", "--cached", "--name-only"]);
    let staged = staged.lines().collect::<Vec<_>>();
    let expected = (START..START + 5).map(|ix| format!("long/{ix}.txt"));
    let error = flow.error();
    flow.check(
        "staging one by one keeps the list, and the focus, in place",
        before.is_some() && before == after && staged == expected.collect::<Vec<_>>(),
        format_args!("{before:?} → {after:?}, staged {staged:?}, error {error:?}"),
    );

    flow.stage(repo).await;
    flow.draw();
    let status = flow.status(repo);
    let (staged, left) = (status.staged.len(), status.unstaged.len());
    let has_focus = flow.with(|this, window, cx| this.focus.contains_focused(window, cx));
    let error = flow.error();
    flow.check(
        "staging many files at once keeps the shortcuts working",
        staged == 80 && left == 0 && has_focus && error.is_empty(),
        format_args!("{staged} staged, {left} left, focus {has_focus}, error {error:?}"),
    );
    git(repo, &["reset", "--quiet"]);
    fs::remove_dir_all(folder).expect("test folder");
    flow.reload().await;
}

/// Berubah oleh editor atau terminal selagi Gitok dipakai.
async fn from_outside(flow: &mut Flow<'_>, repo: &Path) {
    let file = Path::new("external.txt");
    let write = |changed: &[usize]| {
        let lines = (1..=80).map(|line| match changed.contains(&line) {
            true => format!("line {line}, modified\n"),
            false => format!("line {line}\n"),
        });
        fs::write(repo.join(file), lines.collect::<String>()).expect("test file");
    };
    write(&[]);
    git(repo, &["add", "external.txt"]);
    git(repo, &["commit", "--quiet", "-m", "External file"]);
    // Supaya riwayatnya lebih panjang daripada jendelanya.
    for number in 1..=40 {
        let subject = format!("Old {number}");
        git(
            repo,
            &["commit", "--quiet", "--allow-empty", "-m", &subject],
        );
    }
    write(&[10]);
    flow.select(repo);
    flow.with(|this, _, cx| this.show_page(Page::Changes, cx));
    flow.reload().await;
    flow.write(repo, "unfinished draft");
    flow.open_file(file);
    let parts = |count: usize| {
        move |this: &mut Gitok| {
            let opened = this.navigation.tab().file.as_ref();
            opened.is_some_and(|opened| opened.parts.len() == count)
        }
    };
    flow.until("the diff", parts(1)).await;
    let watch = |this: &mut Gitok, window: &mut Window, cx: &mut Context<Gitok>| {
        this.keeps_up = true;
        this.watch(window, cx);
    };
    flow.with(watch);
    flow.read_since(Instant::now()).await;

    write(&[10, 60]);
    flow.until("the change made elsewhere", parts(2)).await;
    let (message, error) = (flow.message(repo), flow.error());
    flow.check(
        "a change made elsewhere shows by itself, and the draft stays",
        message == "unfinished draft" && error.is_empty(),
        format_args!("{message:?}, error {error:?}"),
    );

    flow.with(|this, _, cx| this.show_page(Page::History, cx));
    flow.listed().await;
    flow.draw();
    flow.with(|this, _, _| this.navigation.tab().listing_place.make_room(4));
    // Yang tidak mungkin digulir akan dikembalikan ke atas di sini.
    flow.draw();
    let read = flow.top_commit();
    git(repo, &["commit", "--quiet", "-am", "From terminal"]);
    let is_listed = |this: &mut Gitok| match &this.navigation.tab().listing {
        Some(Ok(Listing::History { rows, .. })) => rows.iter().any(
            |row| matches!(row, HistoryRow::Commit(commit) if commit.subject == "From terminal"),
        ),
        _ => false,
    };
    flow.until("the commit made elsewhere", is_listed).await;
    flow.draw();
    let still = flow.top_commit();
    flow.check(
        "a commit made elsewhere does not move the history being read",
        read.is_some() && still == read,
        format_args!("{read:?} → {still:?}"),
    );
    flow.with(|this, _, cx| this.show_page(Page::Changes, cx));
    // Sisa kabar dari commit tadi.
    flow.pause(Duration::from_secs(2)).await;

    fs::write(repo.join(".git/info/exclude"), "output/\n").expect("test file");
    flow.read_since(Instant::now() - PAUSE).await;
    flow.pause(Duration::from_secs(2)).await;
    flow.count_git(&["project ", " status "]);
    let folder = repo.join("output");
    fs::create_dir(&folder).expect("test folder");
    for ix in 0..300 {
        fs::write(folder.join(format!("{ix}.o")), "result").expect("test file");
    }
    flow.pause(Duration::from_secs(2)).await;
    let (during_build, _) = flow.slow_counts();
    for line in 1..30 {
        write(&[line]);
        flow.pause(Duration::from_millis(100)).await;
    }
    let last_edit = Instant::now();
    write(&[30]);
    flow.read_since(last_edit).await;
    let (during_edits, _) = flow.slow_counts();
    // Pembacaan pembanding juga menjalankan git status. Hitung hanya milik pemantau.
    flow.stop_counting();
    let now = Workspace::open(repo).unwrap();
    let expected = &now.root().status().unwrap().unstaged;
    let actual = flow.status(repo).unstaged;
    flow.check(
        "builds are ignored, and many edits are read only a few times",
        during_build == 0 && (1..=6).contains(&during_edits) && &actual == expected,
        format_args!("read {during_build} times, then {during_edits}"),
    );
    fs::remove_dir_all(folder).expect("test folder");
    git(repo, &["checkout", "--quiet", "--", "external.txt"]);
    flow.with(|this, _, _| {
        this.keeps_up = false;
        this.project.watching = None;
    });
    flow.write(repo, "");
    flow.reload().await;
}

/// Commit baru diambil sendiri, tetapi selalu mengalah pada pengguna.
async fn auto_fetch(flow: &mut Flow<'_>, repos: &Repos) {
    let (auth, friend) = (&repos.auth, repos.beside("friend"));
    git(&friend, &["pull", "--quiet"]);
    save(&friend, "automatic.txt", "from friend\n");
    git(&friend, &["push", "--quiet"]);
    flow.reload().await;
    flow.select(auth);
    let before = (flow.status(auth).branch.behind, head(auth));
    flow.choose_auto_fetch(Some(5));
    flow.until("the commit fetched by itself", |this| {
        let repo = this.project.workspace().and_then(|all| all.find(auth));
        let status = repo.and_then(|repo| repo.status());
        status.is_some_and(|status| status.branch.behind == 1)
    })
    .await;
    let (after, error, done) = (head(auth), flow.error(), flow.done());
    flow.check(
        "Auto Fetch counts new commits, and changes nothing else",
        before == (0, after) && error.is_empty() && done.is_none(),
        format_args!("before {before:?}, error {error:?}, {done:?}"),
    );
    flow.fetched_everything().await;

    // Putaran berikutnya tertahan di repo yang sedang dipakai.
    flow.choose_auto_fetch(None);
    flow.sync().await;
    save(auth, "priority.txt", "from here\n");
    flow.reload().await;
    flow.slow_down_by(SLOW * 10, &["auth ", " fetch ", "--no-write-fetch-head"]);
    flow.fetch_again();
    flow.slow_started().await;
    let staged = {
        fs::write(auth.join("local.txt"), "new\n").expect("test file");
        flow.reload().await;
        flow.stage(auth).await;
        flow.status(auth).staged.len()
    };
    let is_waiting = flow.with(|this, _, _| this.project.fetching.is_fetching(auth));
    let started = Instant::now();
    flow.with(|this, window, cx| {
        let status = this.selected_repo().and_then(|repo| repo.status());
        let target = status.and_then(|status| status.branch.push_target());
        let target = target.expect("ready to push");
        this.act(auth.clone(), Action::Push(target), window, cx);
    });
    flow.idle().await;
    let waited = started.elapsed();
    let (_, finished) = flow.slow_counts();
    let (error, remote) = (flow.error(), head(&repos.beside("auth.git")));
    // Lebih lama dari ini berarti git harus dihentikan paksa.
    let is_first = finished == 0 && waited < Duration::from_secs(5);
    flow.check(
        "work goes on during Auto Fetch, and a push goes first",
        staged == 1 && is_waiting && is_first && error.is_empty() && remote == head(auth),
        format_args!("{staged} staged, fetching {is_waiting}, {waited:?}, error {error:?}"),
    );
    flow.stop_counting();
    flow.choose_auto_fetch(None);
    flow.fetched_everything().await;

    // Seperti saat jaringannya putus.
    let (remote, away) = (repos.beside("auth.git"), repos.beside("distant.git"));
    fs::rename(&remote, &away).expect("test remote");
    flow.fetch_again();
    flow.fetched_everything().await;
    flow.fetch_again();
    flow.fetched_everything().await;
    let reports = flow.with(|app, _, _| {
        app.project
            .fetching
            .problems()
            .iter()
            .filter(|(path, _)| path == auth)
            .count()
    });
    let (error, problem) = (flow.error(), flow.auto_fetch_problem(auth));
    flow.with(|this, _, cx| this.open_settings(cx));
    flow.draw();
    flow.with(|this, _, cx| this.close_settings(cx));
    fs::rename(&away, &remote).expect("test remote");
    flow.with(|this, window, cx| this.act(auth.clone(), Action::Fetch, window, cx));
    flow.idle().await;
    let (still, now) = (flow.auto_fetch_problem(auth), flow.error());
    flow.check(
        "repeated Auto Fetch failures share one indicator until Fetch succeeds",
        reports == 1 && error.is_empty() && problem.is_some() && still.is_none() && now.is_empty(),
        format_args!("error {error:?}, {problem:?}, then {still:?}, {now:?}"),
    );
    flow.choose_auto_fetch(None);
    let before = head(auth);
    gitok_core::set_git_program(Some(repos.beside("git-moved")));
    flow.fetch_again();
    flow.fetched_everything().await;
    flow.draw();
    let paused = flow.with(|app, _, _| {
        !app.git_ready()
            && app.git_check.problem.is_some()
            && app.project.fetching.problems().is_empty()
            && !app.project.fetching.is_on()
    });
    flow.choose_auto_fetch(None);
    flow.with(|app, window, cx| app.probe_git(true, window, cx));
    flow.idle().await;
    let recovered = flow.with(|app, _, _| app.git_ready() && app.git_check.problem.is_none());
    flow.check(
        "missing Git stops Auto Fetch once and Check again restores local reads",
        paused && recovered && head(auth) == before,
        format_args!("paused {paused} recovered {recovered}"),
    );
    git(auth, &["rm", "--quiet", "--cached", "--force", "local.txt"]);
    fs::remove_file(auth.join("local.txt")).expect("test file");
    flow.reload().await;
}

async fn pages(flow: &mut Flow<'_>, repos: &Repos) {
    let mut errors = Vec::new();
    for repo in [&repos.root, &repos.auth, &repos.core_repo] {
        flow.select(repo);
        for page in Page::ALL {
            flow.with(|this, _, cx| this.show_page(page, cx));
            flow.draw();
            if page != Page::Changes {
                flow.listed().await;
                flow.draw();
                let listing = flow.listing();
                errors.extend(listing.starts_with("error").then_some(listing));
            }
        }
    }
    flow.with(|this, _, cx| this.show_page(Page::Changes, cx));
    flow.check(
        "every tab can be shown in every repository",
        errors.is_empty(),
        errors.join(", "),
    );
}

async fn identity_warning(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = &repos.auth;
    flow.select(repo);
    let status = flow.status(repo);
    let config = git(repo, &["config", "--local", "--list"]);
    let result = flow.with(|app, _, _| {
        let key = app.settings_scope().unwrap();
        let current = status.identity.as_deref().unwrap().clone();
        app.settings
            .set_expected_identity(key.clone(), Some(current))
            .unwrap();
        let matched = app.identity_warning(&status).is_none();
        app.settings
            .set_expected_identity(key.clone(), Some("Other <other@example.invalid>".into()))
            .unwrap();
        (key, matched && app.identity_warning(&status).is_some())
    });
    flow.draw();
    flow.with(|app, _, _| app.settings.set_expected_identity(result.0, None).unwrap());
    flow.check(
        "identity warnings only appear on mismatch and leave Git config alone",
        result.1 && git(repo, &["config", "--local", "--list"]) == config,
        format_args!("warning {}", result.1),
    );
}

async fn missing_upstream(flow: &mut Flow<'_>, repos: &Repos) {
    use crate::i18n::navigation as labels;
    let repo = repos.beside("missing-tracking");
    let remote = repos.beside("tracking.git");
    for dir in [&repo, &remote] {
        fs::create_dir(dir).unwrap();
    }
    git(&remote, &["init", "--bare", "-qb", "main"]);
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "file", "base");
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&repo, &["push", "-u", "origin", "main"]);
    git(&repo, &["update-ref", "-d", "refs/remotes/origin/main"]);
    let config = git(&repo, &["config", "--local", "--list"]);
    flow.open_project(&repo).await;
    let actions = |app: &Gitok| {
        let node = app.selected_repo().unwrap();
        let status = node.status().unwrap();
        (
            app.upstream_note(&node.path, &status.branch),
            app.remote_actions(node, status)
                .into_iter()
                .map(|action| action.name)
                .collect::<Vec<_>>(),
        )
    };
    let initial = flow.with(|app, _, _| actions(app));
    flow.check(
        "missing local tracking reference offers Fetch without Publish",
        initial == (labels::LOCAL_REF_MISSING, vec![labels::FETCH]),
        format_args!("{initial:?}"),
    );
    for absent in [false, true] {
        if absent {
            git(&remote, &["update-ref", "-d", "refs/heads/main"]);
        }
        flow.with(|app, w, cx| {
            let node = app.selected_repo().unwrap();
            app.check_upstream(
                node.path.clone(),
                node.status().unwrap().branch.clone(),
                w,
                cx,
            );
        });
        flow.until("upstream verification", |app| {
            actions(app).0 != crate::i18n::operations::CHECKING_REMOTE
        })
        .await;
        flow.draw();
        let state = flow.with(|app, _, _| actions(app));
        let expected = if absent {
            (labels::REMOTE_ABSENT, vec![labels::FETCH, labels::PUBLISH])
        } else {
            (labels::REMOTE_PRESENT, vec![labels::FETCH])
        };
        let shared = flow.with(|app, _, _| {
            app.health_lines(&repo)
                .iter()
                .any(|line| line.contains("origin/main") && line.contains(expected.0))
        });
        flow.check(
            "only a confirmed absent upstream offers Publish",
            shared
                && state == expected
                && git(&repo, &["for-each-ref", "refs/remotes"]).is_empty()
                && git(&repo, &["config", "--local", "--list"]) == config,
            format_args!("{state:?}"),
        );
    }
    git(&repo, &["switch", "-qc", "fresh"]);
    flow.reload().await;
    let fresh = flow.with(|app, _, _| actions(app));
    flow.check(
        "a new local branch still offers first publication",
        fresh.0 == labels::NO_UPSTREAM && fresh.1.contains(&labels::PUBLISH_AND_TRACK),
        format_args!("{fresh:?}"),
    );
    flow.open_project(&repos.root).await;
}

async fn manual_push(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = &repos.auth;
    let fork = repos.beside("review.git");
    let url = fork.to_str().unwrap();
    git(repo, &["init", "--bare", "--quiet", url]);
    git(repo, &["remote", "add", "personal", url]);
    flow.select(repo);
    flow.reload().await;
    flow.with(|app, _, cx| app.show_page(Page::Remotes, cx));
    flow.listed().await;
    let before = git(repo, &["config", "--local", "--list"]);
    let dialog = flow
        .with(|app, window, cx| {
            let Some(Ok(Listing::Remotes(items))) = &app.navigation.tab().listing else {
                return None;
            };
            let remote = items.iter().find(|r| r.name == "personal")?.clone();
            app.push_to(repo.clone(), remote, window, cx)
        })
        .expect("manual push dialog");
    flow.with_window(|window, cx| {
        dialog.update(cx, |view, cx| {
            view.name
                .update(cx, |field, cx| field.set_value("review/ui", window, cx));
            view.review(cx);
        })
    });
    let start = Instant::now();
    while flow.with(|_, _, cx| dialog.read(cx).pending) {
        if start.elapsed() > PATIENCE {
            check::fail("push preview timed out")
        }
        flow.pause(PAUSE).await;
    }
    flow.with_window(|_, cx| dialog.update(cx, |view, cx| view.check_branch(cx)));
    while flow.with(|_, _, cx| dialog.read(cx).pending) {
        if start.elapsed() > PATIENCE {
            check::fail("push target check timed out")
        }
        flow.pause(PAUSE).await;
    }
    let checked = flow.with(|_, _, cx| dialog.read(cx).checked.clone());
    flow.check(
        "checking a new branch does not publish it",
        checked
            .as_deref()
            .is_some_and(|s| s.starts_with("New branch"))
            && git(&fork, &["for-each-ref"]).is_empty(),
        format_args!("{checked:?}"),
    );
    flow.draw();
    let error = flow.with_window(|window, cx| {
        dialog.update(cx, |view, cx| {
            if let Some(error) = view.error.as_ref() {
                return Some(error.clone());
            }
            view.send(window, cx);
            None
        })
    });
    flow.idle().await;
    let refs = git(&fork, &["for-each-ref", "--format=%(refname)"]);
    let notice = flow.error();
    flow.check(
        "Push once sends a different branch to a fork and leaves Pull unchanged",
        error.is_none()
            && refs == "refs/heads/review/ui"
            && git(repo, &["config", "--local", "--list"]) == before,
        format_args!("{error:?} {refs} {notice}"),
    );
    git(repo, &["remote", "remove", "personal"]);
    flow.reload().await;
    // Status repo selesai lebih dulu daripada pembacaan ulang tab Remotes.
    flow.until("the removed fork to leave the list", |app| {
        matches!(&app.navigation.tab().listing, Some(Ok(Listing::Remotes(all)))
            if !all.iter().any(|remote| remote.name == "personal"))
    })
    .await;
}

/// Remote bisa ditambah, diubah alamatnya, lalu dihapus dari tab Remotes.
async fn remotes(flow: &mut Flow<'_>, repos: &Repos) {
    let gitlab = env::var_os("GITOK_CHECK_GITLAB").is_some();
    let repo = &repos.auth;
    flow.select(repo);
    flow.with(|this, _, cx| this.show_page(Page::Remotes, cx));
    flow.listed().await;
    let before = flow.listing();
    flow.with(|this, window, cx| {
        this.remote_name.update(cx, |input, cx| {
            input.set_value("backup", window, cx);
        });
        this.remote_url.update(cx, |input, cx| {
            let url = if gitlab {
                "git@lab.example.org:team/sub/backup.git"
            } else {
                "https://github.com/example/backup.git"
            };
            input.set_value(url, window, cx);
        });
        this.save_remote(window, cx);
    });
    flow.idle().await;
    flow.until("the new remote", |this| {
        matches!(&this.navigation.tab().listing, Some(Ok(Listing::Remotes(all))) if all.len() == 2 && all.iter().any(|remote| remote.name == "backup"))
    })
    .await;
    let added = git(repo, &["remote"]).lines().any(|name| name == "backup");
    let cleared = flow.with(|this, _, cx| typed(&this.remote_name, cx).is_empty());
    let target = flow.with(|this, _, _| match &this.navigation.tab().listing {
        Some(Ok(Listing::Remotes(all))) => {
            all.iter().find(|remote| remote.name == "backup").cloned()
        }
        _ => None,
    });
    let target = target.expect("new remote");
    let before_config = git(repo, &["config", "--local", "--list"]);
    if gitlab {
        flow.with(|app, w, cx| app.choose_hosting_source(repo, &target, w, cx));
        flow.press("escape");
        let cancelled = flow.with(|app, _, _| app.settings.hosting_source(repo).is_none());
        flow.check(
            "an unconfirmed GitLab host is not saved",
            cancelled,
            "saved on cancel",
        );
    }
    flow.with(|app, w, cx| app.choose_hosting_source(repo, &target, w, cx));
    if gitlab {
        flow.press("tab");
        flow.press("enter");
        let selected = flow.with(|app, _, _| {
            app.settings.github_source(repo).is_none()
                && app
                    .settings
                    .hosting_source(repo)
                    .is_some_and(|(_, key)| key == "https://lab.example.org/team/sub/backup")
        });
        flow.check(
            "custom GitLab host and subgroups are saved separately from GitHub",
            selected,
            "wrong source",
        );
    }
    let panel = flow.with(|app, window, cx| {
        app.hosting_panel(
            &target,
            std::sync::Arc::new(super::hosting::fixture::Fixture),
            gitok_core::Cancel::default(),
            false,
            window,
            cx,
        )
        .unwrap()
    });
    let mut failed = vec![];
    for step in 0..14 {
        let start = Instant::now();
        while !flow.with_window(|_, cx| panel.read(cx).loaded()) && start.elapsed() < PATIENCE {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        if !panel
            .update_in(flow.cx, |panel, _, cx| panel.check_step(step, cx))
            .unwrap()
        {
            failed.push(step);
        }
    }
    flow.select(&repos.root);
    flow.draw();
    let stale = flow.with_window(|_, cx| panel.read(cx).invalidated());
    flow.check(
        "switching repositories discards the hosting result and cancels the provider",
        stale,
        format_args!("invalidated {stale}"),
    );
    flow.press("escape");
    flow.draw();
    drop(panel);
    flow.select(repo);
    flow.with(|app, _, cx| app.show_page(Page::Remotes, cx));
    flow.listed().await;
    flow.check(
        "issue comments, checks, diff and account switch stay local",
        failed.is_empty() && git(repo, &["config", "--local", "--list"]) == before_config,
        format_args!("failed steps {failed:?}"),
    );
    let push = flow.with(|app, _, _| {
        let node = app.selected_repo()?;
        app.remote_actions(node, node.status()?)
            .into_iter()
            .find_map(|action| {
                if let Action::Push(target) = action.action {
                    target.push_config.label()
                } else {
                    None
                }
            })
    });
    flow.check(
        "choosing a hosting source keeps the original push remote",
        push.as_deref()
            == Some(&format!(
                "origin/{}",
                git(repo, &["branch", "--show-current"])
            )),
        format_args!("push destination {push:?}"),
    );
    flow.with(|this, window, cx| this.edit_remote(&target, window, cx));
    flow.draw();
    flow.with(|this, window, cx| {
        this.remote_url.update(cx, |input, cx| {
            input.set_value("https://example.org/new.git", window, cx);
        });
        this.save_remote(window, cx);
    });
    flow.press("escape");
    let unchanged = git(repo, &["remote", "get-url", "backup"]) == target.fetch;
    flow.with(|this, window, cx| this.save_remote(window, cx));
    flow.press("tab");
    flow.press("enter");
    flow.idle().await;
    flow.until("the changed address", |this| {
        let listing = &this.navigation.tab().listing;
        matches!(listing, Some(Ok(Listing::Remotes(all)))
            if all.iter().any(|remote| remote.name == "backup"
                && remote.fetch == "https://example.org/new.git"))
    })
    .await;
    let changed = git(repo, &["remote", "get-url", "backup"]) == "https://example.org/new.git";
    let updated = gitok_core::remotes(repo)
        .unwrap()
        .into_iter()
        .find(|remote| remote.name == "backup")
        .unwrap();
    flow.with(|this, window, cx| this.confirm_remote_removal(&updated, window, cx));
    flow.press("escape");
    let kept = git(repo, &["remote", "get-url", "backup"]) == updated.fetch;
    flow.check(
        "cancelling address changes and remote removal keeps the remote",
        unchanged && kept,
        &updated.name,
    );
    flow.with(|this, window, cx| this.confirm_remote_removal(&updated, window, cx));
    flow.press("tab");
    flow.press("enter");
    flow.idle().await;
    flow.until("the remote to be gone", |this| {
        matches!(&this.navigation.tab().listing, Some(Ok(Listing::Remotes(all))) if all.len() == 1)
    })
    .await;
    let removed = !git(repo, &["remote"]).lines().any(|name| name == "backup");
    flow.check(
        "remotes can be added, changed, and removed",
        before == "remotes: origin" && added && cleared && changed && removed,
        format_args!(
            "before {before:?}, added {added}, cleared {cleared}, changed {changed}, removed {removed}"
        ),
    );
}

/// Daftar proyek, termasuk yang foldernya dipindahkan dari luar.
async fn projects(flow: &mut Flow<'_>, repos: &Repos) {
    let root = &repos.root;
    let (old, new) = (repos.beside("other"), repos.beside("relocated project"));
    fs::create_dir(&old).expect("test folder");
    git(&old, &["init", "--quiet"]);
    flow.open_project(root).await;
    flow.with(|this, window, cx| this.open_chooser(window, cx));
    flow.draw();
    flow.with(|this, window, cx| this.choose_project(old.clone(), window, cx));
    flow.idle().await;
    let is_closed = flow.with(|this, _, _| !this.chooser.is_open);
    flow.with(|this, _, cx| this.set_favorite(&old, true, cx));
    let (first, error) = (flow.projects(), flow.error());
    flow.open_project(root).await;
    let then = flow.projects();
    flow.check(
        "the project used last comes first, and favorites are saved",
        is_closed
            && error.is_empty()
            && first[..2] == ["other*", "project"]
            && then[..2] == ["project", "other*"],
        format_args!("closed {is_closed}, {first:?}, then {then:?}, error {error:?}"),
    );

    fs::rename(&old, &new).expect("test folder");
    flow.with(|this, window, cx| this.open_chooser(window, cx));
    flow.until("the missing project", |this| {
        this.chooser.missing.contains(&old)
    })
    .await;
    flow.draw();
    flow.open_project(&old).await;
    let error = flow.error();
    let is_listed = flow.projects().contains(&"other*".to_owned());
    flow.check(
        "a project that was moved is explained and stays in the list",
        error.contains("was not found") && is_listed,
        format_args!("listed {is_listed}, error {error:?}"),
    );

    let (replaces, folder) = (Some(old.clone()), new.clone());
    flow.with(|this, window, cx| this.open_instead_of(replaces, folder, window, cx));
    flow.idle().await;
    let found = flow.projects();
    flow.check(
        "a project that was located again keeps its star",
        found[0] == "relocated project*" && !found.contains(&"other*".to_owned()),
        format_args!("{found:?}"),
    );
    flow.with(|this, _, cx| this.forget_project(&new, cx));
    let left = flow.projects();
    flow.check(
        "removing a project from the list keeps its folder",
        left.len() == found.len() - 1 && new.join(".git").exists(),
        format_args!("{left:?}"),
    );
    flow.open_project(root).await;
}

async fn sidebar_projects(flow: &mut Flow<'_>, repos: &Repos) {
    let friend = repos.beside("friend");
    let other = repos.beside("sidebar-project");
    fs::create_dir(&other).unwrap();
    git(&other, &["init", "--quiet"]);
    let expected = vec![repos.root.clone(), friend.clone(), other.clone()];
    flow.with(|app, w, cx| {
        app.open_folders(
            vec![
                friend.clone(),
                other.clone(),
                repos.root.join("libs"),
                friend.clone(),
            ],
            w,
            cx,
        );
    });
    flow.idle().await;
    flow.draw();
    let stored = Projects::load(folders::settings()).0;
    let added = flow.with(|app, _, _| {
        app.project.saved.is_none()
            && app.project.roots == expected
            && app.navigation.repo() == Some(&friend)
            && app.project.contains(&repos.auth)
    });
    flow.check(
        "opening multiple folders keeps the original project and skips duplicates",
        added && stored.open_repositories() == expected && stored.last_workspace().is_none(),
        format_args!("{:?}", stored.open_repositories()),
    );
    let start = Instant::now();
    flow.with(|app, w, cx| {
        app.keeps_up = true;
        app.watch(w, cx);
    });
    flow.read_since(start).await;
    fs::write(other.join("new.txt"), "one").unwrap();
    flow.until("the inactive repository badge", |app| {
        app.sidebar_changes(&other) == Some(1)
    })
    .await;
    git(&other, &["add", "new.txt"]);
    fs::write(other.join("new.txt"), "two").unwrap();
    fs::write(other.join("another.txt"), "three").unwrap();
    flow.until("the second change", |app| {
        app.sidebar_changes(&other) == Some(2)
    })
    .await;
    flow.draw();
    let watched = flow.with(|app, _, _| {
        app.keeps_up = false;
        app.project.watching = None;
        app.navigation.repo() == Some(&friend)
            && app
                .project
                .workspace()
                .unwrap()
                .find(&other)
                .unwrap()
                .status()
                .unwrap()
                .staged
                .len()
                == 1
    });
    flow.check(
        "inactive badges refresh and count a partially staged path once",
        watched,
        "sidebar",
    );
    flow.with(|app, w, cx| app.open_sidebar(stored.open_repositories().to_vec(), None, w, cx));
    flow.idle().await;
    let restored = flow
        .with(|app, _, _| app.project.roots == expected && app.sidebar_changes(&other) == Some(2));
    flow.with(|app, w, cx| app.close_repository(&repos.root, w, cx));
    flow.idle().await;
    let closed = flow.with(|app, _, _| {
        !app.project.contains(&repos.auth)
            && app.project.contains(&friend)
            && app.project.contains(&other)
    });
    flow.with(|app, w, cx| app.close_repository(&other, w, cx));
    flow.idle().await;
    let saved = Projects::load(folders::settings()).0;
    // Klik kanan pada baris aktif: New Window, lalu Close Repository.
    flow.select(&friend);
    flow.draw();
    let (x, y) = flow.control_center(0).unwrap();
    flow.right_click(x, y);
    flow.pause(PAUSE).await;
    flow.press("down");
    flow.press("down");
    flow.press("enter");
    flow.pause(PAUSE).await;
    flow.idle().await;
    let empty = flow.with(|app, _, _| app.shows_chooser() && app.project.workspace().is_none());
    flow.check(
        "restore, close with submodules, and close the last repository without deleting files",
        restored
            && closed
            && saved.open_repositories() == std::slice::from_ref(&friend)
            && empty
            && Projects::load(folders::settings())
                .0
                .open_repositories()
                .is_empty()
            && other.join("new.txt").exists()
            && repos.root.join(".git").exists(),
        format_args!("restored {restored}, closed {closed}, empty {empty}"),
    );
    flow.with(|app, window, cx| app.focus.focus(window, cx));
    flow.draw();
    flow.right_click(80., 180.);
    flow.pause(PAUSE).await;
    let menu =
        flow.with(|app, window, cx| window.focused(cx).is_some() && !app.focus.is_focused(window));
    flow.press("escape");
    flow.pause(PAUSE).await;
    flow.check(
        "right-click opens Add Repository even with an empty sidebar",
        menu,
        "empty sidebar",
    );
    flow.open_project(&repos.root).await;
}

/// Folder atau file yang diseret dari pengelola file.
async fn dropping(flow: &mut Flow<'_>, repos: &Repos) {
    let friend = repos.beside("friend");
    flow.select(&repos.core_repo);
    flow.write(&repos.core_repo, "core message");
    // Seperti setelah menulis pesan, tanpa menyentuh mouse.
    flow.press("escape");
    flow.drop_on_window(&friend.join("a.txt"));
    flow.until("the dropped project", |this| {
        this.navigation.repo() == Some(&friend) && this.selected_repo().is_some()
    })
    .await;
    let error = flow.error();
    flow.check(
        "dropping a file opens the project it is in",
        error.is_empty(),
        &error,
    );
    flow.write(&friend, "friend's message");
    flow.drop_on_window(&repos.root.join("libs"));
    flow.until("the first project", |this| {
        this.active_root() == Some(&repos.root)
    })
    .await;
    flow.idle().await;
    let selected = flow.with(|this, _, _| this.navigation.repo().cloned());
    let draft = flow.message(&repos.core_repo);
    flow.check(
        "dropping a subfolder restores the project's repository and draft",
        selected.as_ref() == Some(&repos.core_repo) && draft == "core message",
        format_args!("selected {selected:?}, draft {draft:?}"),
    );
}

/// Commit-nya selesai di proyek lama selagi pengguna menulis di proyek baru.
async fn switching_projects(flow: &mut Flow<'_>, repos: &Repos) {
    let (auth, friend) = (&repos.auth, repos.beside("friend"));
    let before = head(&friend);
    flow.select(auth);
    fs::write(auth.join("local.txt"), "test project").expect("test file");
    flow.reload().await;
    flow.stage(auth).await;
    flow.write(auth, "Only in auth");
    flow.slow_down(&[" commit --quiet"]);
    flow.with(|this, window, cx| this.commit(window, cx));
    flow.slow_started().await;
    flow.with(|this, window, cx| this.open_chooser(window, cx));
    flow.draw();
    flow.with(|this, window, cx| this.choose_project(friend.clone(), window, cx));
    flow.until("the other project", |this| {
        this.active_root() == Some(&friend)
    })
    .await;
    let continuing = flow.with(|app, window, cx| {
        let shown =
            app.project.contains(auth) && app.operations.active().any(|job| job.repo == *auth);
        app.close_repository(&repos.root, window, cx);
        shown
    });
    let previous = flow.message(&friend);
    flow.write(&friend, "Only in auth");
    flow.progress(auth).await;
    flow.draw();
    let visible = flow.with(|this, _, _| {
        this.other_jobs()
            .iter()
            .any(|job| job.project == repos.root && job.repo == *auth)
            && !this.changing_files_here()
    });
    flow.idle().await;
    flow.slow_finished().await;
    let subject = subject(auth);
    let other = flow.message(&friend);
    let done = flow.done();
    flow.check(
        "a background commit stays visible and only changes its own repository",
        continuing
            && visible
            && previous == "friend's message"
            && other == "Only in auth"
            && subject == other
            && head(&friend) == before
            && done
                .as_ref()
                .is_some_and(|(_, text)| text.contains("auth") && text.contains("Committed")),
        format_args!(
            "visible {visible}, drafts {previous:?} {other:?}, commit {subject:?}, done {done:?}"
        ),
    );
    flow.with(|this, window, cx| this.choose_project(repos.root.clone(), window, cx));
    flow.idle().await;
    let restored = flow
        .with(|this, _, _| this.navigation.repo() == Some(auth) && this.other_jobs().is_empty());
    let (committed, draft) = (flow.message(auth), flow.message(&repos.core_repo));
    let staged = flow.status(auth).staged.len();
    flow.check(
        "the chooser returns to the last submodule with its current draft",
        restored && committed.is_empty() && draft == "core message" && staged == 0,
        format_args!("restored {restored}, drafts {committed:?} {draft:?}"),
    );
}

/// Repo terpisah agar riwayat skenario push tetap utuh.
async fn rewrite(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("rewrite");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    git(&repo, &["config", "user.name", "Gitok"]);
    git(&repo, &["config", "user.email", "gitok@example.invalid"]);
    git(&repo, &["commit", "--allow-empty", "-qm", "base"]);
    let base = head(&repo);
    let path = repo.join("a.txt");
    fs::write(&path, "first").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "subject\n\nbody"]);
    git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    fs::write(&path, "staged").unwrap();
    git(&repo, &["add", "a.txt"]);
    fs::write(&path, "local").unwrap();
    flow.open_project(&repo).await;
    flow.write(&repo, "my draft");
    flow.press("escape");
    flow.press(shortcuts::PALETTE);
    flow.query("Amend last commit");
    flow.press("enter");
    for edit in Edit::ALL {
        if edit == Edit::Undo {
            let commit = gitok_core::log(&repo, 1).unwrap().commits.remove(0);
            flow.with(|this, window, cx| {
                this.show_page(Page::History, cx);
                this.open_details(commit, None, cx);
                this.review(edit, window, cx);
            });
        }
        let start = Instant::now();
        let view = loop {
            let ready = flow.with(|this, _, cx| {
                let view = this.review.as_ref()?.upgrade()?;
                view.read(cx).revision.is_some().then_some(view)
            });
            if let Some(view) = ready {
                break view;
            }
            if start.elapsed() > PATIENCE {
                check::fail("the commit review did not open");
            }
            flow.pause(PAUSE).await;
        };
        flow.draw();
        if edit == Edit::Amend {
            let shown = flow.with(|_, window, cx| {
                let review = view.read(cx);
                let revision = review.revision.as_ref().unwrap();
                let shown = revision.published()
                    && revision.staged().len() == 1
                    && revision.changes().len() == 1
                    && review.message.read(cx).value() == "subject\n\nbody";
                review
                    .message
                    .clone()
                    .update(cx, |input, cx| input.set_value("amended", window, cx));
                shown
            });
            flow.check(
                "amend previews staged files, the full message and publication",
                shown,
                "wrong preview",
            );
        }
        view.update_in(flow.cx, |view, window, cx| view.submit(window, cx))
            .unwrap();
        drop(view);
        flow.idle().await;
        let draft = flow.message(&repo);
        let error = flow.error();
        let preserved = draft == "my draft"
            && fs::read_to_string(&path).unwrap() == "local"
            && error.is_empty();
        if edit == Edit::Amend {
            flow.check(
                "amend uses staged content and keeps the draft and local edits",
                preserved
                    && subject(&repo) == "amended"
                    && git(&repo, &["show", "HEAD:a.txt"]) == "staged",
                format_args!("draft {draft:?}, error {error:?}"),
            );
        } else {
            let changes = flow.with(|this, _, _| this.navigation.page() == Page::Changes);
            flow.check(
                "undo returns to Changes with the index and draft intact",
                preserved
                    && changes
                    && head(&repo) == base
                    && git(&repo, &["show", ":a.txt"]) == "staged",
                format_args!("draft {draft:?}, error {error:?}"),
            );
        }
        // Jendela yang tertutup tidak digambar otomatis. Dialog lama baru
        // dilepas setelah frame terakhir transisi keluar digambar.
        let start = Instant::now();
        while flow.with(|this, _, _| this.review.as_ref().and_then(WeakEntity::upgrade).is_some()) {
            if start.elapsed() > PATIENCE {
                check::fail("the commit review did not close");
            }
            flow.draw();
            flow.pause(PAUSE).await;
        }
    }
    flow.write(&repo, "local only");
    flow.commit().await;
    let local = head(&repo);
    for published in [false, true] {
        if published {
            git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
            flow.reload().await;
        }
        let activity = flow.with(|app, window, cx| app.show_activity(window, cx).unwrap());
        let start = Instant::now();
        while flow.with_window(|_, cx| activity.read(cx).log.is_none())
            && start.elapsed() < PATIENCE
        {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        let offered = flow.with_window(|_, cx| activity.read(cx).undo.clone());
        if !published && offered.is_some() {
            activity
                .update_in(flow.cx, |view, window, cx| view.review_undo(window, cx))
                .unwrap();
            flow.until("activity undo review", |app| {
                app.review.as_ref().and_then(WeakEntity::upgrade).is_some()
            })
            .await;
            flow.draw();
        }
        let review =
            flow.with(|app, _, _| app.review.as_ref().and_then(WeakEntity::upgrade).is_some());
        flow.press("escape");
        flow.draw();
        flow.pause(Duration::from_millis(350)).await;
        flow.draw();
        flow.check(
            if published {
                "activity hides Undo for a published commit"
            } else {
                "activity opens a review before undoing a local commit"
            },
            if published {
                offered.is_none() && head(&repo) == local
            } else {
                offered.as_ref() == Some(&local) && review && head(&repo) == local
            },
            format_args!("offered {offered:?}, review {review}"),
        );
    }
    flow.open_project(&repos.root).await;
}

/// Program lain benar-benar dibuka, di folder repo yang dipilih.
async fn outside(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = &repos.auth;
    flow.select(repo);
    flow.with(|this, _, cx| this.look_for_programs(cx));
    #[cfg(target_os = "macos")]
    terminal_opens(flow, repo).await;
    #[cfg(not(target_os = "macos"))]
    programs_open(flow, repo).await;

    let program = flow.with(|this, _, _| this.chosen_program(Kind::Terminal));
    let Some(program) = program else {
        // Di komputer ini tidak ada terminal yang dikenal.
        return;
    };
    let gone = repos.beside("missing");
    flow.with(|this, _, cx| this.open_outside(program, gone, cx));
    flow.until("an explanation", |this| this.notice.is_some())
        .await;
    let error = flow.error();
    flow.check(
        "opening a folder that is gone is explained",
        error.contains("was not found"),
        &error,
    );
}

/// Terminal sungguhan akan muncul di layar, jadi hanya di CI.
#[cfg(target_os = "macos")]
async fn terminal_opens(flow: &mut Flow<'_>, repo: &Path) {
    const NAME: &str = "Terminal opens in the folder of the repository";
    flow.until("the installed programs", |this| {
        this.chosen_program(Kind::Terminal).is_some()
    })
    .await;
    if env::var_os("CI").is_none() {
        println!("skipped  {NAME} (only in CI)");
        return;
    }
    flow.open_outside(Kind::Terminal, "terminal", repo).await;
    let folder = format!("\nn{}\n", repo.display());
    flow.until("a shell in that folder", |_| {
        let mut command = std::process::Command::new("lsof");
        let output = command.args(["-a", "-d", "cwd", "-Fn"]).output();
        output.is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains(&folder))
    })
    .await;
    let error = flow.error();
    flow.check(NAME, error.is_empty(), &error);
}

#[cfg(not(target_os = "macos"))]
async fn programs_open(flow: &mut Flow<'_>, repo: &Path) {
    let (terminal, argument) = match cfg!(windows) {
        true => (
            ("windows-terminal", "wt"),
            vec!["-d".to_owned(), ".".into()],
        ),
        false => (
            ("kitty", "kitty"),
            vec!["--directory".to_owned(), repo.display().to_string()],
        ),
    };
    let editor = (("zed", "zed"), vec![repo.display().to_string()]);
    let all = [
        (Kind::Terminal, (terminal, argument)),
        (Kind::Editor, editor),
    ];
    for (kind, ((id, name), arguments)) in all {
        let Some(file) = env::var_os(FAKE_PROGRAMS) else {
            check::fail(format_args!("{FAKE_PROGRAMS} is not set"));
        };
        let file = PathBuf::from(file).with_extension(name);
        flow.open_outside(kind, id, repo).await;
        flow.until("the program to start", |_| file.exists()).await;
        let received = fs::read_to_string(&file).unwrap_or_default();
        let mut lines = received.lines();
        let folder = lines.next().map(Path::new);
        let error = flow.error();
        flow.check(
            &format!("the chosen {kind:?} opens the folder of the repository"),
            folder == Some(repo) && lines.eq(arguments) && error.is_empty(),
            format_args!("{received:?}, error {error:?}"),
        );
    }
}

/// Apakah daftar Branches yang tampil sudah memuat `name`.
fn has_branch(this: &Gitok, name: &str) -> bool {
    matches!(
        &this.navigation.tab().listing,
        Some(Ok(Listing::Branches(all))) if all.iter().any(|branch| branch.name == name)
    )
}

async fn moving_merge(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("moving-merge");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "file.txt", "base\n");
    git(&repo, &["switch", "-c", "feature"]);
    save(&repo, "file.txt", "incoming\n");
    let incoming = head(&repo);
    git(&repo, &["switch", "main"]);
    save(&repo, "file.txt", "current\n");
    git(&repo, &["branch", "-f", "feature", "main"]);
    flow.open_project(&repo).await;
    let source = gitok_core::branches(&repo)
        .unwrap()
        .into_iter()
        .find(|b| b.name == "feature")
        .unwrap();
    let view = flow.with(|app, w, cx| app.preview_merge(source, "main".into(), w, cx).unwrap());
    for step in 0..3 {
        if step != 0 {
            if step == 1 {
                git(&repo, &["branch", "-f", "feature", &incoming]);
            } else {
                save(&repo, "other.txt", "later\n");
            }
            view.update_in(flow.cx, |v, w, cx| v.check(true, w, cx))
                .unwrap();
        }
        let start = Instant::now();
        while flow.with_window(|_, cx| view.read(cx).task.is_some()) && start.elapsed() < PATIENCE {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        let current = flow.with_window(|w, cx| {
            let active = w.has_active_dialog(cx);
            let v = view.read(cx);
            active
                && v.preview.as_ref().is_some_and(|p| {
                    p.has_conflicts == (step != 0)
                        && p.tips[0] == head(&repo)
                        && p.tips[1] == git(&repo, &["rev-parse", "feature"])
                })
                && (step == 0 || v.note.is_some())
        });
        flow.check(
            "changed merge tips require a new approval",
            current
                && !repo.join(".git/MERGE_HEAD").exists()
                && git(&repo, &["status", "--porcelain"]).is_empty(),
            format_args!("step {step}"),
        );
    }
    flow.press("escape");
    flow.open_project(&repos.root).await;
}

async fn confirm_merge(flow: &mut Flow<'_>, source: gitok_core::BranchEntry, conflicts: bool) {
    let view = flow.with(|app, w, cx| app.preview_merge(source, "main".into(), w, cx).unwrap());
    for approve in [false, true] {
        if approve {
            view.update_in(flow.cx, |v, w, cx| v.check(true, w, cx))
                .unwrap();
        }
        let start = Instant::now();
        while flow.with_window(|_, cx| view.read(cx).task.is_some()) && start.elapsed() < PATIENCE {
            flow.pause(PAUSE).await;
        }
        if !approve {
            flow.draw();
            let (predicted, note) = flow.with_window(|_, cx| {
                let v = view.read(cx);
                (v.preview.as_ref().map(|p| p.has_conflicts), v.note.clone())
            });
            flow.check(
                "merge preview predicts the conflict state before approval",
                predicted == Some(conflicts),
                format_args!("{predicted:?} {note:?}"),
            );
        }
    }
}

/// Mengganti nama, menggabungkan, dan menghapus branch, dari halaman Branches.
async fn branching(flow: &mut Flow<'_>, repos: &Repos) {
    let root = &repos.root;
    flow.select(root);
    flow.with(|this, _, cx| this.show_page(Page::Branches, cx));
    flow.listed().await;

    // Branch dengan satu commit sendiri, dibuat dari luar Gitok.
    let before = head(root);
    git(root, &["switch", "--quiet", "--create", "topic"]);
    fs::write(root.join("topic.txt"), "from topic\n").expect("topic file");
    git(root, &["add", "--", "topic.txt"]);
    git(root, &["commit", "--quiet", "--message", "Topic"]);
    git(root, &["switch", "--quiet", "main"]);
    flow.reload().await;
    flow.until("the branch list to include topic", |this| {
        has_branch(this, "topic")
    })
    .await;

    let find = |flow: &mut Flow<'_>, name: &str| {
        flow.with(|this, _, _| match &this.navigation.tab().listing {
            Some(Ok(Listing::Branches(all))) => {
                all.iter().find(|branch| branch.name == name).cloned()
            }
            _ => None,
        })
    };
    let Some(topic_branch) = find(flow, "topic") else {
        check::fail("the new branch was not listed");
    };

    // Dialognya terbuka dengan nama lamanya, dan digambar.
    flow.with(|this, window, cx| this.open_rename(&topic_branch, window, cx));
    flow.until("the rename dialog to open", |this| {
        this.rename.as_ref().and_then(WeakEntity::upgrade).is_some()
    })
    .await;
    let view = flow
        .with(|this, _, _| this.rename.as_ref().and_then(WeakEntity::upgrade))
        .expect("the rename dialog did not open");
    flow.draw();
    let prefill = flow.with(|_, _, cx| view.read(cx).name.read(cx).value() == "topic");
    view.update_in(flow.cx, |view, window, cx| {
        view.name
            .update(cx, |input, cx| input.set_value("topic-new", window, cx));
        view.submit(window, cx);
    })
    .unwrap();
    flow.idle().await;
    flow.until("the renamed branch to be listed", |this| {
        has_branch(this, "topic-new")
    })
    .await;
    let renamed = find(flow, "topic-new").is_some() && find(flow, "topic").is_none();
    flow.check(
        "a rename keeps the commit and the branch you are on",
        prefill
            && renamed
            && git(root, &["log", "-1", "--format=%s", "topic-new"]) == "Topic"
            && head(root) == before,
        format_args!("prefill {prefill}, renamed {renamed}"),
    );

    // Menggabungkannya ke main lewat tombol barisnya.
    let tip = git(root, &["rev-parse", "topic-new"]);
    let Some(merged_branch) = find(flow, "topic-new") else {
        check::fail("the renamed branch was not listed");
    };
    confirm_merge(flow, merged_branch, false).await;
    // Pesan hanya tampil empat detik. Baca segera setelah merge, sebelum
    // menunggu semua submodule dibaca ulang.
    flow.until("the merge to finish", |this| this.operations.is_idle())
        .await;
    let done = flow.done();
    flow.idle().await;
    flow.draw();
    let error = flow.error();
    flow.check(
        "a fast-forward merge brings the branch in",
        head(root) == tip
            && fs::read_to_string(root.join("topic.txt")).unwrap() == "from topic\n"
            && done
                .as_ref()
                .is_some_and(|(_, text)| text.contains("Fast-forwarded")),
        format_args!("done {done:?}, error {error}"),
    );

    // Penghapusan menunggu persetujuan; keluar dari dialog membatalkannya.
    flow.reload().await;
    let Some(merged_branch) = find(flow, "topic-new") else {
        check::fail("the merged branch was not listed");
    };
    flow.with(|this, window, cx| {
        let question = Question {
            title: "Delete branch topic-new".into(),
            description: format!(
                "The local branch {} will be deleted. Git refuses while its commits \
                 are not merged anywhere yet.",
                "topic-new"
            ),
            button: "Delete branch",
        };
        this.confirm(
            question,
            root.clone(),
            Action::DeleteBranch(merged_branch.clone()),
            window,
            cx,
        );
    });
    flow.draw();
    flow.press("escape");
    flow.draw();
    let kept = find(flow, "topic-new").is_some();
    // Menyetujuinya menghapus branch yang sudah tergabung.
    flow.with(|this, window, cx| {
        this.act(
            root.clone(),
            Action::DeleteBranch(merged_branch),
            window,
            cx,
        );
    });
    flow.idle().await;
    flow.until("the deleted branch to leave the list", |this| {
        !has_branch(this, "topic-new")
    })
    .await;
    let gone = find(flow, "topic-new").is_none();
    flow.check(
        "a merged branch is deleted only after it is approved",
        kept && gone && git(root, &["branch", "--list", "topic-new"]).is_empty(),
        format_args!("kept {kept}"),
    );

    let view = flow.with(|app, window, cx| app.show_activity(window, cx).unwrap());
    flow.draw();
    let start = Instant::now();
    while flow.with_window(|_, cx| view.read(cx).log.is_none()) && start.elapsed() < PATIENCE {
        flow.pause(PAUSE).await;
    }
    let (tip, has_log) = view
        .update_in(flow.cx, |view, _, cx| {
            view.history = true;
            cx.notify();
            (
                view.deleted_tip().unwrap(),
                view.log
                    .as_ref()
                    .is_some_and(|log| log.as_ref().is_ok_and(|entries| !entries.is_empty())),
            )
        })
        .unwrap();
    flow.draw();
    let original = head(root);
    let hash = tip.oid.clone();
    view.update_in(flow.cx, |view, window, cx| view.preview(tip, window, cx))
        .unwrap();
    flow.until("deleted branch preview", |app| {
        app.navigation
            .tab()
            .commit
            .as_ref()
            .is_some_and(|opened| opened.details.is_some())
    })
    .await;
    let input = flow.with(|app, window, cx| app.recovery_dialog(window, cx).unwrap());
    flow.draw();
    let label = flow.with(|app, window, cx| {
        let name = input.read(cx).value().to_string();
        app.recover(root, &hash, &input, window, cx);
        name
    });
    flow.idle().await;
    let restored = gitok_core::branch_tip(root, &label).is_ok_and(|c| c.oid == hash);
    flow.check(
        "activity shows the reflog and recovers a deleted branch without switching",
        has_log
            && restored
            && head(root) == original
            && git(root, &["branch", "--show-current"]) == "main",
        format_args!("log {has_log}, restored {restored}"),
    );
    flow.with(|app, _, cx| {
        app.close_commit(cx);
        app.show_page(Page::Branches, cx);
    });

    // Merge yang bentrok menunggu dibereskan, lalu commit biasa menyelesaikannya.
    git(root, &["switch", "--quiet", "--create", "conflicting"]);
    fs::write(root.join("topic.txt"), "topic version\n").expect("topic file");
    git(
        root,
        &["commit", "--quiet", "--all", "--message", "Conflicting"],
    );
    git(root, &["switch", "--quiet", "main"]);
    fs::write(root.join("topic.txt"), "main version\n").expect("topic file");
    git(
        root,
        &["commit", "--quiet", "--all", "--message", "On main"],
    );
    flow.reload().await;
    flow.until("the conflicting branch to be listed", |this| {
        has_branch(this, "conflicting")
    })
    .await;
    let Some(conflicting_branch) = find(flow, "conflicting") else {
        check::fail("the conflicting branch was not listed");
    };
    confirm_merge(flow, conflicting_branch, true).await;
    flow.idle().await;
    let error = flow.error();
    let draft = flow.message(root);
    flow.check(
        "a conflicted merge waits to be resolved",
        error.contains("both branches") && draft.contains("conflicting"),
        format_args!("error {error:?}, draft {draft:?}"),
    );
    flow.draw();
    flow.click_control(RESOLVE_CONFLICT);
    let opened = flow.with(|app, _, _| {
        app.resolver
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .is_some()
            && app
                .navigation
                .tab()
                .file
                .as_ref()
                .is_some_and(|file| file.change.path == Path::new("topic.txt"))
    });
    flow.check(
        "Resolve opens the actual conflict after the predicted merge",
        opened,
        "resolver missing or wrong path",
    );
    if opened {
        flow.press("escape");
    }
    fs::write(root.join("topic.txt"), "merged\n").expect("topic file");
    git(root, &["add", "--", "topic.txt"]);
    // Konfliknya dibereskan di luar Gitok, jadi statusnya dibaca ulang dulu.
    flow.reload().await;
    flow.commit().await;
    flow.draw();
    let parents = git(root, &["rev-list", "--parents", "--max-count=1", "HEAD"])
        .split(' ')
        .count();
    flow.check(
        "committing resolves the merge with both parents",
        parents == 3
            && git(root, &["status", "--porcelain"]).is_empty()
            && fs::read_to_string(root.join("topic.txt")).unwrap() == "merged\n",
        format_args!("parents {parents}"),
    );
}

/// Dialog checkout dari History, lalu kembali ke branch dari Branches.
async fn checkout_commit(flow: &mut Flow<'_>, repo: &Path) {
    let before = head(repo);
    let commit = gitok_core::log(repo, 2).unwrap().commits.remove(1);
    let target = commit.oid.clone();
    flow.with(|this, _, cx| {
        this.show_page(Page::History, cx);
        this.open_details(commit, None, cx);
    });
    flow.listed().await;
    flow.draw();
    flow.with(|this, window, cx| this.confirm_checkout(window, cx));
    let opened = flow.with(|_, window, cx| window.has_active_dialog(cx));
    flow.press("escape");
    flow.idle().await;
    let kept = flow
        .with(|this, window, cx| !window.has_active_dialog(cx) && this.reviewing(repo, &target));
    flow.check(
        "cancelling checkout keeps the branch and the open commit",
        opened
            && kept
            && head(repo) == before
            && git(repo, &["branch", "--show-current"]) == "main",
        &target,
    );

    flow.with(|this, window, cx| this.confirm_checkout(window, cx));
    // Fokus awal ada di Cancel. Pindah ke Check out commit.
    flow.press("tab");
    flow.press("enter");
    flow.idle().await;
    let branch = flow.status(repo).branch;
    let page = flow.with(|this, _, _| this.navigation.page());
    let error = flow.error();
    flow.check(
        "checkout opens Changes with HEAD detached at the selected commit",
        page == Page::Changes
            && branch.is_detached()
            && head(repo) == target
            && git(repo, &["rev-parse", "main"]) == before
            && error.is_empty(),
        format_args!("{page:?}, {branch:?}, {error}"),
    );
    flow.with(|this, _, cx| this.show_page(Page::Branches, cx));
    flow.listed().await;
    flow.draw();
    let main = gitok_core::branches(repo)
        .unwrap()
        .into_iter()
        .find(|b| b.name == "main")
        .unwrap();
    flow.with(|this, window, cx| this.act_here(Some(Action::Switch(main)), window, cx));
    flow.idle().await;
    let branch = flow.status(repo).branch;
    flow.check(
        "switching back reattaches HEAD to the unchanged branch",
        branch.label() == "main" && head(repo) == before,
        format_args!("{branch:?}"),
    );
}

/// Isi pilihan folder tanpa membuka dialog sistem. Pekerjaan selanjutnya
/// memakai dialog, antrean, Git, dan daftar Projects sungguhan.
async fn create_projects(flow: &mut Flow<'_>, repos: &Repos) {
    let open = |flow: &mut Flow<'_>, mode| {
        flow.with(|this, window, cx| this.open_chooser(window, cx));
        flow.draw();
        flow.with(|this, window, cx| {
            this.open_setup(mode, window, cx);
            this.setup
                .as_ref()
                .and_then(WeakEntity::upgrade)
                .expect("project dialog")
        })
    };
    let folder = repos.beside("new project");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("draft"), "not ready").unwrap();
    let init = open(flow, Mode::Init);
    flow.draw();
    init.update_in(flow.cx, |view, window, cx| {
        view.folder = Some(folder.clone());
        view.submit(window, cx);
    })
    .unwrap();
    flow.idle().await;
    let initial = flow.status(&folder);
    flow.check(
        "Initialize opens the new project without staging existing files",
        initial.branch.oid.is_none()
            && initial.staged.is_empty()
            && initial.unstaged.len() == 1
            && flow.projects()[0] == "new project",
        format_args!("{initial:?}"),
    );
    let clone = open(flow, Mode::Clone);
    let source = repos.beside("auth.git");
    let before = flow.projects();
    flow.draw();
    clone
        .update_in(flow.cx, |view, window, cx| {
            view.folder = Some(folder.clone());
            view.url.update(cx, |input, cx| {
                input.set_value(source.display().to_string(), window, cx)
            });
            view.submit(window, cx);
        })
        .unwrap();
    flow.idle().await;
    let problem = flow.with(|_, _, cx| clone.read(cx).problem.clone().unwrap_or_default());
    let kept = flow.with(|this, _, _| this.is_open_now(&folder));
    flow.check(
        "Clone refuses a nonempty folder and keeps the project list intact",
        kept && problem.contains("not empty")
            && before == flow.projects()
            && fs::read(folder.join("draft")).unwrap() == b"not ready",
        &problem,
    );

    let target = repos.beside("copy");
    flow.slow_down(&[" clone "]);
    clone
        .update_in(flow.cx, |view, window, cx| {
            view.folder = target.parent().map(Path::to_owned);
            view.name
                .update(cx, |input, cx| input.set_value("copy", window, cx));
            view.submit(window, cx);
            view.submit(window, cx);
        })
        .unwrap();
    flow.slow_started().await;
    let progress = flow.progress(&target).await;
    flow.draw();
    flow.with(|this, _, _| this.operations.cancel(&target));
    flow.idle().await;
    let count = flow.slow_counts().0;
    flow.stop_counting();
    let problem = flow.with(|_, _, cx| clone.read(cx).problem.clone().unwrap_or_default());
    flow.check(
        "a slow clone starts once and cancellation leaves the form open",
        count == 1
            && progress == "Cloning repository..."
            && problem.contains("cancelled")
            && !target.exists()
            && before == flow.projects(),
        format_args!("{progress}, {count}, {problem}"),
    );
    clone
        .update_in(flow.cx, |view, window, cx| view.submit(window, cx))
        .unwrap();
    flow.idle().await;
    let opened = flow.with(|this, _, _| this.is_open_now(&target) && !this.shows_chooser());
    flow.check(
        "retrying Clone opens the selected remote and remembers the clone",
        opened && head(&target) == head(&source) && flow.projects()[0] == "copy",
        format_args!("{:?}", flow.projects()),
    );
    flow.open_project(&repos.root).await;
}

/// Dari grafik ke versi lama, lalu ikuti baris yang bertahan setelah rename.
async fn file_history(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("timeline");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    let long = "modul-riwayat-dengan-nama-panjang-untuk-menguji-lebar-kolom-1234567890-new.txt";
    save(&repo, "old.txt", "first\nold\n");
    let original = head(&repo);
    git(&repo, &["switch", "-qc", "side"]);
    save(&repo, "other.txt", "other branch");
    git(&repo, &["switch", "-q", "main"]);
    git(&repo, &["mv", "old.txt", long]);
    git(&repo, &["commit", "-qm", "Rename"]);
    save(&repo, long, "first\nnew\n");
    flow.open_project(&repo).await;
    flow.with(|this, _, cx| this.show_page(Page::History, cx));
    flow.listed().await;
    flow.draw();
    let count = |this: &Gitok| match &this.navigation.tab().listing {
        Some(Ok(Listing::History { commits, .. })) => *commits,
        _ => 0,
    };
    let current = flow.with(|this, _, cx| {
        let current = count(this);
        this.navigation.set_history_scope(true);
        this.load_listing(cx);
        current
    });
    flow.listed().await;
    flow.draw();
    let all = flow.with(|this, _, _| count(this));
    flow.check(
        "the graph can include an unmerged branch",
        current == 3 && all == 4,
        format_args!("{current} current, {all} total"),
    );

    let side = gitok_core::Ref {
        kind: gitok_core::RefKind::Branch,
        name: "side".into(),
    };
    let tip = head(&repo);
    for (filter, expected) in [
        (Some(gitok_core::GraphFilter::Solo(side.clone())), 2),
        (Some(gitok_core::GraphFilter::Hide(side)), 3),
        (None, 4),
    ] {
        flow.with(|app, _, cx| app.filter_graph(filter, cx));
        flow.listed().await;
        flow.draw();
        let n = flow.with(|app, _, _| count(app));
        flow.check(
            "Solo, Hide and Show All preserve HEAD",
            n == expected && head(&repo) == tip,
            format_args!("{n} of {expected}"),
        );
    }
    flow.with(|this, window, cx| this.pick_history_file(window, cx));
    flow.query("new.txt");
    let start = Instant::now();
    while flow.palette_state().1 != 1 && start.elapsed() < Duration::from_secs(5) {
        flow.pause(PAUSE).await;
    }
    flow.press("enter");
    flow.until("file history", |this| {
        this.navigation
            .tab()
            .timeline
            .as_ref()
            .is_some_and(|v| v.history.is_some())
    })
    .await;
    flow.pause(Duration::from_millis(300)).await;
    flow.press("up");
    let start = Instant::now();
    let path = loop {
        flow.draw();
        let path = flow.with(|this, _, cx| {
            this.navigation
                .tab()
                .file
                .as_ref()
                .and_then(|f| f.shown_path(cx))
        });
        if path.is_some() || start.elapsed() > Duration::from_secs(5) {
            break path;
        }
        flow.pause(PAUSE).await;
    };
    flow.check(
        "file history opens a diff under its pre-rename name",
        path.as_deref() == Some("old.txt"),
        format_args!("{path:?}"),
    );
    flow.press("up");
    flow.press("up");
    flow.with(|this, window, cx| this.show_blame(window, cx));
    flow.until("line history", |this| {
        this.navigation
            .tab()
            .timeline
            .as_ref()
            .and_then(|v| v.blame.as_ref())
            .is_some_and(|b| b.lines.is_some())
    })
    .await;
    for theme in [Scheme::Light, Scheme::Dark, Scheme::Paper, Scheme::Midnight] {
        flow.with(|this, window, cx| {
            this.choose_appearance(
                Appearance {
                    theme,
                    font: FontSize::Large,
                },
                window,
                cx,
            )
        });
        flow.draw();
        let (fixed, correct) = flow.with(|this, window, cx| {
            let fonts = window.text_system();
            let mono = fonts.resolve_font(&gpui_kit::font(cx.theme().mono_font_family.clone()));
            let advance = |ch| fonts.layout_width(mono, window.rem_size(), ch);
            let fixed = advance('0') > px(0.)
                && "123456789abcdef"
                    .chars()
                    .all(|ch| advance(ch) == advance('0'));
            let correct = this
                .navigation
                .tab()
                .timeline
                .as_ref()
                .and_then(|view| view.blame.as_ref())
                .and_then(|blame| blame.lines.as_ref())
                .is_some_and(
                    |lines| matches!(lines,Ok(lines) if lines.len()==2 && lines[0].oid.as_ref() == original),
                );
            (fixed, correct)
        });
        flow.check(
            "Blame renders a long path with fixed-width IDs and numbers",
            fixed && correct,
            format_args!("theme {theme:?}, fixed {fixed}, lines {correct}"),
        );
    }
    flow.with(|this, window, cx| this.choose_appearance(Appearance::default(), window, cx));
    flow.draw();
    flow.press("down");
    flow.press("enter");
    flow.until("the commit that introduced the first line", |this| {
        this.navigation
            .tab()
            .commit
            .as_ref()
            .is_some_and(|c| c.details.is_some())
    })
    .await;
    flow.draw();
    let correct = flow.with(|this, _, cx| {
        let correct = this
            .navigation
            .tab()
            .commit
            .as_ref()
            .is_some_and(|c| c.commit.oid == original && matches!(c.details, Some(Ok(_))));
        this.back(cx);
        correct
    });
    flow.draw();
    let latest = head(&repo);
    let restored =
        flow.with(|this, _, cx| {
            let blame = this
                .navigation
                .tab()
                .timeline
                .as_ref()
                .is_some_and(|v| v.blame.is_some());
            this.back(cx);
            blame
                && this.navigation.tab().file.as_ref().is_some_and(
                    |file| matches!(&file.source, Source::Commit(c) if c.oid == latest),
                )
        });
    flow.check(
        "Blame opens the original commit and Back restores the selected revision",
        correct && restored,
        format_args!("commit {correct}, restored {restored}"),
    );
    flow.with(|this, _, cx| this.show_page(Page::Changes, cx));
    flow.open_project(&repos.root).await;
}

async fn all_changes(flow: &mut Flow<'_>, repos: &Repos) {
    use super::all_changes::GroupBy;
    let a = repos.beside("alpha").join("service");
    let b = repos.beside("beta").join("service");
    for (repo, branch) in [(&a, "alpha-main"), (&b, "feature")] {
        fs::create_dir_all(repo).unwrap();
        git(repo, &["init", "-qb", branch]);
        save(repo, "same.txt", "before\n");
    }
    fs::write(a.join("same.txt"), "alpha staged\n").unwrap();
    git(&a, &["add", "same.txt"]);
    fs::write(a.join("same.txt"), "alpha unstaged\n").unwrap();
    fs::write(b.join("same.txt"), "beta only\n").unwrap();
    flow.with(|app, window, cx| {
        let saved = app
            .chooser
            .projects
            .save_workspace(None, "All Changes test", &[a.clone(), b.clone()])
            .unwrap();
        app.open_workspace(saved, window, cx);
    });
    flow.idle().await;
    flow.write(&a, "Keep alpha");
    flow.write(&b, "Commit beta");
    flow.with(|app, _, cx| {
        app.group_repo(&a, "Alpha only", cx);
        app.open_all_changes(cx);
    });
    flow.draw();
    let counts = flow.with(|app, _, _| {
        [GroupBy::Project, GroupBy::Kind, GroupBy::Repository].map(|by| app.overview_counts(by))
    });
    flow.check(
        "All Changes separates partially staged sides and groups equal file names",
        counts == [(2, 3), (1, 3), (2, 3)],
        format_args!("{counts:?}"),
    );
    // Prepaint juga mengukur baris yang terpotong di bawah daftar pendek.
    // Gulir sebelum mengukur supaya klik mengenai baris, bukan panel di bawah.
    flow.with(|app, _, cx| {
        app.reveal_overview_file(&b);
        cx.notify();
    });
    flow.click_overview(&b, OVERVIEW_FILE).await;
    flow.idle().await;
    let selected = flow.with(|app, _, _| {
        app.navigation.repo() == Some(&b)
            && app.navigation.tab().file.as_ref().is_some_and(|file| {
                file.source == Source::Area(Area::Unstaged)
                    && file.change.path == Path::new("same.txt")
            })
            && app
                .selected_repo()
                .unwrap()
                .status()
                .unwrap()
                .branch
                .label()
                == "feature"
    });
    let target = flow.with(|app, _, _| {
        let file = app.navigation.tab().file.as_ref();
        format!(
            "repo {:?}, file {:?}, unstaged {}",
            app.navigation.repo(),
            file.map(|f| &f.change.path),
            file.is_some_and(|f| f.source == Source::Area(Area::Unstaged))
        )
    });
    flow.check("review targets beta on feature", selected, target);
    flow.press("up");
    let previous = flow.with(|app, _, _| {
        app.navigation.repo() == Some(&a)
            && app
                .navigation
                .tab()
                .file
                .as_ref()
                .is_some_and(|file| file.source == Source::Area(Area::Unstaged))
    });
    flow.press("down");
    let returned = flow.with(|app, _, _| app.navigation.repo() == Some(&b));
    flow.check(
        "arrows cross group headings and distinguish equal repository and file names",
        previous && returned,
        format_args!("{previous} {returned}"),
    );
    flow.click_overview(&b, OVERVIEW_TOGGLE).await;
    flow.idle().await;
    let index = |repo: &Path| git(repo, &["show", ":same.txt"]);
    flow.check(
        "stage affects only beta",
        index(&a) == "alpha staged" && index(&b) == "beta only",
        format_args!("{} / {}", index(&a), index(&b)),
    );
    flow.click_overview(&b, OVERVIEW_TOGGLE).await;
    flow.idle().await;
    flow.check(
        "unstage preserves alpha's partial index",
        index(&a) == "alpha staged" && index(&b) == "before",
        format_args!("{} / {}", index(&a), index(&b)),
    );
    let filtered = flow.with(|app, window, cx| {
        app.filter_changes(Some("Alpha only".to_owned()), window, cx);
        app.overview_counts(GroupBy::Repository)
    });
    let alpha = flow.message(&a);
    flow.check(
        "a group shows only its own repository and draft",
        filtered == (1, 2) && alpha == "Keep alpha",
        format_args!("{filtered:?} {alpha}"),
    );
    flow.with(|app, window, cx| {
        // Menghapus filter membuat posisi gulir baru. Di jendela pendek,
        // baris beta bisa berada di luar daftar yang digambar.
        app.filter_changes(None, window, cx);
        app.reveal_overview_file(&b);
    });
    flow.click_overview(&b, OVERVIEW_TOGGLE).await;
    flow.idle().await;
    if flow.with(|app, _, _| app.navigation.repo() == Some(&b)) {
        flow.commit().await;
    }
    let result = flow.done();
    flow.check(
        "All Changes identifies the committed repository in its result",
        result
            .as_ref()
            .is_some_and(|(_, text)| text.contains("beta") && text.contains("Committed")),
        format_args!("{result:?}"),
    );
    let kept = flow.message(&a);
    let cleared = flow.message(&b);
    flow.check(
        "committing beta preserves alpha's draft, index and working file",
        subject(&b) == "Commit beta"
            && cleared.is_empty()
            && kept == "Keep alpha"
            && index(&a) == "alpha staged"
            && fs::read_to_string(a.join("same.txt")).unwrap() == "alpha unstaged\n"
            && subject(&a) == "Edit same.txt",
        format_args!("{} {kept:?} {cleared:?}", subject(&b)),
    );
    fs::write(a.join("same.txt"), "alpha line\n".repeat(120)).unwrap();
    flow.reload().await;
    flow.select(&a);
    flow.with(|app, _, cx| app.show_page(Page::Changes, cx));
    flow.open_file(Path::new("same.txt"));
    let loaded = |app: &mut Gitok| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| f.patch_text().is_some())
    };
    flow.until("alpha patch", loaded).await;
    flow.draw();
    flow.with(|app, _, cx| {
        use gpui_kit::component::diff::{DiffLinePosition, DiffSide};
        app.navigation
            .tab()
            .file
            .as_ref()
            .unwrap()
            .view
            .update(cx, |view, cx| {
                view.scroll_to_line(
                    DiffLinePosition::new("same.txt", DiffSide::Modified, 40),
                    cx,
                );
            });
    });
    flow.draw();
    let position = |flow: &mut Flow<'_>| {
        flow.with(|app, _, cx| {
            app.navigation
                .tab()
                .file
                .as_ref()?
                .reading_position(cx)
                .map(|line| line.line())
        })
    };
    let before = position(flow);
    flow.with(|app, window, cx| app.open_repo_tab(&b, window, cx));
    flow.draw();
    let beta = flow
        .with(|app, _, _| app.navigation.repo() == Some(&b) && app.navigation.tab().file.is_none());
    flow.write(&b, "Unfinished beta");
    flow.click_control(OTHER_TAB);
    flow.until("restored alpha patch", loaded).await;
    let start = Instant::now();
    loop {
        flow.draw();
        if position(flow) == before || start.elapsed() >= SLOW {
            break;
        }
        flow.pause(PAUSE).await;
    }
    let after = position(flow);
    flow.check(
        "repository tabs restore the diff reading position",
        before.is_some_and(|n| n > 1) && before == after,
        format_args!("{before:?} -> {after:?}"),
    );
    let restored = flow.with(|app, _, _| {
        app.navigation.repo() == Some(&a)
            && app.navigation.tab().file.as_ref().is_some_and(|file| {
                file.change.path == Path::new("same.txt")
                    && file.source == Source::Area(Area::Unstaged)
            })
    });
    let drafts = flow.message(&a) == "Keep alpha" && flow.message(&b) == "Unfinished beta";
    flow.check(
        "repository tabs restore the selected file and independent drafts",
        beta && restored && drafts,
        format_args!("beta {beta}, file {restored}, drafts {drafts}"),
    );
    flow.slow_down(&[" commit --quiet"]);
    flow.with(|app, window, cx| app.commit(window, cx));
    flow.slow_started().await;
    flow.progress(&a).await;
    flow.click_control(CLOSE_TAB);
    flow.draw();
    let running = flow
        .with(|app, _, _| app.navigation.repo() == Some(&b) && app.operations.shown(&a).is_some());
    flow.slow_finished().await;
    let committed = subject(&a) == "Keep alpha" && flow.message(&b) == "Unfinished beta";
    flow.check(
        "closing a tab keeps its commit running in its original repository",
        running && committed,
        format_args!("running {running}, committed {committed}"),
    );
    flow.open_project(&repos.root).await;
}

/// Dialog workspace, pemindaian, penyimpanan dan navigasi antarrepositori.
/// Seperti Clone, pilihan dialog folder sistem diberikan oleh tes.
async fn workspaces(flow: &mut Flow<'_>, repos: &Repos) {
    let open = |flow: &mut Flow<'_>, previous| {
        flow.with(|this, window, cx| this.open_chooser(window, cx));
        flow.draw();
        flow.with(|this, window, cx| {
            this.edit_workspace(previous, window, cx);
            this.workspace_editor
                .as_ref()
                .and_then(WeakEntity::upgrade)
                .expect("workspace dialog")
        })
    };
    let folder = repos.beside("workspace candidates");
    let included = folder.join("client");
    let excluded = folder.join("server");
    for path in [&included, &excluded] {
        fs::create_dir_all(path).unwrap();
        git(path, &["init", "-q", "-b", "main"]);
    }
    let copy = repos.beside("copy");
    let view = open(flow, None);
    flow.draw();
    for (folders, scan) in [
        (vec![copy.clone(), copy.clone()], false),
        (vec![folder], true),
    ] {
        view.update_in(flow.cx, |view, _, cx| view.read_folders(folders, scan, cx))
            .unwrap();
        let started = Instant::now();
        while flow.with(|_, _, cx| view.read(cx).is_reading()) {
            if started.elapsed() > PATIENCE {
                check::fail("workspace scan timed out");
            }
            flow.pause(PAUSE).await;
        }
        flow.draw();
    }
    view.update_in(flow.cx, |view, window, cx| {
        view.name
            .update(cx, |input, cx| input.set_value("Team", window, cx));
        view.toggle(1, cx);
        view.submit(window, cx);
    })
    .unwrap();
    flow.idle().await;
    flow.draw();
    let saved = Projects::load(folders::settings())
        .0
        .last_workspace()
        .cloned()
        .expect("saved workspace");
    let members = flow.with(|this, _, _| this.project.workspace().unwrap().folders());
    flow.check(
        "manual and scanned repositories open together without duplicates",
        saved.name == "Team"
            && saved.roots == [copy.clone(), included.clone()]
            && members == saved.roots
            && !members.contains(&excluded),
        format_args!("{saved:?} {members:?}"),
    );
    // Dua sisi berbeda di clone sementara, tanpa mengubah remote sungguhan.
    let incoming = git(
        &copy,
        &["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "Incoming"],
    );
    git(
        &copy,
        &["update-ref", "refs/remotes/origin/main", &incoming],
    );
    git(&copy, &["commit", "--allow-empty", "-qm", "Outgoing"]);
    fs::write(included.join("draft.txt"), "first\n").unwrap();
    git(&included, &["add", "draft.txt"]);
    fs::write(included.join("draft.txt"), "first\nsecond\n").unwrap();
    flow.reload().await;
    flow.draw();
    let summaries = flow.with(|this, _, _| this.project.summaries.clone());
    let labels = summaries
        .iter()
        .map(|row| row.description.as_str())
        .collect::<Vec<_>>();
    let arrows = super::repositories::sync_label(&flow.status(&copy).branch);
    flow.check(
        "the sidebar separates incoming and outgoing commits and counts a partially staged file once",
        labels == ["main, 0 changed paths, 1 to pull, 1 to push", "main, 1 changed path, no remote"]
            && arrows.as_deref() == Some("↓1 ↑1"),
        format_args!("{labels:?} {arrows:?}"),
    );
    for filter in [
        super::repositories::Filter::Unpushed,
        super::repositories::Filter::Behind,
    ] {
        let visible = flow.with(|app, _, cx| {
            app.show_filters = true;
            app.sidebar_filter = filter;
            app.visible_repos(cx)
        });
        flow.check(
            "incoming and outgoing filters select the right repository",
            visible == [0],
            format_args!("{visible:?}"),
        );
    }
    flow.with(|app, window, cx| app.clear_repo_filters(window, cx));
    flow.select(&included);
    flow.draw();
    let selected = flow.with(|this, _, _| this.selected_repo().unwrap().path.clone());
    let edit = open(flow, Some(saved));
    flow.draw();
    edit.update_in(flow.cx, |view, window, cx| {
        view.name
            .update(cx, |input, cx| input.set_value("Client work", window, cx));
        view.submit(window, cx);
    })
    .unwrap();
    flow.idle().await;
    let stored = Projects::load(folders::settings()).0;
    let renamed = stored.last_workspace().unwrap().clone();
    let stayed = flow.with(|this, _, _| this.navigation.repo() == Some(&included));
    flow.check(
        "renaming a workspace keeps its selected repository and membership",
        stored.workspaces().len() == 1
            && renamed.name == "Client work"
            && selected == included
            && stayed
            && renamed.roots == members,
        format_args!("{renamed:?}"),
    );
    let edit = open(flow, Some(renamed.clone()));
    edit.update_in(flow.cx, |view, _, cx| view.toggle(0, cx))
        .unwrap();
    flow.draw();
    flow.press("escape");
    flow.open_project(&copy).await;
    let alone =
        flow.with(|this, _, _| this.project.saved.is_none() && !this.project.contains(&included));
    flow.with(|this, window, cx| this.open_chooser(window, cx));
    flow.draw();
    flow.with(|this, window, cx| this.choose_workspace(renamed.clone(), window, cx));
    flow.idle().await;
    flow.reload().await;
    let restored = flow.with(|this, _, _| {
        this.project.saved.as_ref() == Some(&renamed)
            && this.project.contains(&included)
            && this.project.contains(&copy)
    });
    flow.check(
        "cancelling edits keeps the workspace available after opening a single project",
        alone && restored,
        format_args!("single {alone}, restored {restored}"),
    );
    flow.select(&included);
    flow.write(&included, "Keep this draft");
    let add = flow.with(|app, window, cx| {
        app.add_repository(window, cx);
        app.workspace_editor
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .unwrap()
    });
    add.update_in(flow.cx, |view, _, cx| {
        view.read_folders(vec![excluded.clone()], false, cx)
    })
    .unwrap();
    let start = Instant::now();
    while flow.with_window(|_, cx| add.read(cx).is_reading()) && start.elapsed() < PATIENCE {
        flow.pause(PAUSE).await;
    }
    add.update_in(flow.cx, |view, window, cx| view.submit(window, cx))
        .unwrap();
    flow.idle().await;
    let stayed = flow.with(|app, _, cx| {
        app.group_repo(&included, "Clients", cx);
        app.group_repo(&excluded, "Servers", cx);
        app.pin_repo(&excluded, cx);
        use super::repositories::{Color, Label, Symbol};
        app.label_repo(&excluded, Some(Label(Symbol::Tag, Color::Green)), cx);
        app.project.contains(&excluded)
            && app.navigation.repo() == Some(&included)
            && app.visible_repos(cx) == [2, 1, 2, 0]
            && super::repositories::Layout::load().is_ok_and(|layout| layout == app.sidebar)
    });
    flow.draw();
    let draft = flow.message(&included);
    flow.check(
        "adding a repository preserves the selected project and draft, groups and pins persist",
        stayed && draft == "Keep this draft",
        format_args!("{stayed} {draft}"),
    );
    flow.with(|app, window, cx| app.choose_label(&excluded, window, cx));
    flow.draw();
    let cleared = flow.with(|app, window, cx| {
        use gpui_kit::component::WindowExt as _;
        let shown = window.has_active_dialog(cx);
        window.close_dialog(cx);
        let previous = app.sidebar.clone();
        app.label_repo(&excluded, None, cx);
        shown
            && app.sidebar != previous
            && super::repositories::Layout::load().is_ok_and(|layout| layout == app.sidebar)
    });
    flow.check(
        "repository label opens and can be removed",
        cleared,
        format_args!("cleared {cleared}"),
    );
    let client = repos.beside("clients.git");
    let server = repos.beside("servers.git");
    for (path, remote) in [(&included, &client), (&excluded, &server)] {
        let url = remote.to_str().unwrap();
        git(path, &["init", "--bare", "-q", url]);
        git(path, &["remote", "add", "origin", url]);
        save(path, "base.txt", "base");
        git(path, &["push", "-q", "-u", "origin", "main"]);
        save(path, "update.txt", "next");
    }
    flow.reload().await;
    flow.with(|app, _, cx| app.group_repo(&included, "Servers", cx));
    use super::notice::Batch;
    for (batch, group, expected) in [(Batch::Push, 1, 2), (Batch::Fetch, 0, 1)] {
        let dialog = flow.with(|app, window, cx| {
            let root = app.project.root().unwrap().to_owned();
            app.review_targets(&root, batch, window, cx);
            app.target_dialog
                .as_ref()
                .and_then(WeakEntity::upgrade)
                .expect("review targets")
        });
        flow.draw();
        let synced = || {
            [&client, &server]
                .into_iter()
                .zip([&included, &excluded])
                .all(|(remote, path)| git(remote, &["rev-parse", "main"]) == head(path))
        };
        let before = synced();
        dialog
            .update_in(flow.cx, |view, window, cx| {
                view.select_group(group, cx);
                view.submit(window, cx);
                view.submit(window, cx);
            })
            .unwrap();
        flow.idle().await;
        flow.draw();
        let report = dialog
            .update_in(flow.cx, |view, window, cx| {
                let result = view.report();
                view.close(window, cx);
                result
            })
            .unwrap();
        flow.check(
            if batch == Batch::Push {
                "review and push a workspace group once"
            } else {
                "fetch only workspace favorites"
            },
            before == (batch == Batch::Fetch)
                && synced()
                && report.ends_with(&vec!["Done".to_string(); expected])
                && report.iter().filter(|s| *s == "Done").count() == expected
                && report.iter().all(|s| s == "Done" || s == "Not selected"),
            format_args!("{before} {report:?}"),
        );
    }
    let dashboard = flow.with(|app, window, cx| app.dashboard(window, cx).unwrap());
    flow.draw();
    dashboard
        .update_in(flow.cx, |view, window, cx| view.open(&excluded, window, cx))
        .unwrap();
    let opened = flow.with(|app, _, _| app.navigation.repo() == Some(&excluded));
    let dashboard = flow.with(|app, window, cx| app.dashboard(window, cx).unwrap());
    dashboard
        .update_in(flow.cx, |view, _, cx| {
            view.toggle(&included, cx);
            view.toggle(&excluded, cx);
        })
        .unwrap();
    flow.draw();
    dashboard
        .update_in(flow.cx, |view, window, cx| {
            view.review(Batch::Fetch, window, cx)
        })
        .unwrap();
    let review = flow.with(|app, _, _| {
        app.target_dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .unwrap()
    });
    flow.draw();
    review
        .update_in(flow.cx, |view, window, cx| view.submit(window, cx))
        .unwrap();
    flow.idle().await;
    let report = review
        .update_in(flow.cx, |view, window, cx| {
            view.close(window, cx);
            view.report()
        })
        .unwrap();
    flow.check(
        "dashboard opens a repository and reviews only the two selected fetches",
        opened && report == ["Not selected", "Done", "Done"],
        format_args!("opened {opened}, {report:?}"),
    );
    let watched = repos.beside("workspace candidates");
    flow.with(|app, _, cx| {
        app.watch_folder(
            included.clone(),
            watched.clone(),
            Duration::from_millis(150),
            cx,
        )
    });
    flow.pause(Duration::from_millis(300)).await;
    let new = watched.join("new");
    git(&watched, &["init", "-qb", "main", "new"]);
    git(&new, &["init", "-qb", "main", "nested"]);
    flow.until("a newly discovered repository", |app| {
        app.project
            .discovery
            .as_ref()
            .is_some_and(|watch| watch.found == [new.clone()])
    })
    .await;
    let (before, editor) = flow.with(|app, window, cx| {
        app.review_discovery(window, cx);
        (
            !app.project.contains(&new),
            app.workspace_editor
                .as_ref()
                .and_then(WeakEntity::upgrade)
                .expect("review discovered repositories"),
        )
    });
    flow.draw();
    editor
        .update_in(flow.cx, |view, window, cx| {
            view.toggle(3, cx);
            view.submit(window, cx);
        })
        .unwrap();
    flow.idle().await;
    let after = flow.with(|app, _, _| {
        app.project.contains(&new) && app.sidebar.group_for(&new).as_deref() == Some("Servers")
    });
    flow.check(
        "folder watch waits for selection, skips nested repos and adds to the chosen group",
        before && after,
        format_args!("before {before}, after {after}"),
    );
    flow.open_project(&repos.root).await;
}

async fn agent_checked(flow: &mut Flow<'_>) {
    flow.until("agent check", |this| {
        this.preferences
            .as_ref()
            .is_some_and(|prefs| prefs.checking_agent.is_none())
    })
    .await;
}

/// Pasang program tiruan di satu folder PATH tanpa menutup Settings.
async fn install_agents(flow: &mut Flow<'_>, repos: &Repos) {
    let install = |agent: Agent| {
        let file = format!("{}{}", agent.id(), env::consts::EXE_SUFFIX);
        fs::rename(repos.beside(&file), repos.beside("bin").join(file)).unwrap();
    };
    let saved = || Settings::load(folders::settings()).0.agent();
    flow.with(|this, _, cx| this.open_settings(cx));
    flow.until("initial agent search", |this| {
        this.preferences.as_ref().unwrap().installed.is_some()
    })
    .await;
    let installed = flow.with(|this, _, _| this.preferences.as_ref().unwrap().installed.clone());
    assert_eq!(installed, Some(Vec::new()), "unexpected CLI on test PATH");
    for agent in Agent::ALL {
        flow.with(|this, _, cx| this.choose_agent(Some(agent), cx));
        agent_checked(flow).await;
        let problem =
            flow.with(|this, _, _| this.preferences.as_ref().unwrap().agent_problem.clone());
        let reason_matches = matches!(&problem, Some((failed, reason))
            if *failed == agent && reason.contains(agent.id()));
        flow.check(
            &format!("missing {} on PATH keeps No AI", agent.name()),
            reason_matches && saved().is_none(),
            format_args!("{problem:?}"),
        );
    }
    flow.draw();
    install(Agent::Claude);
    flow.with(|this, _, cx| this.choose_agent(Some(Agent::Claude), cx));
    agent_checked(flow).await;
    flow.with(|this, _, cx| this.choose_agent(Some(Agent::OpenCode), cx));
    agent_checked(flow).await;
    let problem = flow.with(|this, _, _| this.preferences.as_ref().unwrap().agent_problem.clone());
    flow.check(
        "only Claude is installed and selecting OpenCode keeps Claude",
        matches!(problem, Some((Agent::OpenCode, _))) && saved() == Some(Agent::Claude),
        format_args!("{problem:?}"),
    );
    install(Agent::OpenCode);
    flow.with(|this, _, cx| this.choose_agent(Some(Agent::OpenCode), cx));
    agent_checked(flow).await;
    let ready = flow.with(|this, _, _| {
        let prefs = this.preferences.as_ref().unwrap();
        prefs.agent_problem.is_none()
            && prefs.installed.as_ref().unwrap().contains(&Agent::OpenCode)
    });
    flow.check(
        "Check again detects newly installed OpenCode without reopening Settings",
        ready && saved() == Some(Agent::OpenCode) && !flow.agent_has_started(),
        format_args!("{:?}", saved()),
    );
    install(Agent::Hermes);
    flow.with(|this, _, cx| {
        this.choose_agent(None, cx);
        this.close_settings(cx);
    });
}

async fn agent_selection(flow: &mut Flow<'_>, repos: &Repos) {
    let missing = repos.beside("removed-agent");
    fs::write(&missing, "removed").unwrap();
    let original = flow.with(|this, _, cx| {
        let original = this.settings.messages().clone();
        let mut style = original.clone();
        style
            .set_program(Agent::Hermes, missing.to_str().unwrap())
            .unwrap();
        this.settings.set_messages(style).unwrap();
        fs::remove_file(&missing).unwrap();
        this.open_settings(cx);
        this.choose_agent(Some(Agent::Claude), cx);
        original
    });
    agent_checked(flow).await;
    flow.with(|this, _, cx| this.choose_agent(Some(Agent::Hermes), cx));
    agent_checked(flow).await;
    flow.draw();
    let error = flow.with(|this, _, _| this.preferences.as_ref().unwrap().agent_problem.clone());
    let saved = || Settings::load(folders::settings()).0;
    flow.check(
        "missing override blocks selection even with Hermes on PATH",
        matches!(&error, Some((Agent::Hermes, reason)) if reason.contains("removed-agent"))
            && saved().agent() == Some(Agent::Claude),
        format_args!("{error:?}"),
    );
    let invalid = repos.beside("not-an-agent.txt");
    fs::write(&invalid, "not executable").unwrap();
    flow.with(|this, _, cx| {
        this.check_agent(Agent::Hermes, AgentChoice::Repair(Some(invalid)), cx)
    });
    agent_checked(flow).await;
    let unchanged = saved();
    flow.check(
        "a non-executable repair keeps both the previous path and the active agent",
        unchanged.agent() == Some(Agent::Claude)
            && unchanged.messages().program(Agent::Hermes) == Some(missing),
        format_args!("{:?}", unchanged.messages().program(Agent::Hermes)),
    );
    let program = gitok_core::find_program("hermes").unwrap();
    flow.with(|this, _, cx| {
        this.check_agent(
            Agent::Hermes,
            AgentChoice::Repair(Some(program.clone())),
            cx,
        )
    });
    agent_checked(flow).await;
    let repaired = saved();
    flow.check(
        "repair leaves the active agent unchanged",
        repaired.agent() == Some(Agent::Claude)
            && repaired.messages().program(Agent::Hermes) == Some(program),
        format_args!("{:?}", repaired.agent()),
    );
    flow.with(|this, _, cx| this.choose_agent(Some(Agent::Hermes), cx));
    agent_checked(flow).await;
    flow.check(
        "a successful retry saves Hermes",
        saved().agent() == Some(Agent::Hermes),
        "retry",
    );
    flow.with(|this, _, cx| this.check_agent(Agent::Hermes, AgentChoice::Repair(None), cx));
    agent_checked(flow).await;
    let reset = saved();
    flow.check(
        "Use PATH clears only the verified override",
        reset.agent() == Some(Agent::Hermes) && reset.messages().program(Agent::Hermes).is_none(),
        format_args!("{:?}", reset.messages().program(Agent::Hermes)),
    );
    flow.with(|this, _, cx| {
        this.choose_agent(Some(Agent::OpenCode), cx);
        this.choose_agent(None, cx);
        this.settings.set_messages(original).unwrap();
        this.close_settings(cx);
    });
    flow.pause(PAUSE).await;
    flow.check(
        "No AI cancels a pending check",
        saved().agent().is_none(),
        "stale result",
    );
}

/// Setiap pilihan digambar, sebelum dan sesudah agent dicari, dan bila tidak
/// ada yang terpasang.
async fn settings(flow: &mut Flow<'_>) {
    let choices = || [None].into_iter().chain(Agent::ALL.map(Some));
    flow.with(|this, _, cx| this.open_settings(cx));
    for agent in choices() {
        flow.with(|this, _, cx| this.choose_agent(agent, cx));
        flow.draw();
    }
    flow.until("the installed agents", |this| {
        let preferences = this.preferences.as_ref();
        preferences.is_some_and(|preferences| preferences.installed.is_some())
    })
    .await;
    for agent in choices() {
        flow.with(|this, _, cx| {
            this.choose_agent(agent, cx);
            if let Some(preferences) = &mut this.preferences {
                preferences.installed = Some(Vec::new());
            }
        });
        flow.draw();
    }
    flow.with(|this, _, cx| this.choose_agent(None, cx));
    for minutes in AUTO_FETCH.map(Some).into_iter().chain([None]) {
        flow.choose_auto_fetch(minutes);
        flow.draw();
    }
    flow.fetched_everything().await;
    for pull in [Pull::Merge, Pull::Rebase, Pull::FastForward, Pull::Git] {
        flow.with(|this, _, cx| this.choose_pull(pull, cx));
        flow.draw();
    }
    let program = gitok_core::find_program("git").expect("git on PATH");
    let choice = program.clone();
    flow.with(|this, window, cx| {
        this.check_git_program(async move { Ok(Some(choice)) }, window, cx)
    });
    flow.until("the selected Git program", |this| {
        this.settings.git_program().is_some() || this.notice.is_some()
    })
    .await;
    flow.draw();
    let error = flow.error();
    let saved = Settings::load(folders::settings()).0.git_program();
    flow.check(
        "Settings verifies and saves the chosen Git program",
        saved == Some(program) && error.is_empty(),
        &error,
    );
    flow.idle().await;
    let selected = flow.with(|app, _, _| app.navigation.repo().cloned().unwrap());
    let missing = selected.join("missing-git-executable");
    let before = head(&selected);
    flow.write(&selected, "Draft kept across Git installation");
    flow.with(|app, window, cx| {
        app.settings.set_git_program(Some(&missing)).unwrap();
        app.probe_git(true, window, cx);
    });
    flow.idle().await;
    flow.draw();
    let gated = flow.with(|app, window, cx| {
        app.reload(window, cx);
        !app.git_ready()
            && app.git_check.problem.is_some()
            && app.refusal(&selected, super::queue::Kind::Commit).is_some()
            && !app.project.is_reading()
            && app.project.contains(&selected)
    });
    flow.check(
        "a missing Git program pauses repository reads and actions",
        gated,
        format_args!("paused {gated}"),
    );
    flow.with(|this, window, cx| this.reset_git_program(window, cx));
    flow.idle().await;
    let saved = Settings::load(folders::settings()).0.git_program();
    flow.check(
        "Use PATH clears the saved Git program",
        saved.is_none(),
        format_args!("{saved:?}"),
    );
    let ready = flow.with(|app, _, _| app.git_ready() && app.navigation.repo() == Some(&selected));
    let draft = flow.message(&selected);
    flow.check(
        "Git recovery keeps the draft and selection and does not replay writes",
        ready && draft == "Draft kept across Git installation" && head(&selected) == before,
        format_args!("ready {ready}"),
    );
    flow.draw();
    let error = flow.error();
    let was_open = flow.with(|this, _, cx| this.close_settings(cx));
    flow.check(
        "every choice in Settings can be shown",
        was_open && error.is_empty(),
        &error,
    );
}

/// Gerak hanya meminta gambar baru selama ada yang bergerak.
async fn motion(flow: &mut Flow<'_>, repos: &Repos) {
    const WHILE: Duration = Duration::from_secs(1);
    /// Yang wajar untuk keterangan yang berganti, tetapi tidak untuk gerak.
    const FEW: usize = 5;
    // Apa pun preferensi komputer ini.
    flow.with(|_, _, cx| set_reduce_motion_preference(ReduceMotionPreference::Allow, cx));
    let (_, moving) = flow.drawn_while_fetching(repos, WHILE).await;
    let resting = flow.drawn(WHILE).await;
    flow.with(|this, _, cx| this.reduce_motion(true, cx));
    let (progress, reduced) = flow.drawn_while_fetching(repos, WHILE).await;
    let saved = Settings::load(folders::settings()).0.reduces_motion();
    flow.with(|this, _, cx| this.reduce_motion(false, cx));
    let error = flow.error();
    let counts = format!("drawn {moving} times while moving, {resting} at rest, {reduced} reduced");
    if moving <= FEW {
        // Jendela yang tertutup jendela lain tidak digambar sama sekali.
        println!("skipped  motion stops when nothing changes ({counts})");
    } else {
        flow.check("motion stops when nothing changes", resting <= FEW, &counts);
    }
    flow.check(
        "with less motion, the text still says what is running",
        saved && reduced <= FEW && progress == "Fetching..." && error.is_empty(),
        format_args!("saved {saved}, {progress:?}, {counts}, error {error:?}"),
    );
}

struct Flow<'a> {
    gitok: WeakEntity<Gitok>,
    cx: &'a mut AsyncWindowContext,
    slow: PathBuf,
    agent: PathBuf,
    failures: usize,
}

impl Flow<'_> {
    fn with<T>(&mut self, f: impl FnOnce(&mut Gitok, &mut Window, &mut Context<Gitok>) -> T) -> T {
        match self.gitok.update_in(self.cx, f) {
            Ok(value) => value,
            Err(error) => check::fail(error),
        }
    }

    /// Untuk entitas lain di jendela ini, di luar pembaruan Gitok. Dialog
    /// yang memperbarui Gitok lagi tidak boleh berjalan di dalam `with`.
    fn with_window<T>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> T) -> T {
        match self.cx.update(f) {
            Ok(value) => value,
            Err(error) => check::fail(error),
        }
    }

    /// Gambar keadaan sekarang. Tanpa ini, keadaan yang hanya sebentar bisa
    /// luput digambar, dan galatnya baru terlihat oleh pengguna.
    fn draw(&mut self) {
        let drawn = self.cx.update(|window, cx| window.draw(cx).clear(cx));
        if let Err(error) = drawn {
            check::fail(error);
        }
    }

    /// Berapa kali jendela digambar selama `time`, tanpa disentuh.
    async fn drawn(&mut self, time: Duration) -> usize {
        let before = DRAWN.load(Ordering::Relaxed);
        self.pause(time).await;
        DRAWN.load(Ordering::Relaxed) - before
    }

    /// Sama, selagi fetch yang lambat berjalan; beserta keterangannya.
    async fn drawn_while_fetching(&mut self, repos: &Repos, time: Duration) -> (String, usize) {
        self.slow_down(&["project ", " fetch "]);
        self.select(&repos.root);
        self.with(|this, window, cx| this.act_here(Some(Action::Fetch), window, cx));
        let progress = self.progress(&repos.root).await;
        self.draw();
        let count = self.drawn(time).await;
        self.idle().await;
        self.slow_finished().await;
        (progress, count)
    }

    /// Seret `path` dari program lain, lalu jatuhkan di tengah jendela.
    fn drop_on_window(&mut self, path: &Path) {
        let position = point(px(400.), px(200.));
        let paths = ExternalPaths([path.to_owned()].into_iter().collect());
        let entered = FileDropEvent::Entered { position, paths };
        // Seperti `Submit`, tetapi tanpa mengambil alih layar yang sedang dipakai.
        let released = MouseUpEvent {
            button: MouseButton::Left,
            position,
            click_count: 1,
            ..MouseUpEvent::default()
        };
        for event in [
            PlatformInput::FileDrop(entered),
            PlatformInput::MouseUp(released),
        ] {
            self.draw();
            self.send(event);
        }
    }

    /// Pilih program ber-`id`, lalu buka `repo` dengannya.
    async fn open_outside(&mut self, kind: Kind, id: &str, repo: &Path) {
        let mut found = None;
        self.until("the installed program", |this| {
            let mut installed = this.outside.installed(kind).iter();
            found = installed.find(|program| program.id == id).copied();
            found.is_some()
        })
        .await;
        self.with(|this, _, cx| {
            if let Some(program) = found {
                this.choose_program(kind, program, cx);
            }
            if let Some(program) = this.chosen_program(kind) {
                this.open_outside(program, repo.to_owned(), cx);
            }
        });
    }

    fn send(&mut self, event: PlatformInput) {
        let sent = self
            .cx
            .update(|window, cx| window.dispatch_event(event, cx));
        if let Err(error) = sent {
            check::fail(error);
        }
    }

    fn query(&mut self, query: &'static str) {
        self.draw();
        self.with(|this, window, cx| {
            let palette = this
                .palette
                .as_ref()
                .and_then(WeakEntity::upgrade)
                .expect("open palette");
            let state = palette.read(cx).state.clone();
            state.update(cx, |state, cx| state.set_query(query, window, cx));
        });
        self.draw();
    }

    fn palette_state(&mut self) -> (bool, usize, bool) {
        self.draw();
        self.with(|this, window, cx| {
            let Some(palette) = this.palette.as_ref().and_then(WeakEntity::upgrade) else {
                return (false, 0, false);
            };
            let state = &palette.read(cx).state;
            (
                state.focus_handle(cx).is_focused(window),
                state.read(cx).matched_count(),
                state.read(cx).selected_index().is_some(),
            )
        })
    }

    /// Pilih baris tambahan pertama dan ketiga, lalu aktifkan Apply.
    fn stage_first_and_third(&mut self) {
        for key in ["enter", "down", "down", "space", "tab", "tab", "enter"] {
            self.press(key);
        }
    }

    fn control_center(&mut self, index: usize) -> Option<(f32, f32)> {
        CENTERS.with(|c| *c.borrow_mut() = Some([None; CONTROL_COUNT]));
        self.draw();
        CENTERS.with(|c| c.borrow_mut().take().unwrap()[index])
    }

    // Prepaint dapat mengukur tombol di luar area diff yang terlihat.
    // Tampilkan akhir hunk dan tunggu dialog siap sebelum mengirim input.
    async fn click_lines(&mut self) {
        self.with(|app, _, cx| {
            app.navigation
                .tab()
                .file
                .as_ref()
                .unwrap()
                .reveal_first_part(cx);
        });
        let started = Instant::now();
        let mut previous = None;
        loop {
            let open = self.with_window(|window, cx| window.has_active_dialog(cx));
            let center = self.control_center(if open { FIRST_LINE } else { OPEN_LINES });
            if let Some((x, y)) = center
                && previous == Some((open, x, y))
            {
                if open {
                    return;
                }
                self.left_click(x, y);
                self.draw();
                previous = None;
            } else {
                previous = center.map(|(x, y)| (open, x, y));
            }
            if started.elapsed() > PATIENCE {
                check::fail(format_args!(
                    "Lines dialog not ready: open={open}, center={center:?}"
                ));
            }
            self.pause(PAUSE).await;
        }
    }

    // Dialog yang sedang menutup masih bisa menutupi sasaran klik atau drop
    // meskipun pekerjaan Git selesai dan has_active_dialog sudah false.
    async fn wait_for_lines_to_close(&mut self) {
        let started = Instant::now();
        while self.control_center(APPLY_LINES).is_some() {
            if started.elapsed() > PATIENCE {
                check::fail("line selection dialog did not close");
            }
            self.pause(PAUSE).await;
        }
    }

    async fn click_overview(&mut self, repo: &Path, index: usize) {
        let started = Instant::now();
        let mut previous = None;
        let mut debug = 0;
        loop {
            OVERVIEW_REPO.with(|target| target.replace(Some(repo.to_owned())));
            let center = self.control_center(index);
            let file = self.control_center(OVERVIEW_FILE);
            OVERVIEW_REPO.with(|target| target.take());
            if debug < 5 || debug % 100 == 0 {
                let size = self.with_window(|window, _| window.viewport_size());
                eprintln!(
                    "[debug #{debug}] toggle={center:?} file={file:?} viewport={:?} for {}",
                    (f32::from(size.width), f32::from(size.height)),
                    repo.display()
                );
            }
            debug += 1;
            if let Some((x, y)) = center
                && center == previous
            {
                self.left_click(x, y);
                self.draw();
                return;
            }
            if started.elapsed() > PATIENCE {
                check::fail(format_args!(
                    "control {index} did not settle for {}",
                    repo.display()
                ));
            }
            previous = center;
            self.pause(PAUSE).await;
        }
    }

    fn click_control(&mut self, index: usize) {
        let (x, y) = self
            .control_center(index)
            .unwrap_or_else(|| check::fail(format_args!("control {index} is not visible")));
        self.left_click(x, y);
        self.draw();
    }

    fn left_click(&mut self, x: f32, y: f32) {
        self.mouse_click(x, y, MouseButton::Left);
    }

    fn right_click(&mut self, x: f32, y: f32) {
        self.mouse_click(x, y, MouseButton::Right);
    }

    fn mouse_click(&mut self, x: f32, y: f32, button: MouseButton) {
        let position = point(px(x), px(y));
        self.send(PlatformInput::MouseMove(gpui_kit::MouseMoveEvent {
            position,
            ..Default::default()
        }));
        self.draw();
        self.send(PlatformInput::MouseDown(gpui_kit::MouseDownEvent {
            position,
            button,
            click_count: 1,
            ..Default::default()
        }));
        self.send(PlatformInput::MouseUp(MouseUpEvent {
            position,
            button,
            click_count: 1,
            ..Default::default()
        }));
    }

    /// Tekan dan lepas sebuah tombol, seperti dari keyboard.
    fn press(&mut self, key: &'static str) {
        self.draw();
        self.dispatch_key(key);
    }

    fn dispatch_key(&mut self, key: &'static str) {
        let keystroke = Keystroke::parse(key).expect("test button");
        let down = KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        };
        let up = KeyUpEvent { keystroke };
        for event in [PlatformInput::KeyDown(down), PlatformInput::KeyUp(up)] {
            self.send(event);
        }
    }

    fn check(&mut self, name: &str, holds: bool, detail: impl std::fmt::Display) {
        self.draw();
        if holds {
            println!("ok       {name}");
        } else {
            self.failures += 1;
            println!("FAILED   {name}: {detail}");
        }
    }

    async fn pause(&mut self, time: Duration) {
        self.cx.background_executor().timer(time).await;
    }

    async fn until(&mut self, what: &str, mut ready: impl FnMut(&mut Gitok) -> bool) {
        let started = Instant::now();
        while !self.with(|this, _, _| ready(this)) {
            if started.elapsed() > PATIENCE {
                check::fail(format_args!("{what} did not appear in {PATIENCE:?}"));
            }
            self.pause(PAUSE).await;
        }
    }

    /// Sampai semua tindakan dan pembacaan sesudahnya selesai.
    async fn idle(&mut self) {
        self.until("the end of the work", |this| {
            this.git_check.pending.is_none()
                && this.operations.is_idle()
                && !this.project.is_reading()
        })
        .await;
    }

    async fn reload(&mut self) {
        self.with(|this, window, cx| this.reload(window, cx));
        self.idle().await;
    }

    fn select(&mut self, repo: &Path) {
        let repo = repo.to_owned();
        self.with(|this, window, cx| this.select(repo, window, cx));
    }

    fn status(&mut self, repo: &Path) -> RepoStatus {
        let status = self.with(|this, _, _| {
            let repo = this.project.workspace()?.find(repo)?;
            repo.status().cloned()
        });
        status.unwrap_or_else(|| check::fail(format_args!("{} is unreadable", repo.display())))
    }

    fn open_file(&mut self, path: &Path) {
        self.with(|this, _, cx| {
            let status = this.selected_repo().and_then(|repo| repo.status());
            let change = status
                .and_then(|status| status.unstaged.iter().find(|one| one.path == path))
                .cloned();
            if let Some(change) = change {
                this.open_file(Source::Area(Area::Unstaged), change, cx);
            }
        });
    }

    async fn stage(&mut self, repo: &Path) {
        let changes = self.status(repo).unstaged;
        self.with(|this, window, cx| this.act_here(Some(Action::Stage(changes)), window, cx));
        self.idle().await;
    }

    /// Ubah `name` di `repo` yang sedang tampil, lalu buang perubahannya.
    /// Mengembalikan jumlah perubahan yang ditemukan, dan masalahnya.
    async fn discard(&mut self, repo: &Path, name: &str) -> (usize, String) {
        fs::write(repo.join(name), "discarded\n").expect("test file");
        self.reload().await;
        let mut found = self.status(repo).unstaged;
        found.retain(|change| change.path == Path::new(name));
        let count = found.len();
        self.with(|this, window, cx| this.act_here(Some(Action::Discard(found)), window, cx));
        self.idle().await;
        (count, self.error())
    }

    async fn commit(&mut self) {
        self.with(|this, window, cx| this.commit(window, cx));
        self.idle().await;
    }

    fn start_sync(&mut self) {
        let strategy = self.with(|this, _, _| this.settings.pull().strategy());
        let action = Action::Pull {
            branch: "main".into(),
            then_push: self
                .with(|app, _, _| Some(app.selected_repo()?.status()?.branch.push_config.clone())),
            strategy,
        };
        self.with(|this, window, cx| this.act_here(Some(action), window, cx));
    }

    async fn sync(&mut self) {
        self.start_sync();
        self.idle().await;
    }

    fn write(&mut self, repo: &Path, message: &'static str) {
        self.with(|this, window, cx| {
            this.draft(repo, window, cx)
                .update(cx, |input, cx| input.set_value(message, window, cx));
        });
    }

    fn message(&mut self, repo: &Path) -> String {
        self.with(|this, _, cx| this.drafts.message(repo, cx).to_string())
    }

    fn error(&mut self) -> String {
        self.with(|this, _, _| {
            let failure = this.batch_failure.as_ref().map(|failure| &failure.text);
            let notice = this.notice.as_ref().map(|notice| &notice.text);
            let all = failure.into_iter().chain(notice);
            all.map(ToString::to_string).collect::<Vec<_>>().join("\n")
        })
    }

    /// Hasil yang menggantikan keterangan prosesnya, dan tempatnya.
    fn done(&mut self) -> Option<(Place, String)> {
        self.with(|this, _, _| {
            let done = this.done.as_ref()?;
            Some((done.place, done.text.to_string()))
        })
    }

    /// Keterangan proses di `repo`, setelah cukup lama untuk muncul.
    async fn progress(&mut self, repo: &Path) -> String {
        self.until("the progress to appear", |this| {
            this.operations.shown(repo).is_some()
        })
        .await;
        self.with(|this, _, _| {
            let shown = this.operations.shown(repo);
            shown.map(|(job, _)| job.progress()).unwrap_or_default()
        })
    }

    /// Sampai isi tab ini terbaca.
    async fn listed(&mut self) {
        self.until("the content of the tab", |this| {
            this.navigation.tab().listing.is_some()
        })
        .await;
    }

    /// Isi tab yang tampil, dalam satu baris.
    /// Commit teratas yang terlihat di History yang sudah digulir.
    fn top_commit(&mut self) -> Option<String> {
        self.with(|this, _, _| {
            let tab = this.navigation.tab();
            let Some(Ok(Listing::History { rows, .. })) = &tab.listing else {
                return None;
            };
            let mut seen = rows.iter().skip(tab.listing_place.top_row()?);
            seen.find_map(|row| match row {
                HistoryRow::Commit(commit) => Some(commit.subject.clone()),
                _ => None,
            })
        })
    }

    fn listing(&mut self) -> String {
        self.with(|this, _, _| match &this.navigation.tab().listing {
            None => "unread".into(),
            Some(Err(error)) => format!("error: {error}"),
            Some(Ok(Listing::History { rows, .. })) => {
                let subjects = rows.iter().filter_map(|row| match row {
                    HistoryRow::Commit(commit) => Some(commit.subject.as_str()),
                    _ => None,
                });
                format!("history: {}", subjects.collect::<Vec<_>>().join(", "))
            }
            Some(Ok(Listing::Branches(all))) => {
                let names = all.iter().map(|branch| branch.name.as_str());
                format!("branches: {}", names.collect::<Vec<_>>().join(", "))
            }
            Some(Ok(Listing::Stashes(all))) => format!("{} stashes", all.len()),
            Some(Ok(Listing::Worktrees(all))) => format!("{} worktrees", all.entries.len()),
            Some(Ok(Listing::Remotes(all))) => {
                let names = all.iter().map(|remote| remote.name.as_str());
                format!("remotes: {}", names.collect::<Vec<_>>().join(", "))
            }
        })
    }

    /// Perlambat perintah git yang memuat semua `parts`.
    fn slow_down(&mut self, parts: &[&str]) {
        self.slow_down_by(SLOW, parts);
    }

    fn slow_down_by(&mut self, time: Duration, parts: &[&str]) {
        let _ = fs::remove_file(self.slow_log());
        let rule = format!("{}\t{}", time.as_millis(), parts.join("\t"));
        fs::write(&self.slow, rule).expect("slow Git rule");
    }

    /// Hitung perintah git yang memuat semua `parts`, tanpa memperlambatnya.
    fn count_git(&mut self, parts: &[&str]) {
        self.slow_down_by(Duration::ZERO, parts);
    }

    fn stop_counting(&mut self) {
        let _ = fs::remove_file(&self.slow);
        let _ = fs::remove_file(self.slow_log());
    }

    /// Sampai semua yang berubah sebelum `moment` sudah terbaca dengan
    /// sendirinya.
    async fn read_since(&mut self, moment: Instant) {
        self.until("the project to be read by itself", |this| {
            this.project.has_read_since(moment) && !this.project.is_reading()
        })
        .await;
    }

    fn choose_auto_fetch(&mut self, minutes: Option<u64>) {
        self.with(|this, window, cx| this.choose_auto_fetch(minutes, window, cx));
    }

    /// Seolah-olah jedanya sudah lewat.
    fn fetch_again(&mut self) {
        self.with(|this, _, _| this.project.fetching.forget_last());
        self.choose_auto_fetch(Some(5));
    }

    async fn fetched_everything(&mut self) {
        self.until("Auto Fetch to finish", |this| {
            this.project.fetching.is_resting()
        })
        .await;
    }

    fn auto_fetch_problem(&mut self, repo: &Path) -> Option<String> {
        self.with(|this, _, _| {
            let problem = this.project.fetching.problem(repo);
            problem.map(ToString::to_string)
        })
    }

    async fn open_project(&mut self, folder: &Path) {
        let folder = folder.to_owned();
        self.with(|this, window, cx| this.open(folder, None, window, cx));
        self.idle().await;
        self.draw();
    }

    /// Nama proyek yang tersimpan, yang terakhir dibuka lebih dulu. Favorit
    /// diakhiri bintang.
    fn projects(&self) -> Vec<String> {
        let (projects, problem) = Projects::load(folders::settings());
        if let Some(problem) = problem {
            check::fail(problem);
        }
        let all = projects.all().iter().map(|entry| {
            let star = if entry.is_favorite { "*" } else { "" };
            format!("{}{star}", project_name(&entry.path))
        });
        all.collect()
    }

    fn agent_answers(&self, after: Duration, code: u8, answer: &str) {
        let _ = fs::remove_file(self.agent.with_extension("input"));
        let rule = format!("{}\t{code}\t{answer}", after.as_millis());
        fs::write(&self.agent, rule).expect("agent response");
    }

    /// Berapa kali agent dijalankan sejak Auto Commit terakhir dimulai.
    fn agent_runs(&self) -> usize {
        let log = fs::read_to_string(self.agent.with_extension("log"));
        log.unwrap_or_default().lines().count()
    }

    fn agent_has_started(&self) -> bool {
        self.agent.with_extension("input").exists()
    }

    /// Mulai Auto Commit, dan tunggu sampai agent menerima perubahannya.
    async fn start_auto_commit(&mut self, repo: &Path) {
        for extension in ["input", "log"] {
            let _ = fs::remove_file(self.agent.with_extension(extension));
        }
        self.with(|this, window, cx| {
            this.auto_commit(repo.to_owned(), this.settings.agent(), window, cx);
        });
        let started = Instant::now();
        while !self.agent_has_started() {
            if started.elapsed() > PATIENCE {
                let error = self.error();
                check::fail(format_args!("the agent never started: {error}"));
            }
            self.pause(PAUSE).await;
        }
    }

    fn slow_log(&self) -> PathBuf {
        self.slow.with_extension("log")
    }

    /// Jumlah perintah lambat yang sudah mulai dan yang sudah selesai.
    fn slow_counts(&self) -> (usize, usize) {
        let log = fs::read_to_string(self.slow_log()).unwrap_or_default();
        let count = |word| log.lines().filter(|line| *line == word).count();
        (count("started"), count("finished"))
    }

    async fn slow_started(&mut self) {
        let started = Instant::now();
        while self.slow_counts().0 == 0 {
            if started.elapsed() > PATIENCE {
                check::fail("the slow git command never started");
            }
            self.pause(PAUSE).await;
        }
    }

    /// Sampai semua perintah lambat selesai dan hasilnya sempat diterima, lalu
    /// kembalikan git ke kecepatan biasa.
    async fn slow_finished(&mut self) {
        const SETTLED: Duration = Duration::from_millis(700);
        let started = Instant::now();
        let mut quiet = Instant::now();
        while quiet.elapsed() < SETTLED {
            let (begun, ended) = self.slow_counts();
            if begun > ended {
                quiet = Instant::now();
            }
            if started.elapsed() > PATIENCE {
                check::fail("the slow git command never finished");
            }
            self.pause(PAUSE).await;
        }
        let _ = fs::remove_file(&self.slow);
        self.idle().await;
    }
}

fn git(dir: &Path, arguments: &[&str]) -> String {
    let mut command = Command::new("git");
    let output = command.arg("-C").arg(dir).args(arguments).output();
    let output = output.unwrap_or_else(|error| check::fail(error));
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        check::fail(format_args!("git {arguments:?}: {reason}"));
    }
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn head(repo: &Path) -> String {
    git(repo, &["rev-parse", "HEAD"])
}

fn subject(repo: &Path) -> String {
    git(repo, &["log", "-1", "--format=%s"])
}

fn git_dir(repo: &Path) -> PathBuf {
    git(repo, &["rev-parse", "--absolute-git-dir"]).into()
}

/// Tulis satu file lalu commit, seperti dari terminal.
fn save(repo: &Path, name: &str, content: &str) {
    fs::write(repo.join(name), content).expect("test file");
    git(repo, &["add", "--", name]);
    git(repo, &["commit", "--quiet", "-m", &format!("Edit {name}")]);
}

fn hook(repo: &Path, name: &str, script: &str) {
    write_hook(&git_dir(repo).join("hooks").join(name), script);
}

/// Git for Windows menjalankannya tanpa izin eksekusi.
fn write_hook(path: &Path, script: &str) {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).expect("folder hook");
    }
    fs::write(path, format!("#!/bin/sh\n{script}\n")).expect("test hook");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("hook permissions");
    }
}

async fn prerequisites(flow: &mut Flow<'_>) {
    if env::var("GITOK_CHECK_PREREQUISITES").as_deref() == Ok("desktop") {
        assert!(env::var_os("TERM").is_none());
    }
    let expected_git = env::var("GITOK_EXPECT_GIT")
        .unwrap()
        .parse::<bool>()
        .unwrap();
    let expected_gh = env::var("GITOK_EXPECT_GH")
        .unwrap()
        .parse::<bool>()
        .unwrap();
    let marker = PathBuf::from(env::var_os("GITOK_GH_MARKER").unwrap());
    let case = marker.parent().unwrap();
    let git = case
        .join("bin")
        .join(format!("git{}", env::consts::EXE_SUFFIX));
    flow.draw();
    assert_eq!(gitok_core::find_program("gh").is_some(), expected_gh);
    assert_eq!(flow.with(|app, _, _| app.git_ready()), expected_git);
    if !expected_git {
        flow.with(|app, window, cx| {
            assert_eq!(
                app.git_check.problem.as_deref(),
                Some(super::git_check::NOT_INSTALLED)
            );
            app.reload(window, cx);
            assert!(!app.project.is_reading());
            assert!(app.project.workspace().is_none());
        });
        std::fs::hard_link(case.join("installer"), &git).unwrap();
        flow.with(|app, window, cx| app.probe_git(true, window, cx));
        flow.idle().await;
        flow.draw();
    }
    flow.with(|app, _, _| {
        assert_eq!(app.git_check.verified.as_ref().unwrap().path, git);
        assert!(app.git_check.problem.is_none());
        assert_eq!(app.project.workspace().unwrap().repos.len(), 3);
        assert!(app.selected_repo().unwrap().status().is_some());
    });
    assert!(!marker.exists());
    if env::var("GITOK_CHECK_PREREQUISITES").as_deref() == Ok("desktop") {
        fs::File::create_new(case.join("verified")).unwrap();
    }
}

async fn workspace_branches(flow: &mut Flow<'_>, repos: &Repos) {
    let paths = ["branch-one", "branch-two"].map(|name| repos.beside(name));
    let [a, b] = &paths;
    for path in &paths {
        fs::create_dir(path).unwrap();
        git(path, &["init", "-qb", "main"]);
        save(path, "a.txt", "base\n");
    }
    flow.with(|app, w, cx| {
        let saved = app
            .chooser
            .projects
            .save_workspace(None, "Workspace branches", &paths)
            .unwrap();
        app.open_workspace(saved, w, cx);
    });
    flow.idle().await;
    flow.select(a);
    let view = flow.with(|app, w, cx| app.workspace_branch(w, cx).unwrap());
    flow.with_window(|w, cx| view.update(cx, |v, cx| v.select_all(w, cx)));
    for n in [2, 1] {
        flow.with_window(|_, cx| view.update(cx, |v, cx| v.review(cx)));
        let start = Instant::now();
        while flow.with_window(|_, cx| view.read(cx).ready_count()) != n
            && start.elapsed() < Duration::from_secs(8)
        {
            flow.pause(PAUSE).await;
        }
        let ready = flow.with_window(|_, cx| view.read(cx).ready_count());
        flow.check("review only unfinished destinations", ready == n, ready);
        flow.draw();
        if n == 2 {
            fs::write(b.join("a.txt"), "local").unwrap();
        }
        flow.with_window(|w, cx| view.update(cx, |v, cx| v.submit(w, cx)));
        flow.idle().await;
        flow.draw();
        flow.check(
            "only approved branches change and local edits survive",
            git(a, &["branch", "--show-current"]) == "topic"
                && git(b, &["branch", "--show-current"]) == if n == 2 { "main" } else { "topic" }
                && fs::read(b.join("a.txt")).unwrap() == b"local",
            n,
        );
    }
    flow.with_window(|w, cx| w.close_dialog(cx));
    branch_sets::activate(flow, repos, a, b).await;
    flow.open_project(&repos.root).await;
}

async fn pull_worktree(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("pr-review");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "file", "base");
    git(
        &repo,
        &[
            "remote",
            "add",
            "upstream",
            "https://github.com/org/project.git",
        ],
    );
    let remote = gitok_core::remotes(&repo).unwrap().remove(0);
    flow.open_project(&repo).await;
    let panel = flow.with(|app, w, cx| {
        app.settings.set_hosting_source(&repo, &remote).unwrap();
        app.hosting_panel(
            &remote,
            std::sync::Arc::new(super::hosting::fixture::Fixture),
            gitok_core::Cancel::default(),
            true,
            w,
            cx,
        )
        .unwrap()
    });
    for step in 0..=2 {
        let start = Instant::now();
        while !flow.with_window(|_, cx| panel.read(cx).loaded()) && start.elapsed() < PATIENCE {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        flow.with_window(|_, cx| {
            panel.update(cx, |p, cx| match step {
                0 => assert!(p.check_step(2, cx)),
                1 => p.review_pull(cx),
                _ => {}
            })
        });
    }
    let ready = flow.with_window(|_, cx| panel.read(cx).pull_reviewed());
    flow.check(
        "fork PR preview leaves the active branch and folder untouched",
        ready && git(&repo, &["branch", "--show-current"]) == "main",
        ready,
    );
    flow.with_window(|w, cx| w.close_dialog(cx));
    flow.open_project(&repos.root).await;
}

async fn pull_composer(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("compose-pr");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "file", "base");
    git(
        &repo,
        &["remote", "add", "origin", "https://github.com/team/app.git"],
    );
    git(
        &repo,
        &[
            "config",
            "remote.origin.pushurl",
            "https://github.com/author/app.git",
        ],
    );
    git(&repo, &["config", "branch.main.remote", "origin"]);
    git(&repo, &["config", "branch.main.merge", "refs/heads/main"]);
    git(
        &repo,
        &["config", "remote.origin.push", "main:refs/heads/topic"],
    );
    flow.open_project(&repo).await;
    let fake = PathBuf::from(env::var_os(FAKE_PROGRAMS).unwrap())
        .with_file_name(format!("guide-gh{}", env::consts::EXE_SUFFIX));
    let marker = fake.with_file_name("pr-attempt");
    fs::write(fake.with_file_name("pr-head"), head(&repo)).unwrap();
    let (view, url, old) = flow.with(|app, w, cx| {
        let previous = app.settings.github_cli().map(Path::to_owned);
        app.settings.set_github_cli(Some(fake)).unwrap();
        let target = app
            .project
            .workspace()
            .unwrap()
            .find(&repo)
            .unwrap()
            .status()
            .unwrap()
            .branch
            .push_target()
            .unwrap();
        let link = target.push_config.pull_request().unwrap().clone();
        app.confirmed_pushes.insert(repo.clone(), target.clone());
        let url = link.url.clone();
        (
            app.compose_pull(repo.clone(), target, link, w, cx).unwrap(),
            url,
            previous,
        )
    });
    flow.with_window(|w, cx| view.update(cx, |v, cx| v.test_review(w, cx)));
    for step in 0..2 {
        let start = Instant::now();
        while flow.with_window(|_, cx| view.read(cx).test_busy()) && start.elapsed() < PATIENCE {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        if step == 0 {
            let clean = !marker.exists();
            let reviewed = flow.with_window(|_, cx| view.update(cx, |v, cx| v.test_send(cx)));
            flow.check(
                "preview reads the comparison before submission",
                clean && reviewed,
                reviewed,
            );
        }
    }
    let draft = Settings::load(folders::settings()).0.pull_draft(&url);
    flow.check(
        "failed PR creation retains the reviewed draft",
        marker.exists()
            && draft.title == "Unsent title"
            && draft.draft
            && draft.body == "Fixes #42",
        marker.exists(),
    );
    flow.with(|app, w, cx| {
        w.close_dialog(cx);
        app.settings.set_github_cli(old).unwrap();
    });
    flow.open_project(&repos.root).await;
}

async fn action_history(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("ci-history");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "file", "base");
    git(
        &repo,
        &["remote", "add", "origin", "https://github.com/team/app.git"],
    );
    let remote = gitok_core::remotes(&repo).unwrap().remove(0);
    flow.open_project(&repo).await;
    let fake = PathBuf::from(env::var_os(FAKE_PROGRAMS).unwrap())
        .with_file_name(format!("guide-gh{}", env::consts::EXE_SUFFIX));
    let (view, old) = flow.with(|app, w, cx| {
        let old = app.settings.github_cli().map(Path::to_owned);
        app.settings.set_github_cli(Some(fake)).unwrap();
        app.settings.set_hosting_source(&repo, &remote).unwrap();
        (app.actions_dashboard(w, cx).unwrap(), old)
    });
    for step in 0..2 {
        let start = Instant::now();
        while !flow.with_window(|_, cx| view.read(cx).loaded()) && start.elapsed() < PATIENCE {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        let ok = flow.with_window(|_, cx| view.update(cx, |v, cx| v.check_step(step, cx)));
        flow.check(
            "Actions selects the specified attempt and failed step",
            ok,
            step,
        );
    }
    flow.with(|app, w, cx| {
        w.close_dialog(cx);
        app.settings.set_github_cli(old).unwrap();
    });
    flow.open_project(&repos.root).await;
}

async fn signature(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("signature");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "file", "base");
    flow.open_project(&repo).await;
    let commit = gitok_core::log(&repo, 1).unwrap().commits.remove(0);
    let oid = commit.oid.clone();
    flow.with(|app, _, cx| {
        app.show_page(Page::History, cx);
        app.verify_signature(&oid, cx);
    });
    flow.until("signature check", |app| {
        app.signature_label(&oid, false) == Some("Unsigned")
    })
    .await;
    flow.draw();
    flow.with(|app, _, cx| app.open_details(commit, None, cx));
    flow.idle().await;
    flow.draw();
    let status = flow.with(|app, _, _| app.signature_label(&oid, true));
    flow.check(
        "history and details share the same signature result",
        status == Some("Unsigned") && head(&repo) == oid,
        format_args!("{status:?}"),
    );
    flow.open_project(&repos.root).await;
}

async fn rerere(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("recorded-resolution");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    git(&repo, &["config", "rerere.enabled", "true"]);
    git(&repo, &["config", "rerere.autoupdate", "false"]);
    save(&repo, "file", "base\n");
    git(&repo, &["switch", "-qc", "topic"]);
    save(&repo, "file", "theirs\n");
    git(&repo, &["switch", "main"]);
    save(&repo, "file", "ours\n");
    let merge = || {
        assert!(
            !Command::new("git")
                .current_dir(&repo)
                .args(["merge", "topic"])
                .output()
                .unwrap()
                .status
                .success()
        )
    };
    merge();
    // Mark as resolved dari tombol baris maupun menu memakai toggle_staging_for_file.
    flow.open_project(&repo).await;
    let before = head(&repo);
    let stages = git(&repo, &["ls-files", "-u"]);
    for width in [7, 5] {
        fs::write(
            repo.join(".gitattributes"),
            format!("* conflict-marker-size={width}\n"),
        )
        .unwrap();
        git(&repo, &["checkout", "--conflict=merge", "--", "file"]);
        let full = fs::read_to_string(repo.join("file")).unwrap();
        for text in [full.as_str(), full.split_once('\n').unwrap().1] {
            fs::write(repo.join("file"), text).unwrap();
            flow.reload().await;
            let file = flow.status(&repo).conflicts.remove(0);
            flow.with(|app, w, cx| app.toggle_staging_for_file(Area::Conflicts, &file, w, cx));
            flow.idle().await;
            let error = flow.error();
            let count = flow.status(&repo).conflicts.len();
            flow.check(
                "Mark as resolved leaves unresolved markers and the index intact",
                error.contains("conflict markers")
                    && count == 1
                    && head(&repo) == before
                    && git(&repo, &["ls-files", "-u"]) == stages
                    && fs::read_to_string(repo.join("file")).unwrap() == text,
                format_args!("{width} {error}"),
            );
        }
    }
    fs::remove_file(repo.join(".gitattributes")).unwrap();
    git(&repo, &["checkout", "--conflict=merge", "--", "file"]);
    fs::write(repo.join("file"), "remembered\n").unwrap();
    git(&repo, &["rerere"]);
    git(&repo, &["merge", "--abort"]);
    merge();
    flow.reload().await;
    let change = flow.status(&repo).conflicts.remove(0);
    let view = flow.with(|app, w, cx| {
        app.open_file(super::diff::Source::Area(Area::Conflicts), change, cx);
        app.resolve_file(w, cx);
        app.resolver.as_ref().and_then(WeakEntity::upgrade).unwrap()
    });
    let start = Instant::now();
    while flow.with_window(|_, cx| view.read(cx).conflict.is_none()) && start.elapsed() < PATIENCE {
        flow.pause(PAUSE).await;
    }
    if let Some(path) = gitok_core::find_program("mergiraf") {
        flow.with(|app, _, _| {
            app.settings
                .set_tool(&repo, "mergiraf", Some(&path))
                .unwrap()
        });
        let original = git(&repo, &["ls-files", "-u"]);
        for accept in [false, true] {
            flow.with_window(|w, cx| {
                view.update(cx, |v, cx| {
                    v.editor
                        .update(cx, |input, cx| input.set_value("draft\n", w, cx));
                    v.suggest(cx);
                });
            });
            let start = Instant::now();
            while flow.with_window(|_, cx| view.read(cx).suggestion.is_none())
                && start.elapsed() < PATIENCE
            {
                flow.pause(PAUSE).await;
            }
            flow.draw();
            let reviewed = flow.with_window(|w, cx| {
                view.update(cx, |v, cx| {
                    let shown = v.suggestion.as_ref().is_some_and(|s| {
                        s.remaining == 1
                            && s.patch.contains("-draft")
                            && s.patch.contains("+<<<<<<<")
                    });
                    v.compare(false, cx);
                    v.submit(w, cx);
                    v.review_suggestion(accept, w, cx);
                    v.submit(w, cx);
                    let text = v.editor.read(cx).value();
                    shown
                        && v.preview.is_none()
                        && v.suggestion.is_none()
                        && if accept {
                            text.contains("<<<<<<< Ours")
                        } else {
                            text.as_ref() == "draft\n"
                        }
                })
            });
            flow.check(
                if accept {
                    "editing a Mergiraf suggestion requires another review before staging"
                } else {
                    "rejecting a Mergiraf suggestion keeps the current draft"
                },
                reviewed
                    && git(&repo, &["ls-files", "-u"]) == original
                    && fs::read(repo.join("file")).unwrap() == b"remembered\n",
                reviewed,
            );
        }
        flow.with(|app, _, _| app.settings.set_tool(&repo, "mergiraf", None).unwrap());
    }
    flow.with_window(|w, cx| view.update(cx, |v, cx| v.use_recorded(true, w, cx)));
    let start = Instant::now();
    while flow.with_window(|_, cx| view.read(cx).preview.is_none()) && start.elapsed() < PATIENCE {
        flow.pause(PAUSE).await;
    }
    flow.draw();
    let reviewed = flow.with_window(|w, cx| {
        view.update(cx, |v, cx| {
            let patch = v
                .preview
                .as_ref()
                .is_some_and(|(_, p, _)| p.contains("+remembered"));
            v.use_recorded(false, w, cx);
            v.submit(w, cx);
            patch && v.preview.is_none() && v.editor.read(cx).value().contains("<<<<<<<")
        })
    });
    flow.idle().await;
    flow.check(
        "rejecting a recorded resolution changes only the editor",
        reviewed
            && !git(&repo, &["ls-files", "-u"]).is_empty()
            && fs::read(repo.join("file")).unwrap() == b"remembered\n",
        reviewed,
    );
    flow.with_window(|w, cx| w.close_dialog(cx));
    flow.open_project(&repos.root).await;
}

async fn sparse_checkout(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("sparse-checkout");
    fs::create_dir_all(repo.join("api")).unwrap();
    fs::create_dir_all(repo.join("web")).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "api/file", "server");
    save(&repo, "web/file", "client");
    flow.open_project(&repo).await;
    let before = head(&repo);
    for full in [false, true] {
        let view = flow.with(|app, w, cx| app.sparse(w, cx).unwrap());
        for step in 0..2 {
            let start = Instant::now();
            while !flow.with_window(|_, cx| view.read(cx).loaded()) && start.elapsed() < PATIENCE {
                flow.pause(PAUSE).await;
            }
            flow.draw();
            if step == 0 {
                flow.with_window(|_, cx| view.update(cx, |v, cx| v.test_review(full, cx)));
            }
        }
        let preview = flow.with_window(|_, cx| view.read(cx).preview_matches(full));
        flow.check(
            "sparse preview lists the exact path before checkout",
            preview && repo.join("api/file").exists() != full,
            preview,
        );
        flow.with_window(|w, cx| view.update(cx, |v, cx| v.submit(w, cx)));
        flow.idle().await;
        flow.pause(Duration::from_millis(350)).await;
        let error = flow.error();
        flow.check(
            "sparse changes and full restoration preserve HEAD",
            repo.join("api/file").exists() == full
                && repo.join("web/file").exists()
                && head(&repo) == before,
            error,
        );
    }
    flow.open_project(&repos.root).await;
}

async fn branch_stack(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("stack-review");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "file", "base");
    git(&repo, &["switch", "-qc", "lower"]);
    save(&repo, "first", "one");
    let first = head(&repo);
    git(&repo, &["switch", "-qc", "upper"]);
    save(&repo, "second", "two");
    let last = head(&repo);
    git(&repo, &["switch", "main"]);
    save(&repo, "third", "three");
    let base = head(&repo);
    git(
        &repo,
        &["remote", "add", "origin", "https://github.com/team/app.git"],
    );
    let remote = gitok_core::remotes(&repo).unwrap().remove(0);
    flow.open_project(&repo).await;
    let panel = flow.with(|app, w, cx| {
        app.settings.set_hosting_source(&repo, &remote).unwrap();
        app.hosting_panel(
            &remote,
            std::sync::Arc::new(super::hosting::fixture::Fixture),
            gitok_core::Cancel::default(),
            true,
            w,
            cx,
        )
        .unwrap()
    });
    for step in 0..2 {
        let start = Instant::now();
        while !flow.with_window(|_, cx| panel.read(cx).loaded()) && start.elapsed() < PATIENCE {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        if step == 0 {
            flow.with_window(|_, cx| {
                panel.update(cx, |p, cx| p.test_stack(first.clone(), last.clone(), cx))
            });
        }
    }
    let clean = head(&repo) == base;
    let reviewed = flow.with_window(|w, cx| panel.update(cx, |p, cx| p.test_layer(w, cx)));
    flow.idle().await;
    let error = flow.error();
    flow.check(
        "stack approval rebases the first branch and leaves its child unchanged",
        clean
            && reviewed
            && git(&repo, &["rev-parse", "lower^"]) == base
            && git(&repo, &["rev-parse", "upper"]) == last,
        error,
    );
    flow.open_project(&repos.root).await;
}
