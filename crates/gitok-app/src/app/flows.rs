//! `gitok --check-flows <folder>`: jalankan alur kerja sungguhan di jendela
//! sungguhan, lalu keluar. Hanya ada di build Dev.
//!
//! Proyek dan `git` yang bisa diperlambat disiapkan oleh `tests/flows.rs`.
//! Skenarionya berurutan, dan yang belakangan memakai hasil yang sebelumnya.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{self, Command},
    sync::atomic::{AtomicUsize, Ordering},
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

/// Berisi lama jeda dan potongan perintah git yang harus diperlambat.
const SLOW_GIT: &str = "GITOK_SLOW_GIT";
/// Berisi lama jeda, kode keluar, dan jawaban agent tiruan.
const FAKE_AGENT: &str = "GITOK_FAKE_AGENT";
/// Awal nama file tempat terminal dan editor tiruan mencatat yang diterimanya.
#[cfg(not(target_os = "macos"))]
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
        let Some(root) = flow.with(|this, _, _| this.navigation.repo().cloned()) else {
            check::fail("the project could not be opened");
        };
        let repos = Repos {
            auth: root.join("libs/auth"),
            core_repo: root.join("libs/core"),
            root,
        };
        file_history(&mut flow, &repos).await;
        appearance(&mut flow, &repos).await;
        palette(&mut flow, &repos).await;
        part_of_a_file(&mut flow, &repos).await;
        arrows(&mut flow, &repos).await;
        late_results(&mut flow, &repos).await;
        drafts(&mut flow, &repos).await;
        refusals(&mut flow, &repos).await;
        failed_commits(&mut flow, &repos).await;
        locked(&mut flow, &repos).await;
        auto_commit(&mut flow, &repos).await;
        auto_commit_with_agent(&mut flow, &repos).await;
        worktree(&mut flow, &repos).await;
        sync(&mut flow, &repos).await;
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
        remotes(&mut flow, &repos).await;
        projects(&mut flow, &repos).await;
        dropping(&mut flow, &repos).await;
        switching_projects(&mut flow, &repos).await;
        rewrite(&mut flow, &repos).await;
        branching(&mut flow, &repos).await;
        checkout_commit(&mut flow, &repos.root).await;
        create_projects(&mut flow, &repos).await;
        workspaces(&mut flow, &repos).await;
        settings(&mut flow).await;
        motion(&mut flow, &repos).await;
        // Terakhir, karena jendela lain bisa menutupi yang ini.
        outside(&mut flow, &repos).await;
        println!("Flows finished, {} failed.", flow.failures);
        process::exit(i32::from(flow.failures > 0));
    })
    .detach();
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
        (Scheme::Light, FontSize::Small, false, 12.),
        (Scheme::Dark, FontSize::Large, true, 16.),
    ] {
        let choice = Appearance { theme, font };
        flow.with(|this, window, cx| this.choose_appearance(choice, window, cx));
        flow.draw();
        let actual = flow.with(|_, window, cx| (cx.theme().is_dark(), window.rem_size()));
        let saved = Settings::load(folders::settings()).0.appearance();
        flow.check(
            "theme and font size apply immediately and persist",
            actual == (dark, px(size)) && saved == choice,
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

/// Stage satu bagian dari sebuah file, lalu commit.
async fn part_of_a_file(flow: &mut Flow<'_>, repos: &Repos) {
    let file = Path::new("long.txt");
    flow.open_file(file);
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
    flow.with(|this, _, cx| this.show_page(Page::History, cx));
    flow.slow_started().await;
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
    hook(root, "pre-commit", "echo rejected by hook >&2; exit 1");
    flow.stage(root).await;
    flow.commit().await;
    let (message, error) = (flow.message(root), flow.error());
    flow.check(
        "a refused commit keeps its message",
        message == "parent message" && error.contains("rejected by hook") && head(root) == before,
        format_args!("{message:?}, error {error:?}"),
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
    fs::remove_file(&lock).expect("test lock");
    flow.reload().await;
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
            && error.contains("invalid key")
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
    flow.idle().await;
    flow.until("both worktrees", |this| {
        matches!(&this.navigation.tab().listing, Some(Ok(Listing::Worktrees(all))) if all.entries.len() == 2)
    })
    .await;
    let result = flow.done();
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
    flow.sync().await;
    let (error, remote) = (flow.error(), head(&repos.beside("auth.git")));
    flow.check(
        "Sync brings both sides together",
        error.is_empty() && remote == head(auth) && auth.join("friend.txt").exists(),
        format_args!("error {error:?}"),
    );
}

async fn sync_with_conflicts(flow: &mut Flow<'_>, repos: &Repos) {
    let (auth, friend) = (&repos.auth, repos.beside("friend"));
    git(&friend, &["pull", "--quiet"]);
    save(&friend, "a.txt", "remote version\n");
    git(&friend, &["push", "--quiet"]);
    save(auth, "a.txt", "local version\n");
    flow.reload().await;
    let remote = head(&repos.beside("auth.git"));
    flow.sync().await;
    let (message, error) = (flow.message(auth), flow.error());
    let conflicts = flow.status(auth).conflicts;
    flow.check(
        "a conflict stops Sync before anything is pushed",
        conflicts.len() == 1
            && message.starts_with("Merge")
            && !error.is_empty()
            && head(&repos.beside("auth.git")) == remote,
        format_args!("{conflicts:?}, {message:?}, error {error:?}"),
    );

    fs::write(auth.join("a.txt"), "combined version\n").expect("test file");
    flow.with(|this, window, cx| this.act_here(Some(Action::Stage(conflicts)), window, cx));
    flow.idle().await;
    flow.commit().await;
    let parents = git(auth, &["log", "-1", "--format=%p"]);
    flow.sync().await;
    let error = flow.error();
    flow.check(
        "resolving the conflict finishes the merge",
        parents.split(' ').count() == 2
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
    write_hook(&refuse, "sleep 1; echo rejected by remote >&2; exit 1");
    flow.with(|this, window, cx| this.push_all(&repos.root, window, cx));
    flow.select(&repos.root);
    let progress = flow.progress(&repos.auth).await;
    let turn = flow.with(|this, _, _| {
        let (_, turn) = this.operations.pushing_all()?;
        Some(turn.to_string())
    });
    flow.open_project(&other).await;
    let retained = flow.with(|this, window, cx| {
        let targets = this.push_all_targets();
        this.push_all(&repos.root, window, cx);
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

    fs::remove_file(refuse).expect("test hook");
    flow.with(|this, window, cx| this.push_all(&repos.root, window, cx));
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
async fn smart_sync(flow: &mut Flow<'_>, repos: &Repos) {
    let root = &repos.root;
    let auth = &repos.auth;
    let remote = repos.beside("auth.git");
    let before = head(root);
    let published = head(&remote);
    save(auth, "sync.txt", "preview\n");
    flow.reload().await;
    flow.select(auth);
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
    flow.with(|this, window, cx| this.fetch_all(&repos.root, window, cx));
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
    flow.with(|this, window, cx| this.fetch_all(&repos.root, window, cx));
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
    flow.with(|this, window, cx| this.fetch_all(&repos.root, window, cx));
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
            && error.contains("invalid key"),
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
    for line in 1..=30 {
        write(&[line]);
        flow.pause(Duration::from_millis(100)).await;
    }
    flow.pause(Duration::from_secs(2)).await;
    let (during_edits, _) = flow.slow_counts();
    let shown = flow.status(repo).unstaged;
    let now = Workspace::open(repo).ok();
    let now = now.and_then(|all| all.root().status().map(|status| status.unstaged.clone()));
    flow.check(
        "builds are ignored, and many edits are read only a few times",
        during_build == 0 && (1..=6).contains(&during_edits) && now.as_ref() == Some(&shown),
        format_args!("read {during_build} times, then {during_edits}: {shown:?}"),
    );
    fs::remove_dir_all(folder).expect("test folder");
    git(repo, &["checkout", "--quiet", "--", "external.txt"]);
    flow.with(|this, _, _| {
        this.keeps_up = false;
        this.project.watching = None;
    });
    flow.write(repo, "");
    flow.stop_counting();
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
    let (error, problem) = (flow.error(), flow.auto_fetch_problem(auth));
    flow.with(|this, _, cx| this.open_settings(cx));
    flow.draw();
    flow.with(|this, _, cx| this.close_settings(cx));
    fs::rename(&away, &remote).expect("test remote");
    flow.with(|this, window, cx| this.act(auth.clone(), Action::Fetch, window, cx));
    flow.idle().await;
    let (still, now) = (flow.auto_fetch_problem(auth), flow.error());
    flow.check(
        "an unreachable remote is only mentioned at its button, until it answers",
        error.is_empty() && problem.is_some() && still.is_none() && now.is_empty(),
        format_args!("error {error:?}, {problem:?}, then {still:?}, {now:?}"),
    );
    flow.choose_auto_fetch(None);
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

/// Remote bisa ditambah, diubah alamatnya, lalu dihapus dari tab Remotes.
async fn remotes(flow: &mut Flow<'_>, repos: &Repos) {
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
            input.set_value("https://example.org/backup.git", window, cx);
        });
        this.save_remote(window, cx);
    });
    flow.idle().await;
    flow.until("the new remote", |this| {
        matches!(&this.navigation.tab().listing, Some(Ok(Listing::Remotes(all))) if all.len() == 2)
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
    flow.until("the first project", |this| this.is_open_now(&repos.root))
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
    flow.until("the other project", |this| this.is_open_now(&friend))
        .await;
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
        visible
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
    flow.with(|this, window, cx| {
        this.act_here(
            Some(Action::Merge {
                source: merged_branch,
                into: "main".into(),
            }),
            window,
            cx,
        );
    });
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
    flow.with(|this, window, cx| {
        this.act_here(
            Some(Action::Merge {
                source: conflicting_branch,
                into: "main".into(),
            }),
            window,
            cx,
        );
    });
    flow.idle().await;
    let error = flow.error();
    let draft = flow.message(root);
    flow.check(
        "a conflicted merge waits to be resolved",
        error.contains("both branches") && draft.contains("conflicting"),
        format_args!("error {error:?}, draft {draft:?}"),
    );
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
    save(&repo, "old.txt", "first\nold\n");
    let original = head(&repo);
    git(&repo, &["switch", "-qc", "side"]);
    save(&repo, "other.txt", "other branch");
    git(&repo, &["switch", "-q", "main"]);
    git(&repo, &["mv", "old.txt", "new.txt"]);
    git(&repo, &["commit", "-qm", "Rename"]);
    save(&repo, "new.txt", "first\nnew\n");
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
    flow.open_project(&repos.root).await;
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
    flow.with(|this, window, cx| this.reset_git_program(window, cx));
    flow.idle().await;
    let saved = Settings::load(folders::settings()).0.git_program();
    flow.check(
        "Use PATH clears the saved Git program",
        saved.is_none(),
        format_args!("{saved:?}"),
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

    /// Tekan dan lepas sebuah tombol, seperti dari keyboard.
    fn press(&mut self, key: &'static str) {
        self.draw();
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
            this.operations.is_idle() && !this.project.is_reading()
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
                this.toggle_file(Source::Area(Area::Unstaged), change, cx);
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

    async fn sync(&mut self) {
        let strategy = self.with(|this, _, _| this.settings.pull().strategy());
        let action = Action::Pull {
            branch: "main".into(),
            then_push: true,
            strategy,
        };
        self.with(|this, window, cx| this.act_here(Some(action), window, cx));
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
