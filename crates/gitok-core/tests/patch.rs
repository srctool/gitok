mod common;
use common::{git, repository, status, write};
use gitok_core::{Area, patch::Patch};
use std::{fs, path::Path};

#[test]
fn selected_literal_path_exports_only_one_side_of_the_index() {
    let data: &[(&str, &[u8])] = &[("[a]", b"base\n"), ("a", b"other\n")];
    let src = repository(data);
    let repo = src.path();
    write(repo, "[a]", "staged\n");
    write(repo, "a", "unrelated\n");
    git(repo, &["add", "."]);
    write(repo, "[a]", "unstaged\n");
    write(repo, "a", "unrelated again\n");
    for (area, before, after) in [
        (Area::Staged, "base\n", "staged\n"),
        (Area::Unstaged, "staged\n", "unstaged\n"),
    ] {
        let current = status(repo);
        let file = current
            .changes(area)
            .iter()
            .find(|c| c.path == Path::new("[a]"))
            .unwrap();
        let patch = Patch::export(repo, area, std::slice::from_ref(file)).unwrap();
        assert!(!String::from_utf8_lossy(patch.bytes()).contains("unrelated"));
        let dst = repository(data);
        let target = dst.path();
        write(target, "[a]", before);
        let index = git(target, &["write-tree"]);
        let review = patch.review(target).unwrap();
        assert_eq!(review.conflict(), None);
        assert!(review.summary().contains("[a]"));
        assert_eq!(fs::read(target.join("[a]")).unwrap(), before.as_bytes());
        assert!(review.apply(repo).is_err());
        review.apply(target).unwrap();
        assert_eq!(fs::read(target.join("[a]")).unwrap(), after.as_bytes());
        assert_eq!(git(target, &["write-tree"]), index);
        assert!(review.apply(target).is_err());
        write(target, "[a]", "conflict\n");
        let blocked = Patch::export(repo, area, std::slice::from_ref(file))
            .unwrap()
            .review(target)
            .unwrap();
        assert!(blocked.conflict().is_some());
        assert!(blocked.apply(target).is_err());
        assert_eq!(fs::read(target.join("[a]")).unwrap(), b"conflict\n");
        assert_eq!(git(target, &["write-tree"]), index);
    }
}

#[test]
fn exact_binary_and_new_files_survive_save_and_import_even_if_source_changes() {
    let src = repository(&[("asset", b"\0old")]);
    let repo = src.path();
    write(repo, "asset", b"\0\xffnew");
    write(repo, "-new file", b"\0\x80");
    let patch = Patch::export(repo, Area::Unstaged, &status(repo).unstaged).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("example.patch");
    patch.save(&file).unwrap();
    assert!(patch.save(&file).is_err());
    assert_eq!(fs::read(&file).unwrap(), patch.bytes());
    let dst = repository(&[("asset", b"\0old")]);
    let review = Patch::read(&file).unwrap().review(dst.path()).unwrap();
    fs::write(&file, b"invalid").unwrap();
    assert!(Patch::read(&file).unwrap().review(dst.path()).is_err());
    review.apply(dst.path()).unwrap();
    assert_eq!(fs::read(dst.path().join("-new file")).unwrap(), b"\0\x80");
    assert_eq!(fs::read(dst.path().join("asset")).unwrap(), b"\0\xffnew");
    assert!(status(dst.path()).staged.is_empty());
}

#[test]
fn stale_preview_and_one_conflicting_file_block_the_entire_patch() {
    let data: &[(&str, &[u8])] = &[("first", b"one\n"), ("second", b"two\n")];
    let src = repository(data);
    let repo = src.path();
    write(repo, "first", "changed\n");
    write(repo, "second", "changed\n");
    let export = || Patch::export(repo, Area::Unstaged, &status(repo).unstaged).unwrap();
    let dst = repository(data);
    let target = dst.path();
    let plan = export().review(target).unwrap();
    write(target, "second", "another edit\n");
    assert!(plan.apply(target).is_err());
    let conflict = export().review(target).unwrap();
    assert!(conflict.conflict().unwrap().contains("second"));
    assert!(conflict.apply(target).is_err());
    assert_eq!(fs::read(target.join("first")).unwrap(), b"one\n");
    assert_eq!(fs::read(target.join("second")).unwrap(), b"another edit\n");
}

#[test]
fn a_large_diff_is_never_cut_at_the_display_limit() {
    let src = repository(&[("large", b"old\n")]);
    let data = vec![b'x'; 4 * 1024 * 1024 + 16];
    write(src.path(), "large", &data);
    let patch = Patch::export(src.path(), Area::Unstaged, &status(src.path()).unstaged).unwrap();
    assert!(patch.bytes().len() > data.len());
    let dst = repository(&[("large", b"old\n")]);
    patch.review(dst.path()).unwrap().apply(dst.path()).unwrap();
    assert_eq!(
        fs::read(dst.path().join("large")).unwrap().len(),
        data.len()
    );
}

#[test]
fn staged_rename_includes_both_paths_and_rejects_directory_expansion() {
    let data: &[(&str, &[u8])] = &[("old", b"file\n")];
    let src = repository(data);
    let repo = src.path();
    git(repo, &["mv", "old", "new"]);
    let patch = Patch::export(repo, Area::Staged, &status(repo).staged).unwrap();
    let dst = repository(data);
    patch.review(dst.path()).unwrap().apply(dst.path()).unwrap();
    assert!(!dst.path().join("old").exists());
    assert_eq!(fs::read(dst.path().join("new")).unwrap(), b"file\n");
    fs::create_dir(repo.join("old")).unwrap();
    write(repo, "old/private", "unselected");
    git(repo, &["add", "."]);
    let changes = status(repo).staged;
    let rename = changes.iter().find(|c| c.path == Path::new("new")).unwrap();
    assert!(Patch::export(repo, Area::Staged, std::slice::from_ref(rename)).is_err());
}
