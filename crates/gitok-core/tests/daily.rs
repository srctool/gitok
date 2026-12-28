mod common;
use common::{git, repository, write};
use gitok_core::daily_summary;

#[test]
fn only_my_commits_today_and_counts_of_open_changes() {
    let dir = repository(&[("a", b"initial")]);
    let path = gitok_core::repository_root(dir.path()).unwrap();
    git(&path, &["commit", "--allow-empty", "-qm", "My update"]);
    git(
        &path,
        &[
            "commit",
            "--allow-empty",
            "-qm",
            "Other author",
            "--author",
            "Other <other@example.invalid>",
        ],
    );
    write(&path, "a", "staged content");
    git(&path, &["add", "a"]);
    write(&path, "a", "private edit");
    write(&path, ".env", "SECRET");
    let before = git(&path, &["write-tree"]);
    let draft = daily_summary(std::slice::from_ref(&path)).unwrap();
    assert!(
        draft.contains("My update") && draft.contains("2 changed files"),
        "{draft}"
    );
    for hidden in [
        "Other author",
        "private edit",
        "staged content",
        ".env",
        "SECRET",
        "@example",
    ] {
        assert!(!draft.contains(hidden), "{draft}");
    }
    assert_eq!(before, git(&path, &["write-tree"]));
    assert!(daily_summary(&[]).is_err());
}

#[test]
fn selected_repositories_exclude_old_commits_and_keep_local_changes_separate() {
    let first = repository(&[("a", b"initial")]);
    let second = repository(&[("b", b"initial")]);
    let a = gitok_core::repository_root(first.path()).unwrap();
    let b = gitok_core::repository_root(second.path()).unwrap();
    let old = std::process::Command::new("git")
        .current_dir(&a)
        .env("GIT_COMMITTER_DATE", "2001-01-01T12:00:00Z")
        .args(["commit", "--allow-empty", "-qm", "Old work"])
        .status()
        .unwrap();
    assert!(old.success());
    git(&a, &["commit", "--allow-empty", "-qm", "First update"]);
    git(&b, &["commit", "--allow-empty", "-qm", "Second update"]);
    write(&b, "b", "pending");
    let draft = daily_summary(&[a, b]).unwrap();
    let (done, open) = draft.split_once("## Local changes").unwrap();
    assert!(done.contains("First update") && done.contains("Second update"));
    assert!(!draft.contains("Old work"));
    assert!(!done.contains("changed file"));
    assert!(open.contains("1 changed file") && !open.contains("Second update"));
}
