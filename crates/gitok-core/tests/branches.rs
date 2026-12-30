mod common;

use std::path::Path;

use common::{commit, git, repository, save, status, write};
use gitok_core::{
    BranchEntry, Merged, branches, checkout_commit, delete_branch, merge, rename_branch,
};

/// Baris `name` seperti yang dibaca Gitok.
fn entry(repo: &Path, name: &str) -> BranchEntry {
    branches(repo)
        .unwrap()
        .into_iter()
        .find(|branch| branch.name == name)
        .unwrap_or_else(|| panic!("branch {name} is missing"))
}

fn names(repo: &Path) -> Vec<String> {
    branches(repo)
        .unwrap()
        .into_iter()
        .filter(|branch| !branch.is_remote)
        .map(|branch| branch.name)
        .collect()
}

#[test]
fn checkout_detaches_without_moving_the_branch_or_losing_local_edits() {
    let dir = repository(&[("a", b"initial"), ("b", b"initial")]);
    let repo = dir.path();
    let target = git(repo, &["rev-parse", "HEAD"]);
    save(repo, "a", "new");
    let from = status(repo).branch;
    write(repo, "b", "staged");
    git(repo, &["add", "b"]);
    write(repo, "b", "local");

    checkout_commit(repo, &from, &target).unwrap();
    assert!(status(repo).branch.is_detached());
    assert_eq!(git(repo, &["rev-parse", "HEAD"]), target);
    assert_eq!(git(repo, &["rev-parse", "main"]), from.oid.unwrap());
    assert_eq!(std::fs::read(repo.join("a")).unwrap(), b"initial");
    assert_eq!(git(repo, &["show", ":b"]), "staged");
    assert_eq!(std::fs::read(repo.join("b")).unwrap(), b"local");
    gitok_core::switch(repo, &entry(repo, "main")).unwrap();
    assert!(entry(repo, "main").is_current);
}

#[test]
fn checkout_refuses_to_overwrite_local_or_ignored_files() {
    let dir = repository(&[("a", b"initial"), ("data", b"old")]);
    let repo = dir.path();
    let target = git(repo, &["rev-parse", "HEAD"]);
    git(repo, &["rm", "data"]);
    save(repo, "a", "new");
    let from = status(repo).branch;
    write(repo, "a", "edit");
    checkout_commit(repo, &from, &target).unwrap_err();
    assert_eq!(std::fs::read(repo.join("a")).unwrap(), b"edit");
    git(repo, &["restore", "a"]);
    write(repo, ".gitignore", "data\n");
    write(repo, "data", "private");
    checkout_commit(repo, &from, &target).unwrap_err();
    assert_eq!(std::fs::read(repo.join("data")).unwrap(), b"private");
    assert_eq!(status(repo).branch, from);
}

#[test]
fn checkout_checks_the_original_head_and_requires_a_full_hash() {
    let dir = repository(&[("a", b"initial")]);
    let repo = dir.path();
    let target = git(repo, &["rev-parse", "HEAD"]);
    save(repo, "a", "new");
    let from = status(repo).branch;
    for invalid in [
        "HEAD^",
        &target[..7],
        "--discard-changes",
        &"g".repeat(target.len()),
    ] {
        checkout_commit(repo, &from, invalid).unwrap_err();
    }
    git(repo, &["switch", "-c", "other"]);
    checkout_commit(repo, &from, &target).unwrap_err();
    assert!(entry(repo, "other").is_current);
    git(repo, &["switch", "main"]);
    save(repo, "a", "again");
    checkout_commit(repo, &from, &target).unwrap_err();
    assert!(entry(repo, "main").is_current);
    assert_eq!(git(repo, &["show", "HEAD:a"]), "again");
}

