//! Riwayat, branch, worktree, dan pointer submodule pada repo sungguhan.

mod common;

use std::{fs, path::Path};

use common::{Remotes, git, push, save};
use gitok_core::{
    BranchEntry, ChangeKind, Commit, Diff, GitError, RefKind, Workspace, Worktree, add_worktree,
    branches, commit_diff, create_branch, details, log, outermost, remove_worktree, switch,
    update_submodule, worktrees,
};

fn head(dir: &Path) -> String {
    git(dir, &["rev-parse", "HEAD"])
}

fn branch(dir: &Path) -> String {
    git(dir, &["branch", "--show-current"])
}

fn entry(dir: &Path, name: &str) -> BranchEntry {
    let all = branches(dir).unwrap();
    let found = all.iter().find(|entry| entry.name == name);
    found.unwrap_or_else(|| panic!("{name}: {all:?}")).clone()
}

fn commits(dir: &Path) -> Vec<Commit> {
    log(dir, 100).unwrap().commits
}

fn patch(dir: &Path, commit: &Commit, path: &str) -> String {
    let details = details(dir, commit).unwrap();
    let change = details
        .changes
        .iter()
        .find(|change| change.path == Path::new(path))
        .unwrap();
    match commit_diff(dir, commit, change).unwrap() {
        Diff::Patch(patch) => patch,
        Diff::TooLarge => panic!("too large"),
    }
}

fn message(result: Result<(), GitError>) -> String {
    match result {
        Err(GitError::Failed(message)) => message,
        other => panic!("{other:?}"),
    }
}

/// Proyek `app` dengan submodule `libs/sub`, semuanya sudah di-push.
fn project(remotes: &Remotes) -> std::path::PathBuf {
    let sub = remotes.clone("sub", "sub-other");
    save(&sub, "s.txt", "one\n");
    push(&sub).unwrap();
    let app = remotes.clone("app", "app");
    save(&app, "a.txt", "one\n");
    let url = remotes.url("sub");
    git(&app, &["submodule", "--quiet", "add", &url, "libs/sub"]);
    git(&app, &["commit", "-qm", "Add submodule"]);
    push(&app).unwrap();
    // `git submodule update` dijalankan Gitok tanpa `-c` milik tes.
    git(&app, &["config", "protocol.file.allow", "always"]);
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com")] {
        git(&app.join("libs/sub"), &["config", key, value]);
    }
    app
}

fn worktree(root: &Path, repo: &Path, name: &str) -> Worktree {
    let all = worktrees(root, repo).unwrap();
    let path = all.path_for(name);
    let found = all.entries.iter().find(|entry| entry.path == path);
    found.unwrap_or_else(|| panic!("{path:?}: {all:?}")).clone()
}

#[test]
fn history_lists_commits_with_their_names() {
    let remotes = Remotes::new(&["app"]);
    let (app, _) = remotes.pair("app");
    git(&app, &["tag", "-a", "v1", "-m", "release"]);
    git(
        &app,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "Title é, two\n\nContent one\n\nContent two",
        ],
    );

    let commits = commits(&app);
    assert_eq!(commits.len(), 2);
    assert_eq!(commits[0].subject, "Title é, two");
    assert_eq!(commits[0].author, "Test");
    assert_eq!(commits[0].oid, head(&app));
    assert_eq!(commits[0].parents, [commits[1].oid.clone()]);
    assert_eq!(commits[0].time.len(), 5, "{:?}", commits[0].time);
    let names = |commit: &Commit| {
        let refs = commit.refs.iter();
        refs.map(|item| (item.kind, item.name.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&commits[0]), [(RefKind::Head, "main".into())]);
    assert_eq!(
        names(&commits[1]),
        [
            (RefKind::Tag, "v1".into()),
            (RefKind::Remote, "origin/main".into())
        ]
    );
    let details = details(&app, &commits[0]).unwrap();
    assert_eq!(details.body, "Content one\n\nContent two");
    assert!(details.changes.is_empty());

    let short = log(&app, 1).unwrap();
    assert_eq!((short.commits.len(), short.has_more), (1, true));
    let exact = log(&app, 2).unwrap();
    assert_eq!((exact.commits.len(), exact.has_more), (2, false));
}

