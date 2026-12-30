//! UX-19.21. Reproduksi dan pemulihan memakai repo serta konfigurasi sementara.
mod common;

use common::{Remotes, fetch, git, real, repository, status};
use gitok_core::{Area, Diff, Workspace, diff, stage, unstage};
use std::{fs, path::Path, process::Command};

#[test]
fn ownership_rejection_is_recovered_only_for_the_verified_directory() {
    // Variabel simulasi Git hanya berlaku pada proses anak tes ini.
    const CHILD: &str = "GITOK_TEST_OWNERSHIP_REPO";
    if let Some(path) = std::env::var_os(CHILD) {
        let repo = Path::new(&path);
        if std::env::var_os("GITOK_TEST_TRUSTED").is_some() {
            assert!(status(repo).unstaged.is_empty());
        } else {
            let error = Workspace::open(repo).expect_err("Git must refuse ownership");
            assert!(error.to_string().contains("dubious ownership"), "{error}");
        }
        return;
    }

    let temp = repository(&[("file", b"base\n")]);
    let repo = real(temp.path());
    let before = git(&repo, &["config", "--local", "--list"]);
    let config = tempfile::tempdir().unwrap();
    let global = config.path().join("gitconfig");
    fs::write(&global, "").unwrap();
    for trusted in [false, true] {
        let mut child = Command::new(std::env::current_exe().unwrap());
        if trusted {
            let path = git(&repo, &["rev-parse", "--show-toplevel"]);
            git(
                &repo,
                &[
                    "config",
                    "--file",
                    global.to_str().unwrap(),
                    "--add",
                    "safe.directory",
                    &path,
                ],
            );
            child.env("GITOK_TEST_TRUSTED", "1");
        }
        let output = child
            .args([
                "--exact",
                "ownership_rejection_is_recovered_only_for_the_verified_directory",
            ])
            .env(CHILD, &repo)
            .env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", &global)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
    assert_eq!(git(&repo, &["config", "--local", "--list"]), before);
}

#[test]
fn fetch_ref_collision_can_be_pruned_after_confirming_the_obsolete_name() {
    let store = Remotes::new(&["team"]);
    let (other, repo) = store.pair("team");
    let remote = store.path().join("team.git");
    git(&other, &["push", "origin", "HEAD:refs/heads/topic"]);
    fetch(&repo).unwrap();
    let tip = git(&repo, &["rev-parse", "origin/topic"]);
    git(&remote, &["update-ref", "-d", "refs/heads/topic", &tip]);
    git(&remote, &["update-ref", "refs/heads/topic/new", &tip]);
    git(&repo, &["config", "fetch.prune", "false"]);
    fs::write(repo.join("draft"), "keep").unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let error = fetch(&repo).unwrap_err().to_string();
    assert!(
        error.contains("topic") || error.contains("prune") || error.contains("refs"),
        "{error}"
    );
    assert!(git(&repo, &["for-each-ref", "refs/remotes/origin/topic/new"]).is_empty());
    assert_eq!(git(&repo, &["rev-parse", "origin/topic"]), tip);
    assert_eq!(
        git(
            &repo,
            &["ls-remote", "--heads", "origin", "refs/heads/topic"]
        ),
        ""
    );
    assert!(git(&repo, &["remote", "prune", "--dry-run", "origin"]).contains("origin/topic"));
    git(&repo, &["remote", "prune", "origin"]);
    fetch(&repo).unwrap();
    assert_eq!(git(&repo, &["rev-parse", "origin/topic/new"]), tip);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(fs::read(repo.join("draft")).unwrap(), b"keep");
}

#[test]
fn a_missing_blob_blocks_diff_until_the_verified_object_is_restored() {
    let temp = repository(&[("file", b"base\n")]);
    let repo = temp.path();
    fs::write(repo.join("file"), "draft\n").unwrap();
    let change = status(repo).unstaged.remove(0);
    let oid = git(repo, &["rev-parse", "HEAD:file"]);
    let object = repo.join(".git/objects").join(&oid[..2]).join(&oid[2..]);
    let backup = repo.join(".git/saved-object");
    fs::rename(&object, &backup).unwrap();
    assert!(diff(repo, Area::Unstaged, &change).is_err());
    assert!(!object.exists());
    fs::rename(&backup, &object).unwrap();
    git(repo, &["fsck", "--full"]);
    assert!(
        matches!(diff(repo, Area::Unstaged, &change), Ok(Diff::Patch(p)) if p.contains("+draft"))
    );
    assert_eq!(git(repo, &["rev-parse", ":file"]), oid);
    assert_eq!(fs::read(repo.join("file")).unwrap(), b"draft\n");
}

#[test]
fn mode_only_changes_can_be_reviewed_and_unstaged_without_changing_contents() {
    let temp = repository(&[("tool", b"run\n")]);
    let repo = temp.path();
    git(repo, &["config", "core.filemode", "false"]);
    git(repo, &["update-index", "--chmod=+x", "tool"]);
    let changes = status(repo).staged;
    assert_eq!(changes.len(), 1);
    assert!(
        matches!(diff(repo, Area::Staged, &changes[0]), Ok(Diff::Patch(p))
        if p.contains("old mode 100644") && p.contains("new mode 100755"))
    );
    unstage(repo, &changes).unwrap();
    assert!(status(repo).staged.is_empty());
    assert!(git(repo, &["ls-files", "--stage", "tool"]).starts_with("100644 "));
    assert_eq!(fs::read(repo.join("tool")).unwrap(), b"run\n");
}

#[test]
fn hidden_edits_reappear_after_clearing_only_the_relevant_index_flag() {
    for (flag, clear, marker) in [
        ("--assume-unchanged", "--no-assume-unchanged", "h "),
        ("--skip-worktree", "--no-skip-worktree", "S "),
    ] {
        let temp = repository(&[("file", b"base\n"), ("other", b"other\n")]);
        let repo = temp.path();
        git(repo, &["update-index", flag, "file", "other"]);
        fs::write(repo.join("file"), "local draft\n").unwrap();
        assert!(status(repo).unstaged.is_empty());
        assert!(git(repo, &["ls-files", "-v", "file"]).starts_with(marker));
        git(repo, &["update-index", clear, "file"]);
        let changes = status(repo).unstaged;
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].path, Path::new("file"));
        assert!(git(repo, &["ls-files", "-v", "other"]).starts_with(marker));
        stage(repo, &changes).unwrap();
        assert_eq!(git(repo, &["show", ":file"]), "local draft");
        assert_eq!(fs::read(repo.join("file")).unwrap(), b"local draft\n");
    }
}
