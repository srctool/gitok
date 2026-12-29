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

#[test]
fn reword_fixup_and_squash_preserve_the_reviewed_messages() {
    use gitok_core::RebaseAction::*;
    let dir = repository(&[("a", b"base")]);
    let repo = dir.path();
    save(repo, "b", "first");
    let start = head(repo);
    save(repo, "c", "second");
    save(repo, "d", "third");
    save(repo, "e", "last");
    let plan = Replay::read(repo, Rebase, Some(&start)).unwrap();
    let actions = [
        Reword("New title\n\nKeep $PATH and 'quotes'".into()),
        Fixup,
        Squash,
        Reword("Last".into()),
    ];
    assert!(plan.run_actions(repo, &[1, 0, 2, 3], &actions).is_err());
    plan.run_actions(repo, &[0, 1, 2, 3], &actions).unwrap();
    assert_eq!(
        git(repo, &["log", "--format=%s"]),
        "Last\nNew title\ninitial"
    );
    let body = git(repo, &["show", "-s", "--format=%B", "HEAD^"]);
    assert!(
        body.contains("Keep $PATH and 'quotes'")
            && body.contains("d: third")
            && !body.contains("c: second"),
        "{body}"
    );
    assert_eq!(git(repo, &["show", "HEAD:c"]), "second");
}

#[test]
fn autosquash_pairs_only_unique_targets_and_edit_can_continue() {
    use gitok_core::RebaseAction::*;
    let dir = repository(&[("a", b"base")]);
    let repo = dir.path();
    save(repo, "b", "one");
    let start = head(repo);
    save(repo, "c", "two");
    save(repo, "d", "three");
    git(repo, &["commit", "--amend", "-m", "fixup! b: one"]);
    let plan = Replay::read(repo, Rebase, Some(&start)).unwrap();
    let (order, mut actions) = plan.autosquash();
    assert_eq!(order, [0, 2, 1]);
    assert_eq!(actions, [Pick, Pick, Fixup]);
    actions[1] = Edit;
    plan.run_actions(repo, &order, &actions).unwrap();
    git(repo, &["commit", "--amend", "-m", "edited"]);
    Replay::read(repo, Continue, None)
        .unwrap()
        .run(repo, &[])
        .unwrap();
    assert_eq!(
        git(repo, &["log", "--format=%s"]),
        "edited\nb: one\ninitial"
    );
}

#[test]
fn reword_survives_an_earlier_conflict_and_abort_cleans_up() {
    use gitok_core::RebaseAction::*;
    let dir = repository(&[("a", b"base\n")]);
    let repo = dir.path();
    save(repo, "a", "second\n");
    let start = head(repo);
    save(repo, "a", "third\n");
    save(repo, "b", "fourth");
    let tip = head(repo);
    for abort in [true, false] {
        let plan = Replay::read(repo, Rebase, Some(&start)).unwrap();
        assert!(
            plan.run_actions(repo, &[1, 2], &[Pick, Pick, Reword("new title".into())])
                .is_err()
        );
        if abort {
            Replay::read(repo, Abort, None)
                .unwrap()
                .run(repo, &[])
                .unwrap();
            assert_eq!(head(repo), tip);
        } else {
            Conflict::read(repo, Path::new("a"))
                .unwrap()
                .resolve(repo, "resolved\n")
                .unwrap();
            Replay::read(repo, Continue, None)
                .unwrap()
                .run(repo, &[])
                .unwrap();
            assert_eq!(git(repo, &["show", "-s", "--format=%s"]), "new title");
        }
        assert!(!repo.join(".git/rebase-merge").exists());
    }
}