#[test]
fn user_configuration_does_not_change_the_history() {
    let remotes = Remotes::new(&["app"]);
    let (app, _) = remotes.pair("app");
    for (key, value) in [
        ("log.showSignature", "true"),
        ("log.decorate", "no"),
        ("log.date", "relative"),
        ("format.pretty", "oneline"),
        ("color.ui", "always"),
        ("diff.noprefix", "true"),
    ] {
        git(&app, &["config", key, value]);
    }
    let commits = commits(&app);
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].refs.len(), 2);
    let patch = patch(&app, &commits[0], "a.txt");
    assert!(patch.starts_with("diff --git a/a.txt b/a.txt\n"), "{patch}");
}

#[test]
fn a_commit_shows_what_it_changed() {
    let remotes = Remotes::new(&["app"]);
    let (app, _) = remotes.pair("app");
    let long = "a line long enough to be recognized\n".repeat(5);
    save(&app, "old é.txt", &long);
    git(&app, &["mv", "old é.txt", "new.txt"]);
    git(&app, &["rm", "-q", "a.txt"]);
    git(&app, &["commit", "-qm", "Move and delete"]);

    let commits = commits(&app);
    let changes = details(&app, &commits[0]).unwrap().changes;
    let kinds = changes
        .iter()
        .map(|change| (change.path.to_str().unwrap(), change.kind))
        .collect::<Vec<_>>();
    assert_eq!(
        kinds,
        [
            ("a.txt", ChangeKind::Deleted),
            ("new.txt", ChangeKind::Renamed)
        ]
    );
    assert_eq!(changes[1].original.as_deref(), Some(Path::new("old é.txt")));
    assert!(patch(&app, &commits[0], "a.txt").contains("\n-initial\n"));
    assert!(patch(&app, &commits[0], "new.txt").contains("rename from old é.txt"));

    // Commit pertama tidak punya induk.
    let first = commits.last().unwrap();
    assert!(first.parents.is_empty());
    assert_eq!(
        details(&app, first).unwrap().changes[0].kind,
        ChangeKind::Added
    );
    assert!(patch(&app, first, "a.txt").contains("\n+initial\n"));
}

#[test]
fn a_merge_shows_what_it_brought_in() {
    let remotes = Remotes::new(&["app"]);
    let (app, _) = remotes.pair("app");
    create_branch(&app, "feature").unwrap();
    save(&app, "feature.txt", "x\n");
    switch(&app, &entry(&app, "main")).unwrap();
    save(&app, "primary.txt", "y\n");
    git(&app, &["merge", "-q", "--no-edit", "feature"]);

    let merge = &commits(&app)[0];
    assert!(merge.is_merge());
    let changes = details(&app, merge).unwrap().changes;
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].path, Path::new("feature.txt"));
}

