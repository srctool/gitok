mod common;
use common::{git, repository, save};
use gitok_core::{BranchStack, hosting::ChangeRequest};
use std::path::Path;
fn pr(repo: &Path, number: u64, source: &str, target: &str) -> ChangeRequest {
    ChangeRequest {
        number,
        source: source.into(),
        target: target.into(),
        head_repository: Some("org/app".into()),
        head_oid: Some(git(repo, &["rev-parse", source])),
        title: source.into(),
        author: "me".into(),
        draft: true,
        review: None,
        checks: None,
        requested: vec![],
    }
}
#[test]
fn one_confirmed_layer_at_a_time_never_replays_parent_commits_twice() {
    let dir = repository(&[("initial", b"base")]);
    let repo = gitok_core::repository_root(dir.path()).unwrap();
    git(&repo, &["switch", "-qc", "bottom"]);
    save(&repo, "first", "a");
    git(&repo, &["switch", "-qc", "top"]);
    save(&repo, "second", "b");
    let items = [
        pr(&repo, 1, "bottom", "main"),
        pr(&repo, 2, "top", "bottom"),
    ];
    let review = || BranchStack::review(&repo, "org/app", &items, 2).unwrap();
    git(&repo, &["switch", "main"]);
    save(&repo, "third", "c");
    let stale = review();
    save(&repo, "third", "d");
    assert!(stale.rebase_next(&repo).is_err());
    let first = review();
    assert_eq!(first.layers().len(), 2);
    assert_eq!(first.next_layer().unwrap().number, 1);
    first.rebase_next(&repo).unwrap();
    assert_eq!(
        git(&repo, &["rev-parse", "top"]),
        items[1].head_oid.as_ref().unwrap().as_str()
    );
    let second = review();
    assert_eq!(second.next_layer().unwrap().number, 2);
    assert_eq!(second.next_layer().unwrap().commits.len(), 1);
    second.rebase_next(&repo).unwrap();
    assert!(review().next_layer().is_none());
    assert_eq!(git(&repo, &["rev-list", "--count", "main..top"]), "2");
}

#[test]
fn conflict_stops_at_one_layer_and_abort_restores_the_tip() {
    let dir = repository(&[("file", b"base\n")]);
    let repo = gitok_core::repository_root(dir.path()).unwrap();
    git(&repo, &["switch", "-qc", "one"]);
    save(&repo, "file", "topic\n");
    git(&repo, &["switch", "-qc", "two"]);
    save(&repo, "more", "next");
    let items = [pr(&repo, 1, "one", "main"), pr(&repo, 2, "two", "one")];
    git(&repo, &["switch", "main"]);
    save(&repo, "file", "main\n");
    let review = || BranchStack::review(&repo, "org/app", &items, 2);
    assert!(review().unwrap().rebase_next(&repo).is_err());
    assert!(!git(&repo, &["ls-files", "-u"]).is_empty());
    assert!(review().is_err());
    assert_eq!(
        git(&repo, &["rev-parse", "two"]),
        items[1].head_oid.as_deref().unwrap()
    );
    git(&repo, &["rebase", "--abort"]);
    assert_eq!(
        git(&repo, &["rev-parse", "HEAD"]),
        items[0].head_oid.as_deref().unwrap()
    );
    git(&repo, &["config", "gitok.protectedBranch", "one"]);
    assert!(review().is_err());
}

#[test]
fn cyclic_and_cross_fork_dependencies_do_not_trigger_rebase() {
    let dir = repository(&[("file", b"base")]);
    let repo = gitok_core::repository_root(dir.path()).unwrap();
    git(&repo, &["branch", "one"]);
    git(&repo, &["branch", "two"]);
    let mut items = [pr(&repo, 1, "one", "two"), pr(&repo, 2, "two", "one")];
    assert!(BranchStack::review(&repo, "org/app", &items, 2).is_err());
    items[1].head_repository = Some("fork/app".into());
    assert!(BranchStack::review(&repo, "org/app", &items, 2).is_err());
}
