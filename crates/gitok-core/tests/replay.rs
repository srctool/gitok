mod common;
use common::{git, repository, save, write};
use gitok_core::{Conflict, Operation::*, Replay};
use std::path::Path;

fn head(repo: &Path) -> String {
    git(repo, &["rev-parse", "HEAD"])
}

#[test]
fn cherry_pick_and_revert_only_apply_to_the_reviewed_branch() {
    let dir = repository(&[("a", b"base")]);
    let repo = dir.path();
    git(repo, &["switch", "-qc", "topic"]);
    save(repo, "b", "from topic");
    let topic = head(repo);
    git(repo, &["switch", "-q", "main"]);
    let plan = Replay::read(repo, CherryPick, Some(&topic)).unwrap();
    git(repo, &["switch", "-qc", "unrelated"]);
    assert!(plan.run(repo, &[]).is_err());
    git(repo, &["switch", "-q", "main"]);
    plan.run(repo, &[]).unwrap();
    assert_eq!(git(repo, &["show", "HEAD:b"]), "from topic");
    let revert = Replay::read(repo, Revert, Some(&head(repo))).unwrap();
    write(repo, "a", "outside");
    assert!(revert.run(repo, &[]).is_err());
    write(repo, "a", "base");
    revert.run(repo, &[]).unwrap();
    assert!(!repo.join("b").exists());
}

#[test]
fn rebase_rechecks_publication_and_limits_the_sequence_to_reviewed_commits() {
    let dir = repository(&[("a", b"base")]);
    let repo = dir.path();
    save(repo, "b", "two");
    let start = head(repo);
    save(repo, "c", "three");
    save(repo, "d", "four");
    let plan = Replay::read(repo, Rebase, Some(&start)).unwrap();
    assert_eq!(plan.commits().len(), 3);
    assert!(!plan.published());
    assert!(plan.run(repo, &[1, 1]).is_err());
    assert!(plan.run(repo, &[9]).is_err());
    git(repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    assert!(plan.run(repo, &[2, 0]).is_err());
    let plan = Replay::read(repo, Rebase, Some(&start)).unwrap();
    assert!(plan.published());
    plan.run(repo, &[2, 0]).unwrap();
    assert_eq!(
        git(repo, &["log", "--format=%s"]),
        "b: two\nd: four\ninitial"
    );
    assert!(!repo.join("c").exists());
}

#[test]
fn a_conflicting_pick_can_be_aborted_or_resolved_and_continued() {
    let dir = repository(&[("a", b"base\n")]);
    let repo = dir.path();
    git(repo, &["switch", "-qc", "topic"]);
    save(repo, "a", "from topic\n");
    let topic = head(repo);
    git(repo, &["switch", "-q", "main"]);
    save(repo, "a", "main\n");
    let original = head(repo);
    for action in [Abort, Continue] {
        let plan = Replay::read(repo, CherryPick, Some(&topic)).unwrap();
        assert!(plan.run(repo, &[]).is_err());
        assert!(Replay::read(repo, Continue, None).is_err());
        if action == Continue {
            let stale = Replay::read(repo, Abort, None).unwrap();
            let item = Conflict::read(repo, Path::new("a")).unwrap();
            item.resolve(repo, "merged\n").unwrap();
            assert!(stale.run(repo, &[]).is_err());
        }
        Replay::read(repo, action, None)
            .unwrap()
            .run(repo, &[])
            .unwrap();
        assert_eq!(head(repo) == original, action == Abort);
        assert_eq!(git(repo, &["status", "--porcelain"]), "");
    }
}

#[test]
fn rebase_can_be_aborted_without_losing_the_original_tip() {
    let dir = repository(&[("a", b"base\n")]);
    let repo = dir.path();
    save(repo, "a", "second\n");
    let start = head(repo);
    save(repo, "a", "third\n");
    let tip = head(repo);
    let plan = Replay::read(repo, Rebase, Some(&start)).unwrap();
    assert!(plan.run(repo, &[1, 0]).is_err());
    write(repo, "untracked", "keep me");
    assert!(Replay::read(repo, Abort, None).is_err());
    assert_eq!(std::fs::read(repo.join("untracked")).unwrap(), b"keep me");
    std::fs::remove_file(repo.join("untracked")).unwrap();
    Replay::read(repo, Abort, None)
        .unwrap()
        .run(repo, &[])
        .unwrap();
    assert_eq!(head(repo), tip);
    assert_eq!(git(repo, &["status", "--porcelain"]), "");
}

#[test]
fn conflicting_revert_can_be_aborted_then_retried_and_continued() {
    let dir = repository(&[("a", b"base\n")]);
    let repo = dir.path();
    save(repo, "a", "second\n");
    let target = head(repo);
    save(repo, "a", "third\n");
    let original = head(repo);
    for action in [Abort, Continue] {
        let plan = Replay::read(repo, Revert, Some(&target)).unwrap();
        assert!(plan.run(repo, &[]).is_err());
        assert!(Replay::read(repo, Continue, None).is_err());
        if action == Continue {
            Conflict::read(repo, Path::new("a"))
                .unwrap()
                .resolve(repo, "resolved\n")
                .unwrap();
        }
        Replay::read(repo, action, None)
            .unwrap()
            .run(repo, &[])
            .unwrap();
        assert_eq!(head(repo) == original, action == Abort);
        assert_eq!(git(repo, &["status", "--porcelain"]), "");
    }
    assert_eq!(git(repo, &["show", "HEAD:a"]), "resolved");
}

#[test]
fn rebase_continues_after_the_remaining_commit_is_resolved() {
    let dir = repository(&[("a", b"base\n")]);
    let repo = dir.path();
    save(repo, "a", "second\n");
    let start = head(repo);
    save(repo, "a", "third\n");
    let plan = Replay::read(repo, Rebase, Some(&start)).unwrap();
    assert!(plan.run(repo, &[1]).is_err());
    assert!(Replay::read(repo, Continue, None).is_err());
    Conflict::read(repo, Path::new("a"))
        .unwrap()
        .resolve(repo, "resolved\n")
        .unwrap();
    Replay::read(repo, Continue, None)
        .unwrap()
        .run(repo, &[])
        .unwrap();
    assert_eq!(git(repo, &["branch", "--show-current"]), "main");
    assert_eq!(git(repo, &["show", "HEAD:a"]), "resolved");
    assert_eq!(git(repo, &["rev-list", "--count", "HEAD"]), "2");
}