#[test]
fn checkout_keeps_commits_made_while_detached() {
    let dir = repository(&[("a", b"initial")]);
    let repo = dir.path();
    let target = git(repo, &["rev-parse", "HEAD"]);
    checkout_commit(repo, &status(repo).branch, &target).unwrap();
    save(repo, "a", "own");
    let here = status(repo).branch;
    let error = checkout_commit(repo, &here, &target).unwrap_err();
    assert!(error.to_string().contains("Create a branch first"));
    assert_eq!(status(repo).branch, here);
    gitok_core::create_branch(repo, "save").unwrap();
    checkout_commit(repo, &status(repo).branch, &target).unwrap();
    assert_eq!(git(repo, &["rev-parse", "save"]), here.oid.unwrap());
}

#[test]
fn rename_changes_the_name_and_follows_the_branch_you_are_on() {
    let dir = repository(&[("a", b"a\n")]);
    let repo = dir.path();
    git(repo, &["switch", "-c", "old"]);
    save(repo, "b.txt", "on old\n");
    git(repo, &["switch", "main"]);
    let tip = git(repo, &["rev-parse", "old"]);
    rename_branch(repo, &entry(repo, "old"), "new").unwrap();
    assert!(!names(repo).contains(&"old".into()));
    assert_eq!(git(repo, &["rev-parse", "new"]), tip);

    rename_branch(repo, &entry(repo, "main"), "primary").unwrap();
    assert_eq!(git(repo, &["symbolic-ref", "--short", "HEAD"]), "primary");
    assert!(
        branches(repo)
            .unwrap()
            .iter()
            .all(|branch| { !branch.is_current || branch.name == "primary" })
    );
}

#[test]
fn rename_refuses_a_name_that_exists_and_a_branch_that_is_gone() {
    let dir = repository(&[("a", b"a\n")]);
    let repo = dir.path();
    git(repo, &["switch", "-c", "feature"]);
    git(repo, &["switch", "main"]);
    rename_branch(repo, &entry(repo, "main"), "feature").unwrap_err();
    assert!(names(repo).contains(&"main".into()));

    let gone = BranchEntry {
        name: "missing".into(),
        is_remote: false,
        is_current: false,
        worktree: None,
        updated: String::new(),
        subject: String::new(),
    };
    rename_branch(repo, &gone, "new").unwrap_err();
    assert!(!names(repo).contains(&"new".into()));
}

#[test]
fn a_branch_of_another_worktree_cannot_be_renamed_or_deleted() {
    let dir = repository(&[("a", b"a\n")]);
    let repo = dir.path();
    git(repo, &["switch", "-c", "over-there"]);
    save(repo, "b.txt", "over there\n");
    git(repo, &["switch", "main"]);
    let elsewhere = tempfile::TempDir::new().unwrap();
    git(
        repo,
        &[
            "worktree",
            "add",
            elsewhere.path().to_str().unwrap(),
            "over-there",
        ],
    );
    let branch = entry(repo, "over-there");
    assert!(branch.worktree.is_some());
    rename_branch(repo, &branch, "switching").unwrap_err();
    delete_branch(repo, &branch).unwrap_err();
    assert!(names(repo).contains(&"over-there".into()));
    assert_eq!(
        git(elsewhere.path(), &["symbolic-ref", "--short", "HEAD"]),
        "over-there"
    );
}

#[test]
fn delete_removes_a_merged_branch_and_keeps_the_rest() {
    let dir = repository(&[("a", b"a\n")]);
    let repo = dir.path();
    git(repo, &["switch", "-c", "topic"]);
    save(repo, "b.txt", "topic\n");
    git(repo, &["switch", "main"]);
    git(repo, &["merge", "--ff-only", "topic"]);
    delete_branch(repo, &entry(repo, "topic")).unwrap();
    assert!(!names(repo).contains(&"topic".into()));

    git(repo, &["switch", "-c", "own"]);
    save(repo, "c.txt", "own\n");
    git(repo, &["switch", "main"]);
    delete_branch(repo, &entry(repo, "own")).unwrap_err();
    assert!(names(repo).contains(&"own".into()));

    delete_branch(repo, &entry(repo, "main")).unwrap_err();
    assert_eq!(git(repo, &["symbolic-ref", "--short", "HEAD"]), "main");
}