#[test]
fn branches_can_be_created_and_switched() {
    let remotes = Remotes::new(&["app"]);
    let (app, other) = remotes.pair("app");
    git(&other, &["switch", "-qc", "from/friend"]);
    save(&other, "friend.txt", "x\n");
    git(&other, &["push", "-q", "-u", "origin", "from/friend"]);
    git(&app, &["fetch", "-q"]);
    git(&app, &["remote", "set-head", "origin", "main"]);

    fs::write(app.join("a.txt"), "not committed\n").unwrap();
    create_branch(&app, "feature/new").unwrap();
    assert_eq!(branch(&app), "feature/new");
    assert_eq!(
        fs::read_to_string(app.join("a.txt")).unwrap(),
        "not committed\n"
    );

    // Di-push tanpa `-u`: namanya sama walau belum saling terhubung.
    git(&app, &["push", "-q", "origin", "feature/new"]);
    // `origin/main` sudah diwakili `main`, dan `origin/HEAD` hanya penunjuk.
    let names = branches(&app).unwrap();
    let mut names = names
        .iter()
        .map(|entry| (entry.name.as_str(), entry.is_remote, entry.is_current))
        .collect::<Vec<_>>();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            ("feature/new", false, true),
            ("main", false, false),
            ("origin/from/friend", true, false)
        ]
    );

    let remote = entry(&app, "origin/from/friend");
    assert_eq!(remote.local_name(), "from/friend");
    switch(&app, &remote).unwrap();
    assert_eq!(branch(&app), "from/friend");
    assert_eq!(
        git(&app, &["rev-parse", "--abbrev-ref", "@{upstream}"]),
        "origin/from/friend"
    );

    let invalid = message(create_branch(&app, "two words"));
    assert_eq!(invalid, "fatal: 'two words' is not a valid branch name");
    assert!(message(create_branch(&app, "-x")).contains("not a valid branch name"));
    assert!(message(create_branch(&app, "main")).contains("already exists"));
    assert_eq!(branch(&app), "from/friend");
}

#[test]
fn switching_never_overwrites_or_strands_work() {
    let remotes = Remotes::new(&["app"]);
    let (app, _) = remotes.pair("app");
    create_branch(&app, "feature").unwrap();
    save(&app, "a.txt", "feature version\n");
    fs::write(app.join("a.txt"), "not committed\n").unwrap();
    let error = switch(&app, &entry(&app, "main")).unwrap_err();
    assert!(
        matches!(&error, GitError::WouldOverwrite {path, ..} if path == Path::new("a.txt")),
        "{error}"
    );
    let refused = error.to_string();
    assert!(refused.contains("would be overwritten"), "{refused}");
    assert_eq!(
        fs::read_to_string(app.join("a.txt")).unwrap(),
        "not committed\n"
    );
    git(&app, &["restore", "a.txt"]);

    git(&app, &["switch", "-q", "--detach"]);
    // Terlepas tetapi masih dimiliki sebuah branch: aman ditinggalkan.
    switch(&app, &entry(&app, "main")).unwrap();
    git(&app, &["switch", "-q", "--detach"]);
    save(&app, "detached.txt", "x\n");
    let lost = head(&app);
    let refused = message(switch(&app, &entry(&app, "main")));
    assert_eq!(
        refused,
        "1 commit here is on no branch and would be lost. Create a branch first to keep it."
    );
    assert_eq!(head(&app), lost);
    create_branch(&app, "safe").unwrap();
    switch(&app, &entry(&app, "main")).unwrap();
    assert_eq!(git(&app, &["rev-parse", "safe"]), lost);
}

#[test]
fn worktrees_are_added_next_to_the_project() {
    let remotes = Remotes::new(&["app", "sub"]);
    let app = project(&remotes);
    let all = worktrees(&app, &app).unwrap();
    assert_eq!(all.entries.len(), 1);
    assert!(all.entries[0].is_main && all.entries[0].is_current);
    assert_eq!(all.entries[0].path, app);
    let path = all.path_for("feature/new");
    assert_eq!(path, remotes.path().join("app.worktrees/feature-new"));

    add_worktree(&app, &path, "feature/new").unwrap();
    let added = worktree(&app, &app, "feature/new");
    assert_eq!(added.branch.as_deref(), Some("feature/new"));
    assert_eq!(added.oid, head(&app));
    assert!(!added.is_main && !added.is_current && !added.is_missing);
    assert_eq!(entry(&app, "feature/new").worktree, Some(path.clone()));
    let occupied = entry(&app, "feature/new");
    assert_eq!(
        message(switch(&app, &occupied)),
        "This branch is already used by another worktree. Open that worktree instead."
    );
    assert_eq!(branch(&app), "main");

    // Dilihat dari worktree itu, tempat untuk yang berikutnya tetap sama.
    let from_there = worktrees(&path, &path).unwrap();
    assert!(from_there.entries[1].is_current && !from_there.entries[0].is_current);
    assert_eq!(from_there.path_for("x"), all.path_for("x"));

    // Branch yang sudah ada dipakai, bukan ditolak.
    git(&app, &["branch", "old"]);
    add_worktree(&app, &all.path_for("old"), "old").unwrap();
    assert_eq!(branch(&all.path_for("old")), "old");

    // `feature/new` sudah memakai nama ini sebagai folder, tetapi bukan branch
    // yang diminta.
    let taken = message(add_worktree(&app, &all.path_for("feature"), "feature"));
    assert!(taken.contains("'refs/heads/feature/new' exists"), "{taken}");

    let invalid = message(add_worktree(&app, &all.path_for("a b"), "a b"));
    assert_eq!(invalid, "fatal: 'a b' is not a valid branch name");

    remove_worktree(&app, &path).unwrap();
    switch(&app, &occupied).unwrap();
    assert_eq!(branch(&app), "feature/new");
}

