mod common;
use common::{git, repository, write};
use gitok_core::archive::Archive;
use std::{fs, path::PathBuf};

#[test]
fn zip_is_pinned_to_the_tag_and_respects_committed_attributes() {
    let tmp = repository(&[
        ("old.txt", b"old"),
        ("private.secret", b"ignored"),
        (".gitattributes", b"*.secret export-ignore\n"),
    ]);
    let repo = tmp.path();
    git(repo, &["tag", "-a", "v1", "-m", "first"]);
    let oid = git(repo, &["rev-parse", "HEAD"]);
    git(repo, &["mv", "old.txt", "later.txt"]);
    git(repo, &["commit", "-qm", "later"]);
    write(repo, "local.txt", "local");
    let plan = Archive::review(repo, "v1").unwrap();
    assert_eq!(plan.commit().oid, oid);
    assert!(plan.submodules().is_empty());
    git(repo, &["tag", "-f", "v1"]);
    let state = git(repo, &["status", "--porcelain"]);
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("release notes.zip");
    plan.save(&path).unwrap();
    let data = fs::read(&path).unwrap();
    assert!(data.starts_with(b"PK\x03\x04"));
    assert!(data.ends_with(oid.as_bytes()));
    let raw = String::from_utf8_lossy(&data);
    assert!(raw.contains("old.txt"));
    assert!(!raw.contains("later.txt") && !raw.contains("local.txt"));
    assert!(!raw.contains("private.secret"));
    assert!(plan.save(&path).is_err());
    assert_eq!(fs::read(path).unwrap(), data);
    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 1);
    assert_eq!(git(repo, &["status", "--porcelain"]), state);
    assert!(Archive::review(repo, "--help").is_err());
}

#[test]
fn a_gitlink_is_reported_without_archiving_the_child_checkout() {
    let tmp = repository(&[("readme", b"parent")]);
    let child = repository(&[("child-only-file", b"private")]);
    let repo = tmp.path();
    git(
        repo,
        &[
            "submodule",
            "add",
            "-q",
            child.path().to_str().unwrap(),
            "deps/child",
        ],
    );
    git(repo, &["commit", "-qm", "child"]);
    let plan = Archive::review(repo, "HEAD").unwrap();
    assert_eq!(
        plan.submodules(),
        &[(
            PathBuf::from("deps/child"),
            git(child.path(), &["rev-parse", "HEAD"])
        )]
    );
    let out = tempfile::tempdir().unwrap();
    let zip = out.path().join("parent.zip");
    plan.save(&zip).unwrap();
    assert!(!String::from_utf8_lossy(&fs::read(zip).unwrap()).contains("child-only-file"));
}
