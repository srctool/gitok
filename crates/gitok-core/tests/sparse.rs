mod common;
use common::{git, repository, write};
use gitok_core::{SparseFolders, SparsePlan};

#[test]
fn cone_keeps_ancestor_files_and_full_checkout_restores_everything() {
    let dir = repository(&[
        ("root", b"x"),
        ("apps/readme", b"y"),
        ("apps/web/a", b"z"),
        ("apps/mobile/b", b"other"),
        ("tools/dev", b"file"),
    ]);
    let repo = gitok_core::repository_root(dir.path()).unwrap();
    let folders = SparseFolders::read(&repo).unwrap();
    assert!(folders.folders.contains("apps/web"));
    let target = std::collections::BTreeSet::from(["apps/web".to_owned()]);
    let plan = SparsePlan::review(&repo, Some(target.clone())).unwrap();
    assert_eq!(plan.removed(), ["apps/mobile/b", "tools/dev"]);
    assert!(repo.join("tools/dev").exists());
    plan.apply(&repo).unwrap();
    assert!(repo.join("apps/readme").is_file());
    assert!(!repo.join("tools/dev").exists());
    assert_eq!(SparseFolders::read(&repo).unwrap().selected, target);
    let restore = SparsePlan::review(&repo, None).unwrap();
    assert_eq!(restore.added(), plan.removed());
    restore.apply(&repo).unwrap();
    assert!(!SparseFolders::read(&repo).unwrap().enabled);
    assert!(repo.join("apps/mobile/b").is_file());
}

#[test]
fn sparse_checkout_preserves_hidden_and_late_local_work() {
    let dir = repository(&[("a/x", b"x"), ("b/y", b"y"), (".gitignore", b"*.cache\n")]);
    let repo = gitok_core::repository_root(dir.path()).unwrap();
    let review = || SparsePlan::review(&repo, Some(["a".to_owned()].into()));
    let plan = review().unwrap();
    write(&repo, "b/y", "edited");
    assert!(plan.apply(&repo).is_err());
    assert_eq!(std::fs::read(repo.join("b/y")).unwrap(), b"edited");
    git(&repo, &["restore", "b/y"]);
    write(&repo, "b/local.cache", "ignored");
    assert!(plan.apply(&repo).is_err());
    assert_eq!(
        std::fs::read(repo.join("b/local.cache")).unwrap(),
        b"ignored"
    );
    assert!(SparsePlan::review(&repo, Some(["../x".to_owned()].into())).is_err());
}