#[test]
fn merge_fast_forwards_and_reports_when_nothing_is_new() {
    let dir = repository(&[("a", b"a\n")]);
    let repo = dir.path();
    git(repo, &["switch", "-c", "topic"]);
    save(repo, "b.txt", "topic\n");
    git(repo, &["switch", "main"]);
    let tip = git(repo, &["rev-parse", "topic"]);

    assert_eq!(
        merge(repo, &entry(repo, "topic"), "main").unwrap(),
        Merged::FastForward
    );
    assert_eq!(git(repo, &["rev-parse", "main"]), tip);
    assert_eq!(
        merge(repo, &entry(repo, "topic"), "main").unwrap(),
        Merged::Unchanged
    );
    assert_eq!(git(repo, &["rev-list", "--count", "main"]), "2");
}

#[test]
fn merge_makes_a_commit_when_both_sides_moved() {
    let dir = repository(&[("a", b"a\n")]);
    let repo = dir.path();
    git(repo, &["switch", "-c", "topic"]);
    save(repo, "b.txt", "topic\n");
    git(repo, &["switch", "main"]);
    save(repo, "c.txt", "main\n");
    let tip = git(repo, &["rev-parse", "topic"]);

    assert_eq!(
        merge(repo, &entry(repo, "topic"), "main").unwrap(),
        Merged::Committed
    );
    assert_eq!(
        git(repo, &["rev-parse", "HEAD^2"]),
        tip,
        "the second parent should be topic"
    );
    assert!(repo.join("b.txt").exists());
    assert!(repo.join("c.txt").exists());
}

#[test]
fn merge_stops_at_conflicts_until_a_commit_finishes_it() {
    let dir = repository(&[("a", b"initial\n")]);
    let repo = dir.path();
    git(repo, &["switch", "-c", "topic"]);
    write(repo, "a", "topic\n");
    git(repo, &["commit", "-qam", "topic"]);
    git(repo, &["switch", "main"]);
    write(repo, "a", "main\n");
    git(repo, &["commit", "-qam", "main"]);
    let tip = git(repo, &["rev-parse", "topic"]);

    let Merged::Conflicts { message } = merge(repo, &entry(repo, "topic"), "main").unwrap() else {
        panic!("expected a merge conflict");
    };
    assert!(message.contains("topic"), "message: {message}");
    // Operasi yang sama tidak boleh dimulai lagi selagi menunggu commit.
    merge(repo, &entry(repo, "topic"), "main").unwrap_err();

    write(repo, "a", "merged\n");
    git(repo, &["add", "a"]);
    commit(repo, &message).unwrap();
    assert_eq!(git(repo, &["rev-parse", "HEAD^2"]), tip);
    assert_eq!(git(repo, &["status", "--porcelain"]), "");
}

#[test]
fn merge_refuses_when_the_active_branch_has_changed() {
    let dir = repository(&[("a", b"a\n")]);
    let repo = dir.path();
    git(repo, &["switch", "-c", "topic"]);
    save(repo, "b.txt", "topic\n");
    git(repo, &["switch", "main"]);
    git(repo, &["switch", "-c", "other"]);
    save(repo, "c.txt", "other\n");

    let error = merge(repo, &entry(repo, "topic"), "main")
        .unwrap_err()
        .to_string();
    assert!(error.contains("other"), "message: {error}");
    assert_eq!(git(repo, &["symbolic-ref", "--short", "HEAD"]), "other");
    assert!(!repo.join("b.txt").exists(), "nothing was merged");
}

