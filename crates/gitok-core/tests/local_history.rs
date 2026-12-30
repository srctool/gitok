mod common;
use common::{git, repository, write};
use gitok_core::local_history::{Restore, list, record, remove};
use std::{fs, path::Path};

#[test]
fn explicit_versions_survive_reopening_and_restore_preserves_the_index() {
    let dir = repository(&[("file", b"base")]);
    let folder = tempfile::tempdir().unwrap();
    let (repo, data, path) = (dir.path(), folder.path(), Path::new("file"));
    assert!(record(data, repo, path).is_err());
    write(repo, "file", "staged");
    git(repo, &["add", "file"]);
    write(repo, "file", "one\r\n");
    record(data, repo, path).unwrap();
    record(data, repo, path).unwrap();
    assert_eq!(list(data, repo).unwrap().len(), 1);
    let v = list(data, repo).unwrap().remove(0);
    write(repo, "file", "two\r\n");
    let plan = Restore::review(data, repo, &v).unwrap();
    assert_eq!(plan.current(), Some("two\r\n"));
    assert_eq!(plan.saved(), "one\r\n");
    write(repo, "file", "new\r\n");
    assert!(plan.apply(repo).is_err());
    assert_eq!(fs::read(repo.join(path)).unwrap(), b"new\r\n");
    let plan = Restore::review(data, repo, &v).unwrap();
    plan.apply(repo).unwrap();
    assert_eq!(git(repo, &["show", ":file"]), "staged");
    assert_eq!(fs::read(repo.join(path)).unwrap(), b"one\r\n");
    let backup = list(data, repo).unwrap().remove(0);
    assert_eq!(
        Restore::review(data, repo, &backup).unwrap().saved(),
        "new\r\n"
    );
    let other = repository(&[("file", b"base")]);
    assert!(list(data, other.path()).unwrap().is_empty());
    assert!(Restore::review(data, other.path(), &v).is_err());
    fs::remove_file(repo.join(path)).unwrap();
    let plan = Restore::review(data, repo, &v).unwrap();
    assert!(plan.current().is_none());
    plan.apply(repo).unwrap();
    assert_eq!(fs::read(repo.join(path)).unwrap(), b"one\r\n");
    let review = Restore::review(data, repo, &backup).unwrap();
    remove(data, repo, &backup).unwrap();
    assert!(review.apply(repo).is_err());
}

#[test]
fn sensitive_ignored_binary_and_outside_paths_never_enter_the_store() {
    let dir = repository(&[
        (".gitattributes", b"private gitok-sensitive\n"),
        (".gitignore", b"ignored\n"),
        ("ignored", b"old"),
    ]);
    let data = tempfile::tempdir().unwrap();
    let repo = dir.path();
    write(repo, ".gitignore", "ignored\n");
    for name in [
        ".env.local",
        "keys/server.pem",
        "private",
        "ignored",
        "plain",
    ] {
        write(repo, name, "private");
    }
    write(repo, "binary", b"a\0b");
    write(repo, "large", vec![b'x'; 512 * 1024 + 1]);
    for name in [
        ".env.local",
        "keys/server.pem",
        "private",
        "ignored",
        "binary",
        "large",
        "../plain",
        ".git/config",
    ] {
        assert!(
            record(data.path(), repo, Path::new(name)).is_err(),
            "{name}"
        );
    }
    assert!(list(data.path(), repo).unwrap().is_empty());
    let path = Path::new("plain");
    assert!(record(&repo.join("store"), repo, path).is_err());
    assert!(!repo.join("store").exists());
    record(data.path(), repo, path).unwrap();
    let v = list(data.path(), repo).unwrap().remove(0);
    write(repo, "plain", "new");
    let review = Restore::review(data.path(), repo, &v).unwrap();
    write(repo, ".gitattributes", "plain gitok-sensitive\n");
    assert!(review.apply(repo).is_err());
    assert!(Restore::review(data.path(), repo, &v).is_err());
    assert_eq!(fs::read(repo.join("plain")).unwrap(), b"new");
}

#[cfg(unix)]
#[test]
fn replaced_directory_never_redirects_restore() {
    let dir = repository(&[("nested/file", b"initial")]);
    let folder = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let (repo, data, path) = (dir.path(), folder.path(), Path::new("nested/file"));
    write(repo, "nested/file", "saved");
    record(data, repo, path).unwrap();
    write(repo, "nested/file", "same");
    let v = list(data, repo).unwrap().remove(0);
    let review = Restore::review(data, repo, &v).unwrap();
    write(other.path(), "file", "same");
    fs::rename(repo.join("nested"), repo.join("old")).unwrap();
    std::os::unix::fs::symlink(other.path(), repo.join("nested")).unwrap();
    assert!(review.apply(repo).is_err());
    assert_eq!(fs::read(other.path().join("file")).unwrap(), b"same");
}
