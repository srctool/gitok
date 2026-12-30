mod common;
use common::{git, repository, write};
use gitok_core::{
    repository_root,
    snapshots::{Preview, list},
};
use std::{collections::BTreeSet, fs};

#[test]
fn named_preview_filters_protected_files_and_revalidates_every_repository() {
    let a = repository(&[
        ("a", b"base"),
        (".gitattributes", b"hidden gitok-sensitive\n"),
    ]);
    let b = repository(&[("b", b"base")]);
    let data = tempfile::tempdir().unwrap();
    let roots = [
        repository_root(a.path()).unwrap(),
        repository_root(b.path()).unwrap(),
    ];
    let [a, b] = &roots;
    write(a, "a", "index");
    git(a, &["add", "a"]);
    write(a, "a", "working");
    write(a, ".env", "never saved");
    write(a, "hidden", "never saved");
    write(b, "excluded", "never saved");
    write(b, "b", "other");
    let review = || {
        Preview::review(
            &roots,
            "Before refactor",
            BTreeSet::from([b.join("excluded")]),
        )
        .unwrap()
    };
    let plan = review();
    let s = plan.snapshot();
    assert_eq!(s.repos().len(), 2);
    assert!(s.partial() && s.bytes() > 0);
    let r = s.repos().iter().find(|r| &r.path == a).unwrap();
    assert_eq!(r.skipped.len(), 2);
    assert_eq!(r.branch.as_deref(), Some("main"));
    assert_eq!(
        r.head.as_deref(),
        Some(git(a, &["rev-parse", "HEAD"]).as_str())
    );
    assert_eq!(
        r.entries().map(|(_, staged, _)| staged).collect::<Vec<_>>(),
        [true]
    );
    assert!(!data.path().join("workspace-snapshots-v1.json").exists());
    write(a, "a", "changed after review");
    assert!(plan.save(data.path()).is_err());
    let fresh = review();
    fresh.save(data.path()).unwrap();
    assert!(fresh.save(data.path()).is_err());
    let stored = fs::read_to_string(data.path().join("workspace-snapshots-v1.json")).unwrap();
    assert!(!stored.contains("never saved"));
    assert!(stored.contains("changed after review") && stored.contains("index"));
    assert_eq!(list(data.path(), &roots).unwrap().len(), 1);
    assert!(list(data.path(), &roots[..1]).unwrap().is_empty());
    assert_eq!(git(a, &["show", ":a"]), "index");
}

#[test]
fn missing_members_and_nested_links_are_reported() {
    let a = repository(&[("a", b"base")]);
    let child = repository(&[("child", b"content")]);
    let grandchild = repository(&[("nested", b"original")]);
    git(
        child.path(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            grandchild.path().to_str().unwrap(),
            "inner",
        ],
    );
    git(child.path(), &["commit", "-am", "add inner"]);
    git(
        a.path(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            child.path().to_str().unwrap(),
            "outer",
        ],
    );
    git(a.path(), &["commit", "-am", "add outer"]);
    git(
        a.path(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "update",
            "--init",
            "--recursive",
        ],
    );
    let root = repository_root(a.path()).unwrap();
    write(&root, "outer/inner/nested", "editing");
    let roots = [root.clone(), root.join("missing")];
    let plan = Preview::review(&roots, "Nested", BTreeSet::new()).unwrap();
    let s = plan.snapshot();
    assert!(s.partial());
    assert_eq!(s.repos().len(), 4);
    let all = s
        .repos()
        .iter()
        .flat_map(|r| &r.pointers)
        .collect::<Vec<_>>();
    assert_eq!(all.len(), 2);
    assert!(
        all.iter()
            .all(|p| p.checked_out.as_ref() == Some(&p.staged))
    );
    assert!(
        s.repos()
            .iter()
            .any(|r| r.path == root.join("outer/inner") && r.entries().count() == 1)
    );
}