#[test]
fn prediction_leaves_local_changes_and_index_intact_and_rejects_moving_tips() {
    let dir = repository(&[("a", b"base\n"), ("b", b"base\n")]);
    let repo = dir.path();
    git(repo, &["switch", "-c", "topic"]);
    save(repo, "a", "topic\n");
    git(repo, &["switch", "main"]);
    let source = entry(repo, "topic");
    let preview = || gitok_core::preview_merge(repo, &source, "main").unwrap();
    let clean = preview();
    assert!(!clean.has_conflicts);
    assert_eq!((clean.incoming, clean.local), (1, 0));
    assert_eq!(clean.changed, [Path::new("a")]);
    git(repo, &["branch", "-f", "topic", "main"]);
    assert!(gitok_core::merge_reviewed(repo, &source, "main", &clean.tips).is_err());
    git(repo, &["branch", "-f", "topic", &clean.tips[1]]);
    save(repo, "a", "main\n");
    assert!(gitok_core::merge_reviewed(repo, &source, "main", &clean.tips).is_err());
    write(repo, "b", "staged\n");
    git(repo, &["add", "b"]);
    write(repo, "b", "local\n");
    let state = || {
        [
            git(repo, &["rev-parse", "HEAD"]),
            git(repo, &["write-tree"]),
            git(repo, &["diff"]),
        ]
    };
    let before = state();
    let conflict = preview();
    assert!(conflict.has_conflicts);
    assert_eq!((conflict.incoming, conflict.local), (1, 1));
    assert_eq!(conflict.conflicts, [Path::new("a")]);
    assert_eq!(before, state());
    assert_eq!(std::fs::read(repo.join("a")).unwrap(), b"main\n");
    assert!(!repo.join(".git/MERGE_HEAD").exists());
}

#[test]
fn preview_distinguishes_remote_from_same_named_local_branch_and_tag() {
    let dir = repository(&[("initial", b"one")]);
    let repo = dir.path();
    git(repo, &["branch", "origin/topic"]);
    git(repo, &["tag", "origin/topic"]);
    git(repo, &["switch", "-c", "incoming"]);
    save(repo, "from remote.txt", "two\n");
    let tip = git(repo, &["rev-parse", "HEAD"]);
    git(repo, &["update-ref", "refs/remotes/origin/topic", &tip]);
    git(repo, &["switch", "main"]);
    save(repo, "local.txt", "local\n");
    let source = branches(repo)
        .unwrap()
        .into_iter()
        .find(|b| b.is_remote && b.name == "origin/topic")
        .unwrap();
    let preview = gitok_core::preview_merge(repo, &source, "main").unwrap();
    assert_eq!(preview.tips[1], tip);
    assert_eq!(preview.changed, [Path::new("from remote.txt")]);
    assert!(!preview.has_conflicts);
    assert_eq!(
        gitok_core::merge_reviewed(repo, &source, "main", &preview.tips).unwrap(),
        Merged::Committed
    );
    assert_eq!(git(repo, &["rev-parse", "HEAD^2"]), tip);
    let done = gitok_core::preview_merge(repo, &source, "main").unwrap();
    assert_eq!(done.incoming, 0);
    assert!(done.changed.is_empty());
}

#[test]
fn issue_branch_uses_the_selected_base_without_overwrite_or_tracking() {
    let dir = repository(&[("a", b"old")]);
    let repo = dir.path();
    git(repo, &["branch", "base"]);
    let base = entry(repo, "base");
    save(repo, "a", "new");
    let main = git(repo, &["rev-parse", "HEAD"]);
    for invalid in ["--force", "@{-1}", "bad..name", "main"] {
        assert!(gitok_core::create_branch_from(repo, invalid, &base).is_err());
    }
    write(repo, "a", "unsaved");
    assert!(gitok_core::create_branch_from(repo, "feat/1-login", &base).is_err());
    assert_eq!(git(repo, &["rev-parse", "HEAD"]), main);
    assert!(!names(repo).contains(&"feat/1-login".to_owned()));
    assert_eq!(std::fs::read(repo.join("a")).unwrap(), b"unsaved");
    git(repo, &["restore", "a"]);
    gitok_core::create_branch_from(repo, "feat/1-login", &base).unwrap();
    assert_eq!(
        git(repo, &["rev-parse", "HEAD"]),
        git(repo, &["rev-parse", "base"])
    );
    assert!(status(repo).branch.upstream.is_none());
    git(repo, &["branch", "-d", "base"]);
    assert!(gitok_core::create_branch_from(repo, "feat/2", &base).is_err());
}