#[test]
fn submodules_have_their_own_worktrees() {
    let remotes = Remotes::new(&["app", "sub"]);
    let app = project(&remotes);
    let sub = app.join("libs/sub");
    let all = worktrees(&app, &sub).unwrap();
    // Git menyebut `.git/modules/libs/sub`.
    assert_eq!(all.entries[0].path, sub);
    assert!(all.entries[0].is_current);
    let path = all.path_for("test");
    assert_eq!(path, remotes.path().join("app-libs-sub.worktrees/test"));
    add_worktree(&sub, &path, "test").unwrap();
    // Induknya tidak melihat folder baru.
    assert_eq!(git(&app, &["status", "--porcelain"]), "");
    assert_eq!(outermost(&sub), app);
    assert_eq!(outermost(&app), app);
    remove_worktree(&sub, &path).unwrap();
    assert!(!path.exists());
}

#[test]
fn removing_a_worktree_keeps_unsaved_work() {
    let remotes = Remotes::new(&["app", "sub"]);
    let app = project(&remotes);
    let path = worktrees(&app, &app).unwrap().path_for("feature");
    add_worktree(&app, &path, "feature").unwrap();
    let sub = path.join("libs/sub");
    git(&path, &["submodule", "--quiet", "update", "--init"]);
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com")] {
        git(&sub, &["config", key, value]);
    }

    let refused = |expected: &str| {
        let message = message(remove_worktree(&app, &path));
        assert!(message.ends_with(&format!(": {expected}.")), "{message}");
        assert!(sub.join("s.txt").exists());
    };
    fs::write(path.join("new.txt"), "x").unwrap();
    refused("uncommitted changes");
    fs::remove_file(path.join("new.txt")).unwrap();

    fs::write(sub.join("s.txt"), "modified\n").unwrap();
    refused("uncommitted changes, uncommitted changes in libs/sub");
    git(&sub, &["stash", "-q"]);
    refused("stashed changes in libs/sub");
    git(&sub, &["stash", "drop", "-q"]);

    // Commit submodule di worktree tidak ada di tempat lain sampai di-push.
    git(&sub, &["switch", "-qc", "work"]);
    save(&sub, "work.txt", "x\n");
    git(&sub, &["switch", "-q", "--detach", "HEAD~"]);
    refused("1 commit in libs/sub on no remote");
    git(&sub, &["push", "-q", "origin", "work"]);

    git(&path, &["switch", "-q", "--detach"]);
    save(&path, "detached.txt", "x\n");
    refused("commits on no branch");
    git(&path, &["branch", "save"]);

    remove_worktree(&app, &path).unwrap();
    assert!(!path.exists());
    assert_eq!(worktrees(&app, &app).unwrap().entries.len(), 1);
    // Branch-nya tetap ada.
    entry(&app, "feature");
    entry(&app, "save");
}

