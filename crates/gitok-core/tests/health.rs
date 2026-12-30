mod common;

use common::{Remotes, git, pull, push, save, status};
use gitok_core::{
    GitError, Ongoing, PushReceipt,
    health::{CommandResult, Issue, OperationContext, Outcome},
};

#[test]
fn a_missing_tracking_ref_is_distinct_from_the_selected_push_destination() {
    let remotes = Remotes::new(&["team", "mine"]);
    let (_, repo) = remotes.pair("team");
    git(&repo, &["remote", "add", "fork", &remotes.url("mine")]);
    let branch = status(&repo).branch;
    let remote = gitok_core::remotes(&repo)
        .unwrap()
        .into_iter()
        .find(|r| r.name == "fork")
        .unwrap();
    let (selected, _) = branch
        .push_target()
        .unwrap()
        .for_remote(&repo, &remote, "review")
        .unwrap();
    let original = OperationContext::capture(&repo, &branch, Some(&selected));
    git(&repo, &["update-ref", "-d", "refs/remotes/origin/main"]);
    let report = original.diagnose(CommandResult::Interrupted, 0);
    assert_eq!(
        report.issues,
        [Issue::MissingTrackingRef("origin/main".into())]
    );
    assert_eq!(report.upstream.as_deref(), Some("origin/main"));
    assert_eq!(report.push.unwrap().label(), "fork/review");
    assert_eq!(report.outcome, Outcome::Unknown);
    assert_eq!(report.receipt, None);
    assert_eq!(
        original.check_push(0).receipt,
        Some(PushReceipt::BranchMissing)
    );
    assert!(git(&repo, &["for-each-ref", "refs/remotes/origin"]).is_empty());
}

#[test]
fn command_phase_and_active_merge_take_priority_over_untrusted_error_text() {
    let remotes = Remotes::new(&["team"]);
    let (team, repo) = remotes.pair("team");
    git(&repo, &["config", "pull.rebase", "false"]);
    save(&team, "a.txt", "theirs\n");
    push(&team).unwrap();
    save(&repo, "a.txt", "ours\n");
    let context = OperationContext::capture(&repo, &status(&repo).branch, None);
    let error = GitError::Failed("Push succeeded. https://user:private@example.org/repo".into());
    let blocked = context.diagnose(CommandResult::Blocked(&error), 0);
    assert_eq!(blocked.outcome, Outcome::NotStarted);
    assert!(!blocked.detail.unwrap().contains("private"));
    assert_eq!(
        context.diagnose(CommandResult::Failed(&error), 0).outcome,
        Outcome::Unknown
    );
    assert!(matches!(
        pull(&repo),
        Ok(gitok_core::Pulled::Conflicts { .. })
    ));
    let report = context.diagnose(CommandResult::Interrupted, 1);
    assert_eq!(report.outcome, Outcome::Unknown);
    assert_eq!(report.overall(), Outcome::Partial);
    assert_eq!(
        report.issues,
        [
            Issue::Ongoing(Ongoing::Merge),
            Issue::Conflicts(1),
            Issue::Diverged {
                upstream: "origin/main".into(),
                ahead: 1,
                behind: 1
            },
        ]
    );
    assert_eq!(
        status(&repo).active_issues().collect::<Vec<_>>(),
        report.issues[..2]
    );
    git(&repo, &["add", "a.txt"]);
    let refreshed = status(&repo);
    assert_eq!(refreshed.ongoing, Some(Ongoing::Merge));
    assert_eq!(
        refreshed.active_issues().collect::<Vec<_>>(),
        [Issue::Ongoing(Ongoing::Merge)]
    );
}