#[test]
fn cleanup_skips_protected_and_busy_branches_and_rechecks_before_deleting() {
    use gitok_core::Cleanup;
    let dir = repository(&[("a", b"base")]);
    let repo = dir.path();
    for name in ["merged", "other", "busy", "release/one", "develop", "stale"] {
        git(repo, &["branch", name]);
    }
    git(repo, &["config", "gitok.protectedBranch", "release/*"]);
    let tree = repo.join("linked");
    git(repo, &["worktree", "add", tree.to_str().unwrap(), "busy"]);
    git(
        repo,
        &["remote", "add", "origin", "https://example.invalid/app.git"],
    );
    git(repo, &["update-ref", "refs/remotes/origin/merged", "HEAD"]);
    git(repo, &["switch", "stale"]);
    save(repo, "b", "unique");
    git(repo, &["config", "branch.stale.remote", "origin"]);
    git(repo, &["config", "branch.stale.merge", "refs/heads/stale"]);
    git(repo, &["switch", "main"]);
    let review = Cleanup::read(repo).unwrap();
    assert_eq!(review.candidates.len(), 3);
    let item = |name: &str| {
        review
            .candidates
            .iter()
            .find(|b| b.branch.name == name)
            .unwrap()
    };
    assert!(item("stale").gone && !item("stale").merged);
    assert_eq!(item("stale").pending.len(), 1);
    assert!(item("stale").delete(repo).is_err());
    git(repo, &["branch", "-f", "other", "stale"]);
    assert!(item("other").delete(repo).is_err());
    item("merged").delete(repo).unwrap();
    assert!(!names(repo).contains(&"merged".into()));
    assert_eq!(
        git(repo, &["rev-parse", "refs/remotes/origin/merged"]),
        git(repo, &["rev-parse", "HEAD"])
    );
}

#[test]
fn issue_branch_never_overwrites_an_ignored_local_file() {
    let dir = repository(&[("base", b"old")]);
    let repo = dir.path();
    git(repo, &["switch", "-c", "start"]);
    save(repo, "local.txt", "tracked");
    git(repo, &["switch", "main"]);
    save(repo, ".gitignore", "local.txt\n");
    write(repo, "local.txt", "private");
    let base = entry(repo, "start");
    assert!(gitok_core::create_branch_from(repo, "feat/123", &base).is_err());
    assert_eq!(std::fs::read(repo.join("local.txt")).unwrap(), b"private");
    assert!(!names(repo).contains(&"feat/123".to_owned()));
}

#[test]
fn workspace_branch_review_retries_only_the_unfinished_repo() {
    use gitok_core::{BranchIntent::*, BranchPlan};
    let a = repository(&[("a", b"base")]);
    let b = repository(&[("a", b"base")]);
    let root_a = gitok_core::repository_root(a.path()).unwrap();
    let root_b = gitok_core::repository_root(b.path()).unwrap();
    let first = BranchPlan::review(&root_a, "topic", Create).unwrap();
    let second = BranchPlan::review(&root_b, "topic", Create).unwrap();
    write(&root_b, "a", "changed after review");
    first.run().unwrap();
    assert!(second.run().is_err());
    assert!(
        BranchPlan::review(&root_a, "topic", Switch)
            .unwrap()
            .already_current()
    );
    assert!(!names(&root_b).contains(&"topic".to_owned()));
    BranchPlan::review(&root_b, "topic", Create)
        .unwrap()
        .run()
        .unwrap();
    assert_eq!(
        std::fs::read(root_b.join("a")).unwrap(),
        b"changed after review"
    );
    assert_eq!(git(&root_a, &["branch", "--show-current"]), "topic");
    assert_eq!(git(&root_b, &["branch", "--show-current"]), "topic");
}

