mod common;
use common::{git, hook, repository, write};
use gitok_core::{Cancel, CommitPlan};
use std::fs;

#[test]
fn only_selected_staged_versions_are_committed() {
    let dir = repository(&[("a.txt", b"old"), ("docs/a.md", b"old")]);
    let repo = dir.path();
    write(repo, "a.txt", "staged");
    write(repo, "docs/a.md", "staged docs");
    git(repo, &["add", "-A"]);
    write(repo, "a.txt", "newer");
    write(repo, "other", "private");
    let index = fs::read(repo.join(".git/index")).unwrap();
    let plan = CommitPlan::new(repo).unwrap();
    let mut groups = plan.groups();
    assert_eq!(groups.len(), 2);
    groups[0].message = "My title".into();
    let done = plan.commit(repo, &groups[..1], &Cancel::default()).unwrap();
    assert_eq!(done.len(), 1);
    assert_eq!(git(repo, &["show", "HEAD:a.txt"]), "staged");
    assert_eq!(git(repo, &["show", "HEAD:docs/a.md"]), "old");
    assert_eq!(git(repo, &["log", "-1", "--format=%s"]), "My title");
    assert_eq!(fs::read(repo.join(".git/index")).unwrap(), index);
    assert_eq!(fs::read(repo.join("a.txt")).unwrap(), b"newer");
    assert_eq!(fs::read(repo.join("other")).unwrap(), b"private");
    assert_eq!(git(repo, &["diff", "--cached", "--name-only"]), "docs/a.md");
}

#[test]
fn failure_shows_the_completed_hash_and_remaining_file() {
    let dir = repository(&[("old", b"move"), ("docs/a.md", b"old")]);
    let repo = dir.path();
    git(repo, &["mv", "old", "renamed"]);
    git(repo, &["rm", "-q", "docs/a.md"]);
    let plan = CommitPlan::new(repo).unwrap();
    let groups = plan.groups();
    hook(
        &repo.join(".git/hooks/pre-commit"),
        "if git diff --cached --name-only | grep -q docs; then exit 1; fi",
    );
    let error = plan
        .commit(repo, &groups, &Cancel::default())
        .unwrap_err()
        .to_string();
    let oid = git(repo, &["rev-parse", "HEAD"]);
    assert!(
        error.contains(&oid[..7]) && error.contains("docs/a.md"),
        "{error}"
    );
    assert_eq!(git(repo, &["show", "HEAD:renamed"]), "move");
    assert_eq!(git(repo, &["diff", "--cached", "--name-only"]), "docs/a.md");
    assert!(plan.commit(repo, &groups, &Cancel::default()).is_err());
    assert_eq!(git(repo, &["rev-parse", "HEAD"]), oid);
}

#[test]
fn invalid_or_stale_groups_never_start() {
    let dir = repository(&[("a", b"old")]);
    let repo = dir.path();
    let oid = git(repo, &["rev-parse", "HEAD"]);
    write(repo, "a", "new");
    git(repo, &["add", "a"]);
    let plan = CommitPlan::new(repo).unwrap();
    let mut groups = plan.groups();
    groups.push(groups[0].clone());
    assert!(plan.commit(repo, &groups, &Cancel::default()).is_err());
    groups.pop();
    let cancel = Cancel::default();
    cancel.request();
    assert!(plan.commit(repo, &groups, &cancel).is_err());
    write(repo, "a", "newest");
    git(repo, &["add", "a"]);
    assert!(plan.commit(repo, &groups, &Cancel::default()).is_err());
    assert_eq!(git(repo, &["rev-parse", "HEAD"]), oid);
}

#[test]
fn a_new_repository_can_start_with_multiple_commits() {
    let dir = tempfile::TempDir::new().unwrap();
    let repo = dir.path();
    git(repo, &["init", "-qb", "main"]);
    common::configure(repo);
    write(repo, "src/main.rs", "fn main() {}");
    write(repo, "README.md", "Hello");
    git(repo, &["add", "-A"]);
    let plan = CommitPlan::new(repo).unwrap();
    let groups = plan.groups();
    let commits = plan.commit(repo, &groups, &Cancel::default()).unwrap();
    assert_eq!(commits.len(), 2);
    assert_eq!(git(repo, &["status", "--porcelain"]), "");
    assert_eq!(git(repo, &["rev-parse", "HEAD^"]), commits[0]);
}

#[test]
fn stop_between_groups_leaves_the_next_change_staged() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let dir = repository(&[("base", b"first")]);
    let repo = dir.path();
    write(repo, "a.txt", "one");
    write(repo, "docs/b.md", "two");
    git(repo, &["add", "-A"]);
    let plan = CommitPlan::new(repo).unwrap();
    let cancel = Cancel::default();
    hook(
        &repo.join(".git/hooks/post-commit"),
        "touch .git/paused\nfor i in 1 2 3 4 5 6 7 8 9 10; do test -e .git/resume && break; sleep 1; done",
    );
    thread::scope(|scope| {
        let job = scope.spawn(|| plan.commit(repo, &plan.groups(), &cancel));
        let start = Instant::now();
        while !repo.join(".git/paused").exists() && start.elapsed() < Duration::from_secs(10) {
            thread::sleep(Duration::from_millis(25));
        }
        cancel.request();
        write(repo, ".git/resume", "");
        let problem = job.join().unwrap().unwrap_err().to_string();
        let hash = git(repo, &["rev-parse", "HEAD"]);
        assert!(
            problem.contains(&hash[..7]) && problem.contains("docs/b.md"),
            "{problem}"
        );
        assert_eq!(git(repo, &["diff", "--cached", "--name-only"]), "docs/b.md");
    });
}

#[test]
fn a_changelist_requires_the_reviewed_branch_and_every_selected_path() {
    let dir = repository(&[("a", b"old"), ("b", b"old"), ("outside", b"old")]);
    let repo = dir.path();
    for file in ["a", "b", "outside"] {
        write(repo, file, "staged");
    }
    git(repo, &["add", "-A"]);
    let branch = common::status(repo).branch;
    let paths = ["a".into(), "b".into()].into_iter().collect();
    let plan = CommitPlan::new(repo).unwrap();
    let group = plan.group_for(&branch, &paths).unwrap();
    assert_eq!(group.files.len(), 2);
    git(repo, &["switch", "-qc", "side"]);
    let other = CommitPlan::new(repo).unwrap();
    assert!(other.group_for(&branch, &paths).is_err());
    git(repo, &["switch", "-q", "main"]);
    git(repo, &["reset", "-q", "--", "b"]);
    let changed = CommitPlan::new(repo).unwrap();
    assert!(changed.group_for(&branch, &paths).is_err());
    assert!(plan.commit(repo, &[group], &Cancel::default()).is_err());
    assert_eq!(
        git(repo, &["diff", "--cached", "--name-only"])
            .lines()
            .collect::<Vec<_>>(),
        ["a", "outside"]
    );
    assert_eq!(common::status(repo).branch.oid, branch.oid);
}