#[test]
fn a_stopped_sync_keeps_completed_steps_and_checks_only_the_original_push() {
    let store = Remotes::new(&["team"]);
    let (_, repo) = store.pair("team");
    save(&repo, "local.txt", "work");
    let branch = status(&repo).branch;
    let context = OperationContext::capture(&repo, &branch, branch.push_target().as_ref());
    let report = context.check_push(2);
    assert_eq!(report.outcome, Outcome::NotApplied);
    assert_eq!(report.overall(), Outcome::Partial);
    assert_eq!(report.completed_steps, 2);
    assert_eq!(report.receipt, Some(PushReceipt::Missing));
    store.accept_main("team", &repo);
    git(&repo, &["switch", "-qc", "other"]);
    let report = context.check_push(2);
    assert_eq!(report.repo, repo);
    assert_eq!(report.head, branch.head);
    assert_eq!(report.commit, branch.oid);
    assert_eq!(report.outcome, Outcome::Confirmed);
    assert_eq!(report.issues, [Issue::HeadChanged]);
    assert_eq!(git(&repo, &["branch", "--show-current"]), "other");
    assert_ne!(
        git(&repo, &["rev-parse", "origin/main"]),
        git(&repo, &["rev-parse", "HEAD"])
    );
    std::fs::rename(&repo, store.path().join("old")).unwrap();
    store.clone("team", "second");
    let report = context.check_push(2);
    assert_eq!(report.outcome, Outcome::Unknown);
    assert_eq!(report.issues, [Issue::WorktreeChanged]);
    assert!(!context.is_current());
}

#[test]
fn diagnostics_never_rebuild_a_corrupt_index_or_remove_a_lock() {
    let repo = common::repository(&[("file", b"work")]);
    let dir = repo.path();
    let context = OperationContext::capture(dir, &status(dir).branch, None);
    let lock = dir.join(".git/index.lock");
    std::fs::write(&lock, "busy").unwrap();
    let report = context.diagnose(CommandResult::Interrupted, 0);
    assert_eq!(report.issues, [Issue::IndexLocked]);
    assert_eq!(std::fs::read(&lock).unwrap(), b"busy");
    std::fs::remove_file(lock).unwrap();
    let index = dir.join(".git/index");
    std::fs::write(&index, "broken").unwrap();
    let report = context.diagnose(CommandResult::Interrupted, 0);
    assert!(matches!(&report.issues[..], [Issue::StatusUnavailable(_)]));
    assert_eq!(std::fs::read(index).unwrap(), b"broken");
}

#[test]
fn a_failed_command_cannot_claim_a_push_based_on_stderr_or_a_replaced_remote() {
    let store = Remotes::new(&["team", "other"]);
    let (_, repo) = store.pair("team");
    let branch = status(&repo).branch;
    let context = OperationContext::capture(&repo, &branch, branch.push_target().as_ref());
    let error = GitError::Failed("Everything up-to-date".into());
    assert_eq!(
        context.diagnose(CommandResult::Failed(&error), 0).outcome,
        Outcome::Unknown
    );
    assert!(context.is_current());
    git(&repo, &["remote", "set-url", "origin", &store.url("other")]);
    assert!(!context.is_current());
    let report = context.check_push(0);
    assert_eq!(report.receipt, Some(PushReceipt::Unknown));
    assert_eq!(report.outcome, Outcome::Unknown);
}

#[cfg(windows)]
#[test]
fn worktree_identity_preserves_saved_push_checkpoints_without_holding_folders_open() {
    use std::hash::{DefaultHasher, Hash, Hasher};

    let store = Remotes::new(&["team"]);
    let (_, repo) = store.pair("team");
    let guard = gitok_core::WorktreeGuard::capture(&repo).unwrap();
    let mut legacy = DefaultHasher::new();
    for dir in [repo.clone(), repo.join(".git")] {
        same_file::Handle::from_path(dir).unwrap().hash(&mut legacy);
    }
    let mut current = DefaultHasher::new();
    guard.hash(&mut current);
    assert_eq!(current.finish(), legacy.finish());

    let moved = store.path().join("moved");
    std::fs::rename(&repo, &moved).unwrap();
    assert!(guard.matches(&moved));
    assert!(!guard.matches(&repo));
}
