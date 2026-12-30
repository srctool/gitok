mod common;
use common::{git, repository, write};
use gitok_core::{IgnoreAction, IgnorePlan, IgnoreScope::*, IgnoreTarget::*};
use std::{fs, path::Path};

#[test]
fn team_rules_escape_literal_names_and_preserve_previous_lines() {
    let dir = repository(&[(".gitignore", b"old\r\nlast")]);
    let repo = dir.path();
    write(repo, "[ab] data.log", "private");
    write(repo, "a data.log", "other");
    let name = "[ab] data.log";
    let plan = IgnorePlan::review(repo, Path::new(name), Team, File).unwrap();
    assert_eq!(plan.pattern(), r"/\[ab\]\ data.log");
    assert_eq!(plan.action(), IgnoreAction::Ignore);
    assert!(!git(repo, &["status", "--short"]).is_empty());
    plan.apply(repo).unwrap();
    assert_eq!(
        fs::read_to_string(repo.join(".gitignore")).unwrap(),
        format!("old\r\nlast\r\n{}\r\n", plan.pattern())
    );
    assert!(git(repo, &["check-ignore", "-v", name]).contains(".gitignore:3:"));
    assert!(git(repo, &["status", "--short"]).contains("a data.log"));
}

#[test]
fn local_folder_and_extension_preview_never_unstage_siblings() {
    let dir = repository(&[("readme", b"tracked")]);
    let repo = dir.path();
    for name in ["a/x.log", "a/y.txt", "b/z.log", "a/tracked.log"] {
        write(repo, name, "x");
    }
    git(repo, &["add", "a/tracked.log", "a/x.log"]);
    let path = Path::new("a/x.log");
    let plan = IgnorePlan::review(repo, path, Local, Folder).unwrap();
    assert_eq!(plan.affected(), ["a/x.log", "a/y.txt"]);
    let ext = IgnorePlan::review(repo, path, Local, Extension).unwrap();
    assert_eq!(ext.affected(), ["a/x.log", "b/z.log"]);
    assert_eq!(ext.action(), IgnoreAction::Unstage);
    ext.apply(repo).unwrap();
    assert!(git(repo, &["check-ignore", "-v", "a/x.log"]).contains("exclude"));
    assert_eq!(
        git(repo, &["diff", "--cached", "--name-only"]),
        "a/tracked.log"
    );
    assert!(!repo.join(".gitignore").exists());
    assert_eq!(fs::read(repo.join(path)).unwrap(), b"x");
}

#[test]
fn stopping_tracking_keeps_file_and_prevents_later_stage_all() {
    let dir = repository(&[("a.txt", b"old"), ("b", b"before")]);
    let repo = dir.path();
    write(repo, "a.txt", "disk");
    write(repo, "b", "else");
    let path = Path::new("a.txt");
    let plan = IgnorePlan::review(repo, path, Team, File).unwrap();
    assert_eq!(plan.action(), IgnoreAction::StopTracking);
    plan.apply(repo).unwrap();
    assert_eq!(fs::read(repo.join(path)).unwrap(), b"disk");
    assert_eq!(git(repo, &["ls-files", "--", "a.txt"]), "");
    assert!(git(repo, &["check-ignore", "-v", "a.txt"]).contains("/a.txt"));
    assert_eq!(
        git(repo, &["diff", "--cached", "--name-status"]),
        "D\ta.txt"
    );
    git(repo, &["add", ".gitignore"]);
    git(repo, &["commit", "-m", "stop tracking"]);
    write(repo, "a.txt", "private");
    git(repo, &["add", "-A"]);
    assert_eq!(git(repo, &["diff", "--cached", "--name-only"]), "b");
    assert!(!git(repo, &["status", "--short"]).contains("a.txt"));
}

#[test]
fn unique_index_or_stale_rule_blocks_application() {
    let dir = repository(&[("file", b"base")]);
    let repo = dir.path();
    write(repo, "file", "index");
    git(repo, &["add", "file"]);
    let review = || IgnorePlan::review(repo, Path::new("file"), Team, File);
    let approved = review().unwrap();
    write(repo, "file", "worktree");
    assert!(review().is_err());
    assert!(approved.apply(repo).is_err());
    assert_eq!(git(repo, &["show", ":file"]), "index");
    assert!(!repo.join(".gitignore").exists());
    write(repo, "file", "index");
    let approved = review().unwrap();
    write(repo, ".gitignore", "external");
    assert!(approved.apply(repo).is_err());
    assert_eq!(fs::read(repo.join(".gitignore")).unwrap(), b"external");
}

#[test]
fn a_nested_negation_keeps_the_index_and_rolls_back_the_rule() {
    let dir = repository(&[("sub/a", b"base"), ("sub/.gitignore", b"!a\n")]);
    let repo = dir.path();
    write(repo, "sub/a", "edit");
    let plan = IgnorePlan::review(repo, Path::new("sub/a"), Team, File).unwrap();
    assert!(plan.apply(repo).is_err());
    assert!(!repo.join(".gitignore").exists());
    assert_eq!(git(repo, &["ls-files", "sub/a"]), "sub/a");
}

#[test]
fn an_unborn_index_with_a_unique_version_is_never_dropped() {
    let dir = tempfile::TempDir::new().unwrap();
    git(dir.path(), &["init", "-qb", "main"]);
    let root = gitok_core::repository_root(dir.path()).unwrap();
    write(&root, "draft", "unique");
    git(&root, &["add", "draft"]);
    write(&root, "draft", "newer");
    assert!(IgnorePlan::review(&root, Path::new("draft"), Team, File).is_err());
    assert_eq!(git(&root, &["show", ":draft"]), "unique");
    assert_eq!(fs::read(root.join("draft")).unwrap(), b"newer");
    assert!(!root.join(".gitignore").exists());
}

#[cfg(unix)]
#[test]
fn refuses_a_rule_file_redirected_after_preview() {
    let dir = repository(&[("base", b"before")]);
    let repo = dir.path();
    write(repo, "base", "edit");
    let plan = IgnorePlan::review(repo, Path::new("base"), Team, File).unwrap();
    let other = tempfile::NamedTempFile::new().unwrap();
    std::os::unix::fs::symlink(other.path(), repo.join(".gitignore")).unwrap();
    assert!(plan.apply(repo).is_err());
    assert_eq!(fs::read(other.path()).unwrap(), b"");
    assert_eq!(git(repo, &["ls-files", "base"]), "base");
}