#[test]
fn locked_missing_and_main_worktrees() {
    let remotes = Remotes::new(&["app"]);
    let (app, _) = remotes.pair("app");
    let path = worktrees(&app, &app).unwrap().path_for("x");
    add_worktree(&app, &path, "x").unwrap();
    git(&app, &["worktree", "lock", path.to_str().unwrap()]);
    assert!(worktree(&app, &app, "x").is_locked);
    assert!(message(remove_worktree(&app, &path)).contains("locked"));
    assert!(path.exists());
    git(&app, &["worktree", "unlock", path.to_str().unwrap()]);

    fs::remove_dir_all(&path).unwrap();
    assert!(worktree(&app, &app, "x").is_missing);
    remove_worktree(&app, &path).unwrap();
    assert_eq!(worktrees(&app, &app).unwrap().entries.len(), 1);

    assert!(message(remove_worktree(&app, &app)).contains("main working tree"));
    assert!(app.join("a.txt").exists());
}

#[test]
fn submodules_follow_the_commit_of_their_parent() {
    let remotes = Remotes::new(&["app", "sub"]);
    let app = project(&remotes);
    let (sub, path) = (app.join("libs/sub"), Path::new("libs/sub"));
    let first = head(&sub);
    save(&sub, "s.txt", "two\n");
    push(&sub).unwrap();
    let second = head(&sub);
    git(&app, &["commit", "-qam", "Advance submodule"]);

    // Bisa dimajukan: tetap di branch-nya.
    git(&sub, &["reset", "-q", "--hard", &first]);
    update_submodule(&app, path).unwrap();
    assert_eq!((head(&sub), branch(&sub)), (second.clone(), "main".into()));

    // Induk kembali ke versi lama: branch submodule tetap menyimpan commit-nya.
    git(&app, &["reset", "-q", "--hard", "HEAD~"]);
    update_submodule(&app, path).unwrap();
    assert_eq!((head(&sub), branch(&sub)), (first.clone(), String::new()));
    assert_eq!(git(&sub, &["rev-parse", "main"]), second);
    assert!(
        Workspace::open(&app)
            .unwrap()
            .root()
            .status()
            .unwrap()
            .is_clean()
    );

    // Commit yang tidak dimiliki branch mana pun tidak ditinggalkan.
    save(&sub, "detached.txt", "x\n");
    let stranded = head(&sub);
    assert!(message(update_submodule(&app, path)).contains("on no branch"));
    assert_eq!(head(&sub), stranded);
    git(&sub, &["switch", "-qc", "save"]);

    // Perubahan yang belum di-commit tidak tertimpa.
    save(&sub, "s.txt", "other\n");
    fs::write(sub.join("s.txt"), "not committed\n").unwrap();
    assert!(update_submodule(&app, path).is_err());
    assert_eq!(
        fs::read_to_string(sub.join("s.txt")).unwrap(),
        "not committed\n"
    );
}

#[test]
fn updating_an_empty_submodule_leaves_the_parent_alone() {
    let remotes = Remotes::new(&["app", "sub"]);
    let app = project(&remotes);
    git(&app, &["submodule", "--quiet", "deinit", "libs/sub"]);
    let before = head(&app);
    // Data git-nya masih ada, jadi tidak perlu meng-clone lagi.
    update_submodule(&app, Path::new("libs/sub")).unwrap();
    assert!(app.join("libs/sub/s.txt").exists());
    assert_eq!((head(&app), branch(&app)), (before, "main".into()));
}

#[test]
fn a_submodule_commit_is_fetched_when_missing() {
    let remotes = Remotes::new(&["app", "sub"]);
    let app = project(&remotes);
    let other = remotes.path().join("sub-other");
    save(&other, "s.txt", "from friend\n");
    push(&other).unwrap();
    let recorded = head(&other);
    let info = format!("160000,{recorded},libs/sub");
    git(&app, &["update-index", "--cacheinfo", &info]);

    let sub = app.join("libs/sub");
    update_submodule(&app, Path::new("libs/sub")).unwrap();
    assert_eq!((head(&sub), branch(&sub)), (recorded, "main".into()));
}

