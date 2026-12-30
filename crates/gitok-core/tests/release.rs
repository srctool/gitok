mod common;
use common::{git, repository, write};
use gitok_core::{Cancel, release::Release};

#[test]
fn local_tag_and_draft_are_pinned_and_publication_only_sends_that_tag() {
    let temp = repository(&[("file", b"initial")]);
    let repo = temp.path();
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "--bare", "-q"]);
    git(
        repo,
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    );
    git(repo, &["tag", "-a", "v1", "-m", "first"]);
    git(repo, &["commit", "--allow-empty", "-m", "Included feature"]);
    let oid = git(repo, &["rev-parse", "HEAD"]);
    git(repo, &["commit", "--allow-empty", "-m", "Not included"]);
    let head = git(repo, &["rev-parse", "HEAD"]);
    write(repo, "file", "new");
    git(repo, &["add", "file"]);
    let index = git(repo, &["write-tree"]);
    let draft = Release::review(repo, &oid, "v2", "v1").unwrap();
    assert!(draft.notes().contains("Included feature"));
    assert!(!draft.notes().contains("Not included"));
    assert!(!draft.exists());
    assert!(draft.publish(repo, 0, &Cancel::default()).is_err());
    draft.create(repo).unwrap();
    assert!(draft.create(repo).is_err());
    assert_eq!(git(repo, &["rev-parse", "v2"]), oid);
    assert_eq!(git(repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(repo, &["write-tree"]), index);
    assert_eq!(git(remote.path(), &["tag"]), "");
    git(repo, &["config", "push.followTags", "true"]);
    git(repo, &["config", "remote.origin.mirror", "true"]);
    let existing = Release::review(repo, &oid, "v2", "v1").unwrap();
    assert!(existing.exists());
    existing.publish(repo, 0, &Cancel::default()).unwrap();
    // A fresh review after restart recognizes the existing remote tag
    // without invoking the push hook a second time.
    common::hook(&repo.join(".git/hooks/pre-push"), "exit 1");
    let again = Release::review(repo, &oid, "v2", "v1").unwrap();
    again.publish(repo, 0, &Cancel::default()).unwrap();
    assert_eq!(
        git(remote.path(), &["show-ref"]),
        format!("{oid} refs/tags/v2")
    );
}

#[test]
fn invalid_names_changed_targets_and_changed_destinations_stop_before_publication() {
    let temp = repository(&[("file", b"initial")]);
    let repo = temp.path();
    let oid = git(repo, &["rev-parse", "HEAD"]);
    for name in ["", "-f", "v 1", "a..b", "bad~ref"] {
        assert!(Release::review(repo, &oid, name, "").is_err());
    }
    assert!(Release::review(repo, &oid, "v2", "missing").is_err());
    git(repo, &["tag", "v1"]);
    git(repo, &["commit", "--allow-empty", "-m", "new"]);
    let next = git(repo, &["rev-parse", "HEAD"]);
    assert!(Release::review(repo, &next, "v1", "").is_err());
    let draft = Release::review(repo, &next, "v2", "v1").unwrap();
    git(repo, &["tag", "-f", "v1", &next]);
    assert!(draft.create(repo).is_err());
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "-q", "--bare"]);
    git(
        repo,
        &["remote", "add", "test", remote.path().to_str().unwrap()],
    );
    let plan = Release::review(repo, &next, "v1", "").unwrap();
    git(repo, &["remote", "set-url", "test", "other"]);
    assert!(plan.publish(repo, 0, &Cancel::default()).is_err());
    git(
        repo,
        &["remote", "set-url", "test", remote.path().to_str().unwrap()],
    );
    git(repo, &["tag", "-f", "v1", &oid]);
    assert!(plan.publish(repo, 0, &Cancel::default()).is_err());
    assert_eq!(git(remote.path(), &["tag"]), "");
}

#[test]
fn workspace_checks_committed_staged_and_local_pointers_again_before_tagging() {
    let parent = repository(&[("file", b"parent")]);
    let leaf = repository(&[("leaf", b"child")]);
    let repo = gitok_core::repository_root(parent.path()).unwrap();
    git(
        &repo,
        &[
            "submodule",
            "add",
            "-q",
            leaf.path().to_str().unwrap(),
            "child",
        ],
    );
    git(&repo, &["commit", "-qm", "record pointer"]);
    let plan = Release::workspace(&repo, "v1", "").unwrap();
    assert_eq!(plan.pointer_count(), Some(1));
    let child = repo.join("child");
    git(
        &child,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--allow-empty",
            "-m",
            "changed",
        ],
    );
    assert!(plan.create(&repo).is_err());
    assert!(Release::workspace(&repo, "v1", "").is_err());
    git(&repo, &["add", "child"]);
    assert!(Release::workspace(&repo, "v1", "").is_err());
    git(&repo, &["commit", "-qm", "updated child"]);
    assert!(plan.create(&repo).is_err());
    let fresh = Release::workspace(&repo, "v1", "").unwrap();
    fresh.create(&repo).unwrap();
    assert!(Release::workspace(&repo, "v1", "").unwrap().exists());
}
