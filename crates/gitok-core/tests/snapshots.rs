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

#[test]
fn restore_partial_staging_with_unrelated_edits_and_block_late_changes() {
    use gitok_core::snapshots::Restore;
    let d = repository(&[("x", b"base"), ("y", b"base"), ("gone", b"base")]);
    let data = tempfile::tempdir().unwrap();
    let repo = repository_root(d.path()).unwrap();
    let roots = [repo.clone()];
    let git = |args: &[&str]| common::git(&repo, args);
    write(&repo, "x", "index");
    write(&repo, "new file", "untracked");
    git(&["add", "x"]);
    write(&repo, "x", "working");
    git(&["rm", "gone"]);
    let p = Preview::review(&roots, "partial", BTreeSet::new()).unwrap();
    p.save(data.path()).unwrap();
    let snapshot = std::sync::Arc::new(list(data.path(), &roots).unwrap().remove(0));
    let review = || Restore::review(data.path(), snapshot.clone(), 0);
    assert!(review().unwrap().differences().is_empty());
    git(&[
        "restore",
        "--source=HEAD",
        "--staged",
        "--worktree",
        "--",
        "x",
        "gone",
    ]);
    fs::remove_file(repo.join("new file")).unwrap();
    write(&repo, "y", "keep");
    git(&["add", "y"]);
    let plan = review().unwrap();
    assert_eq!(plan.differences().len(), 3);
    write(&repo, "x", "late");
    assert!(plan.apply(&repo).is_err());
    assert!(review().is_err());
    assert_eq!(fs::read(repo.join("x")).unwrap(), b"late");
    assert!(repo.join("gone").exists());
    assert!(!repo.join("new file").exists());
    git(&["restore", "--", "x"]);
    review().unwrap().apply(&repo).unwrap();
    assert_eq!(git(&["show", ":x"]), "index");
    assert_eq!(git(&["show", ":y"]), "keep");
    assert_eq!(fs::read(repo.join("x")).unwrap(), b"working");
    assert_eq!(fs::read(repo.join("new file")).unwrap(), b"untracked");
    assert!(!repo.join("gone").exists());
    assert!(git(&["ls-files", "--", "gone", "new file"]).is_empty());
    assert!(review().unwrap().differences().is_empty());
}

#[test]
fn restore_is_bound_to_branch_and_snapshot_and_blocks_a_different_index() {
    use gitok_core::snapshots::Restore;
    let d = repository(&[("f", b"base")]);
    let data = tempfile::tempdir().unwrap();
    let repo = repository_root(d.path()).unwrap();
    let roots = [repo.clone()];
    write(&repo, "f", "saved");
    Preview::review(&roots, "task", BTreeSet::new())
        .unwrap()
        .save(data.path())
        .unwrap();
    let s = std::sync::Arc::new(list(data.path(), &roots).unwrap().remove(0));
    let review = || Restore::review(data.path(), s.clone(), 0);
    git(&repo, &["restore", "f"]);
    let plan = review().unwrap();
    git(&repo, &["switch", "-c", "other"]);
    assert!(plan.apply(&repo).is_err());
    git(&repo, &["switch", "main"]);
    write(&repo, "f", "staged");
    git(&repo, &["add", "f"]);
    assert!(review().is_err());
    assert_eq!(git(&repo, &["show", ":f"]), "staged");
}

#[test]
fn restore_nested_pointer_and_child_content_separately() {
    use gitok_core::snapshots::Restore;
    let a = repository(&[("a", b"base")]);
    let b = repository(&[("b", b"base")]);
    let c = repository(&[("f", b"original")]);
    git(
        b.path(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            c.path().to_str().unwrap(),
            "inner",
        ],
    );
    git(b.path(), &["commit", "-am", "nested"]);
    git(
        a.path(),
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            b.path().to_str().unwrap(),
            "outer",
        ],
    );
    git(a.path(), &["commit", "-am", "parent"]);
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
    let outer = root.join("outer");
    let inner = outer.join("inner");
    write(&inner, "f", "next");
    git(
        &inner,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-am",
            "new tip",
        ],
    );
    let tip = git(&inner, &["rev-parse", "HEAD"]);
    git(&outer, &["add", "inner"]);
    write(&inner, "f", "edit");
    let roots = [root];
    let data = tempfile::tempdir().unwrap();
    Preview::review(&roots, "task", BTreeSet::new())
        .unwrap()
        .save(data.path())
        .unwrap();
    let s = std::sync::Arc::new(list(data.path(), &roots).unwrap().remove(0));
    git(&outer, &["restore", "--staged", "inner"]);
    git(&inner, &["restore", "f"]);
    let plan = Restore::review(data.path(), s.clone(), 1).unwrap();
    assert!(plan.differences()[0].pointer);
    plan.apply(&outer).unwrap();
    assert_eq!(git(&outer, &["rev-parse", ":inner"]), tip);
    assert_eq!(fs::read(inner.join("f")).unwrap(), b"next");
    Restore::review(data.path(), s, 2)
        .unwrap()
        .apply(&inner)
        .unwrap();
    assert_eq!(fs::read(inner.join("f")).unwrap(), b"edit");
    assert_eq!(git(&inner, &["rev-parse", "HEAD"]), tip);
}

#[test]
fn storage_limits_expiration_and_deletion_apply_to_the_reviewed_version() {
    use gitok_core::snapshots::{Limits, Restore, remove, set_limits, storage};
    let repo = repository(&[("file", b"base")]);
    let data = tempfile::tempdir().unwrap();
    let roots = [repository_root(repo.path()).unwrap()];
    let folder = data.path();
    let limits = Limits { days: 7, mib: 16 };
    set_limits(folder, &roots, Limits::default(), limits).unwrap();
    assert_eq!(storage(folder, &roots).unwrap().limits, limits);
    assert!(set_limits(folder, &roots, Limits::default(), limits).is_err());
    assert!(set_limits(folder, &roots, limits, Limits { days: 0, mib: 0 }).is_err());
    write(&roots[0], "file", "saved");
    Preview::review(&roots, "first", BTreeSet::new())
        .unwrap()
        .save(folder)
        .unwrap();
    let s = std::sync::Arc::new(list(folder, &roots).unwrap().remove(0));
    git(&roots[0], &["restore", "file"]);
    let plan = Restore::review(folder, s.clone(), 0).unwrap();
    remove(folder, &s).unwrap();
    assert!(plan.apply(&roots[0]).is_err());
    assert_eq!(fs::read(roots[0].join("file")).unwrap(), b"base");
    Preview::review(&roots, "second", BTreeSet::new())
        .unwrap()
        .save(folder)
        .unwrap();
    assert!(remove(folder, &s).is_err());
    let file = folder.join("workspace-snapshots-v1.json");
    let mut data: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    // Simulate a full archive without creating dozens of Git repositories.
    data["limits"]["mib"] = 32.into();
    data["snapshots"][0]["name"] = "a".repeat(16 * 1024 * 1024).into();
    fs::write(&file, data.to_string()).unwrap();
    let larger = Limits { days: 7, mib: 32 };
    assert!(set_limits(folder, &roots, larger, limits).is_err());
    assert_eq!(storage(folder, &roots).unwrap().limits, larger);
    data["snapshots"][0]["name"] = "second".into();
    data["snapshots"][0]["time"] = 0.into();
    fs::write(&file, data.to_string()).unwrap();
    assert!(list(folder, &roots).unwrap().is_empty());
    assert!(!fs::read_to_string(file).unwrap().contains("second"));
}
