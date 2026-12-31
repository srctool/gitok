mod common;
use common::{git, repository, write};
use gitok_core::{
    Cancel,
    git_tools::{Tool, absorb::Plan},
};
use std::path::Path;

fn staged(repo: &Path, file: &str, content: &str) {
    write(repo, file, content);
    git(repo, &["add", "--", file]);
}

fn preview(repo: &Path) -> Option<Plan> {
    let program = Tool::Absorb.check(repo).unwrap()?;
    Some(Plan::preview(repo, &program.path, &Cancel::default()).unwrap())
}

#[test]
fn two_same_subjects_keep_their_own_targets_and_unmatched_stays_staged() {
    let dir = repository(&[("base", b"initial\n")]);
    let repo = dir.path();
    git(repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let mut expected = Vec::new();
    for path in ["a file", "b"] {
        staged(repo, path, "old\n");
        git(repo, &["commit", "-qm", "same subject"]);
        expected.push((git(repo, &["rev-parse", "HEAD"]), path));
    }
    staged(repo, "a file", "first\n");
    staged(repo, "b", "second\n");
    staged(repo, "new", "left\n");
    staged(repo, "base", "published\n");
    write(repo, "b", "unstaged\n");
    git(repo, &["config", "absorb.autoStageIfNothingStaged", "true"]);
    let head = git(repo, &["rev-parse", "HEAD"]);
    let tree = git(repo, &["write-tree"]);
    let Some(plan) = preview(repo) else { return };
    assert_eq!(git(repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(repo, &["write-tree"]), tree);
    assert_eq!(plan.suggestions().len(), 2);
    assert_eq!(plan.remaining(), 2);
    for (oid, path) in expected {
        let item = plan.suggestions().iter().find(|s| s.target == oid).unwrap();
        assert_eq!(item.subject, "same subject");
        assert_eq!(item.edits.len(), 1);
        assert_eq!(item.edits[0].path, path);
    }
    let commits = plan.commit(repo, &Cancel::default()).unwrap();
    assert_eq!(commits.len(), 2);
    for (oid, item) in commits.iter().zip(plan.suggestions()) {
        assert_eq!(
            git(repo, &["log", "-1", "--format=%s", oid]),
            format!("fixup! {}", item.target)
        );
    }
    assert_eq!(git(repo, &["write-tree"]), tree);
    assert_eq!(git(repo, &["diff", "--cached", "--name-only"]), "base\nnew");
    assert_eq!(git(repo, &["show", "HEAD:b"]), "second");
    assert_eq!(
        std::fs::read_to_string(repo.join("b")).unwrap(),
        "unstaged\n"
    );
    assert!(plan.commit(repo, &Cancel::default()).is_err());
}

#[test]
fn cancelled_changed_branch_index_or_publication_cannot_commit() {
    let dir = repository(&[("a", b"old\n")]);
    let repo = dir.path();
    staged(repo, "a", "reviewed\n");
    let head = git(repo, &["rev-parse", "HEAD"]);
    let Some(plan) = preview(repo) else { return };
    assert_eq!(plan.suggestions().len(), 1);
    let cancel = Cancel::default();
    cancel.request();
    assert!(plan.commit(repo, &cancel).is_err());
    git(repo, &["switch", "-qc", "other"]);
    assert!(plan.commit(repo, &Cancel::default()).is_err());
    git(repo, &["switch", "-q", "main"]);
    staged(repo, "a", "different\n");
    assert!(plan.commit(repo, &Cancel::default()).is_err());
    staged(repo, "a", "reviewed\n");
    git(repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    assert!(plan.commit(repo, &Cancel::default()).is_err());
    assert_eq!(git(repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(repo, &["show", ":a"]), "reviewed");
}

#[test]
fn no_match_does_not_produce_a_commit() {
    let dir = repository(&[("original", b"text\n")]);
    let repo = dir.path();
    staged(repo, "added", "new file\n");
    let Some(plan) = preview(repo) else { return };
    assert!(plan.suggestions().is_empty());
    assert_eq!(plan.remaining(), 1);
    assert!(plan.commit(repo, &Cancel::default()).is_err());
}

#[test]
fn no_approval_or_no_branch_is_rejected_before_preview() {
    let dir = repository(&[("a", b"old\n")]);
    let repo = dir.path();
    staged(repo, "a", "new\n");
    assert!(Plan::preview(repo, &repo.join("git-absorb"), &Cancel::default()).is_err());
    git(repo, &["switch", "--detach", "-q"]);
    if let Some(program) = Tool::Absorb.check(repo).unwrap() {
        assert!(Plan::preview(repo, &program.path, &Cancel::default()).is_err());
    }
}

#[test]
fn two_targets_in_one_file_preserve_unmatched_lines_and_working_copy() {
    let dir = repository(&[("file", b"root\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n")]);
    let repo = dir.path();
    git(repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    staged(repo, "file", "root\n2\n3\na\n5\n6\n7\n8\n9\n10\n11\n");
    git(repo, &["commit", "-qm", "first point"]);
    staged(repo, "file", "root\n2\n3\na\n5\n6\n7\n8\n9\n10\nb\n");
    git(repo, &["commit", "-qm", "second point"]);
    staged(repo, "file", "outside\n2\n3\nA\n5\n6\n7\n8\n9\n10\nB\n");
    write(repo, "file", "unstaged");
    let Some(plan) = preview(repo) else { return };
    let mut starts = plan
        .suggestions()
        .iter()
        .map(|s| s.edits[0].start)
        .collect::<Vec<_>>();
    starts.sort();
    assert_eq!(starts, [4, 11]);
    assert_eq!(plan.remaining(), 1);
    plan.commit(repo, &Cancel::default()).unwrap();
    assert_eq!(
        git(repo, &["show", "HEAD:file"]),
        "root\n2\n3\nA\n5\n6\n7\n8\n9\n10\nB"
    );
    assert!(git(repo, &["show", ":file"]).starts_with("outside\n"));
    assert_eq!(std::fs::read(repo.join("file")).unwrap(), b"unstaged");
}

#[test]
fn hooks_can_stop_a_fixup_without_dropping_staging() {
    let dir = repository(&[("file", b"one\n")]);
    let repo = dir.path();
    staged(repo, "file", "two\n");
    let before = git(repo, &["rev-parse", "HEAD"]);
    let tree = git(repo, &["write-tree"]);
    let Some(plan) = preview(repo) else { return };
    common::hook(
        &repo.join(".git/hooks/pre-commit"),
        "echo stopped >&2; exit 1",
    );
    let error = plan.commit(repo, &Cancel::default()).unwrap_err();
    assert!(error.to_string().contains("stopped"), "{error}");
    assert_eq!(git(repo, &["rev-parse", "HEAD"]), before);
    assert_eq!(git(repo, &["write-tree"]), tree);
}