#[test]
fn workspace_switch_blocks_busy_and_overwriting_destinations() {
    use gitok_core::{BranchIntent::Switch, BranchPlan};
    let dir = repository(&[("a", b"base")]);
    let root = gitok_core::repository_root(dir.path()).unwrap();
    let repo = root.as_path();
    git(repo, &["branch", "old"]);
    git(repo, &["worktree", "add", "-b", "busy", "other"]);
    assert!(
        BranchPlan::review(repo, "main", Switch)
            .unwrap()
            .already_current()
    );
    assert!(
        BranchPlan::review(repo, "busy", Switch)
            .unwrap_err()
            .to_string()
            .contains("worktree")
    );
    save(repo, "a", "changed");
    write(repo, "a", "private");
    assert!(BranchPlan::review(repo, "old", Switch).is_err());
    assert!(BranchPlan::review(repo, "missing", Switch).is_err());
    assert_eq!(git(repo, &["branch", "--show-current"]), "main");
}

#[test]
fn workspace_activation_rechecks_ignored_files_and_repository_identity() {
    use gitok_core::{BranchIntent::Switch, BranchPlan};
    let dir = repository(&[(".gitignore", b"private.txt\n")]);
    let root = gitok_core::repository_root(dir.path()).unwrap();
    let repo = root.as_path();
    git(repo, &["switch", "-c", "task"]);
    write(repo, "private.txt", "from task");
    git(repo, &["add", "-f", "private.txt"]);
    git(repo, &["commit", "-m", "Track file"]);
    git(repo, &["switch", "main"]);
    let plan = BranchPlan::review(repo, "task", Switch).unwrap();
    write(repo, "private.txt", "private");
    assert!(plan.run().is_err());
    assert!(BranchPlan::review(repo, "task", Switch).is_err());
    assert_eq!(std::fs::read(repo.join("private.txt")).unwrap(), b"private");
    git(repo, &["branch", "alternative"]);
    let plan = BranchPlan::review(repo, "alternative", Switch).unwrap();
    let old = repo.join(".git");
    let saved = repo.join("previous");
    std::fs::rename(&old, &saved).unwrap();
    std::fs::create_dir(&old).unwrap();
    for entry in std::fs::read_dir(saved).unwrap() {
        let entry = entry.unwrap();
        std::fs::rename(entry.path(), old.join(entry.file_name())).unwrap();
    }
    std::fs::remove_dir(repo.join("previous")).unwrap();
    assert!(plan.run().unwrap_err().to_string().contains("replaced"));
    assert_eq!(git(repo, &["branch", "--show-current"]), "main");
    assert!(BranchPlan::review(repo, "alternative", Switch).is_ok());
}

#[test]
fn local_branch_rules_are_exact_or_prefix_only_and_scoped_to_the_repository() {
    use gitok_core::{RepoStatus, set_branch_protection as set};
    let dir = repository(&[("file", b"content")]);
    let repo = dir.path();
    let rules = || RepoStatus::read_at_root(repo).unwrap().branch.push_config;
    assert!(!rules().protects("main"));
    for invalid in [
        "", "a*b", "refs/**", "--unset", "topic..x", "bad rule", "HEAD",
    ] {
        assert!(set(repo, invalid, true).is_err(), "{invalid}");
    }
    for value in ["main", "release/*", "v1.0", "v1x0", "main"] {
        set(repo, value, true).unwrap();
    }
    assert_eq!(rules().protection_rules().len(), 4);
    assert!(rules().protects("main"));
    assert!(!rules().protects("mainline"));
    assert!(!rules().protects("Release/v1"));
    assert!(rules().protects("release/team/v1"));
    set(repo, "v1.0", false).unwrap();
    assert!(rules().protects("v1x0"));
    assert!(!rules().protects("v1.0"));
    git(
        repo,
        &[
            "remote",
            "add",
            "origin",
            "https://example.invalid/org/repo",
        ],
    );
    assert!(rules().protects("release/1"));
    set(repo, "release/*", false).unwrap();
    assert!(!rules().protects("release/1"));
    assert!(rules().protects("main"));
    assert_eq!(git(repo, &["branch", "--show-current"]), "main");
}