#[test]
fn switch_reviews_staged_and_new_files_but_keeps_unrelated_edits() {
    let remotes = Remotes::new(&["app"]);
    let (repo, _) = remotes.pair("app");
    let name = "new user's notes.txt";
    create_branch(&repo, "topic").unwrap();
    save(&repo, name, "branch version\n");
    git(&repo, &["switch", "main"]);
    let target = entry(&repo, "topic");
    let before = head(&repo);
    fs::write(repo.join(name), "local draft\n").unwrap();
    for staged in [false, true] {
        if staged {
            git(&repo, &["add", "--", name]);
        }
        let index = git(&repo, &["ls-files", "--stage"]);
        let error = switch(&repo, &target).unwrap_err();
        assert!(
            matches!(&error, GitError::WouldOverwrite {path, destination} if path == Path::new(name) && destination == "topic"),
            "{error}"
        );
        assert_eq!(before, head(&repo));
        assert_eq!(git(&repo, &["ls-files", "--stage"]), index);
        assert_eq!(
            fs::read_to_string(repo.join(name)).unwrap(),
            "local draft\n"
        );
    }
    git(&repo, &["restore", "--staged", "--", name]);
    fs::rename(repo.join(name), repo.join("other.txt")).unwrap();
    fs::write(repo.join("a.txt"), "edited\n").unwrap();
    switch(&repo, &target).unwrap();
    assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "edited\n");
    assert_eq!(
        fs::read_to_string(repo.join("other.txt")).unwrap(),
        "local draft\n"
    );
    assert_eq!(git(&repo, &["stash", "list"]), "");
}

#[test]
fn pull_worktree_pins_a_fork_revision_and_protects_local_edits() {
    use gitok_core::{Cancel, PullWorktree, remotes};
    let server = Remotes::new(&["base", "fork"]);
    let (fork, repo) = server.pair("base");
    git(&fork, &["remote", "add", "mine", &server.url("fork")]);
    let remote = remotes(&repo).unwrap().remove(0);
    let original = head(&repo);
    let publish = || {
        git(&fork, &["push", "mine", "HEAD:refs/heads/contribution"]);
        git(&fork, &["push", "origin", "HEAD:refs/pull/42/head"]);
    };
    save(&fork, "pr", "first");
    publish();
    let plan = PullWorktree::review(&repo, &repo, &remote, 42, &head(&fork)).unwrap();
    save(&fork, "pr", "second");
    publish();
    let cancel = Cancel::default();
    assert!(
        plan.create(&repo, &cancel)
            .unwrap_err()
            .to_string()
            .contains("changed")
    );
    assert!(!plan.path().exists());
    let next = PullWorktree::review(&repo, &repo, &remote, 42, &head(&fork)).unwrap();
    next.create(&repo, &cancel).unwrap();
    assert_eq!(head(&repo), original);
    assert_eq!(head(next.path()), head(&fork));
    fs::write(next.path().join("pr"), "mine").unwrap();
    assert!(remove_worktree(&repo, next.path()).is_err());
    assert_eq!(fs::read(next.path().join("pr")).unwrap(), b"mine");
    git(next.path(), &["restore", "pr"]);
    remove_worktree(&repo, next.path()).unwrap();
    next.create(&repo, &cancel).unwrap();
    assert_eq!(head(next.path()), head(&fork));
    assert_eq!(remotes(&repo).unwrap(), vec![remote.clone()]);
    remove_worktree(&repo, next.path()).unwrap();
    git(&repo, &["remote", "set-url", "origin", &server.url("fork")]);
    assert!(
        next.create(&repo, &cancel)
            .unwrap_err()
            .to_string()
            .contains("address")
    );
    assert!(!next.path().exists());
}
