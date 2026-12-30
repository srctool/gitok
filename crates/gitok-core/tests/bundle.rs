mod common;
use common::{git, repository, write};
use gitok_core::bundle::{Bundle, references};
use std::fs;

#[test]
fn branch_and_annotated_tag_roundtrip_without_checkout_or_overwrite() {
    let source = repository(&[("file", b"from source")]);
    let src = source.path();
    git(src, &["tag", "-a", "v1", "-m", "version"]);
    let target = repository(&[("file", b"from target")]);
    let dst = target.path();
    write(dst, "file", "staged");
    git(dst, &["add", "file"]);
    write(dst, "file", "local");
    let head = git(dst, &["rev-parse", "HEAD"]);
    let tree = git(dst, &["write-tree"]);
    let dir = tempfile::tempdir().unwrap();
    let items = references(src).unwrap();
    assert_eq!(items.len(), 2);
    for (i, item) in items.iter().enumerate() {
        let file = dir.path().join(format!("item {i}.bundle"));
        item.save(src, &file).unwrap();
        assert!(item.save(src, &file).is_err());
        let plan = Bundle::review(dst, &file).unwrap();
        assert_eq!(plan.problem(), None);
        assert_eq!(plan.references(), std::slice::from_ref(item));
        assert!(plan.import(src, 0).is_err());
        let destination = item.destination().unwrap();
        assert!(!git(dst, &["show-ref"]).contains(&destination));
        fs::write(&file, b"replaced").unwrap();
        assert!(Bundle::review(dst, &file).is_err());
        plan.import(dst, 0).unwrap();
        assert_eq!(git(dst, &["rev-parse", &destination]), item.oid());
        assert!(plan.import(dst, 0).is_err());
        assert_eq!(git(dst, &["rev-parse", "HEAD"]), head);
        assert_eq!(git(dst, &["write-tree"]), tree);
        assert_eq!(fs::read(dst.join("file")).unwrap(), b"local");
    }
}

#[test]
fn missing_prerequisite_blocks_import_before_writing_any_ref() {
    let source = repository(&[("one", b"one")]);
    let src = source.path();
    let base = git(src, &["rev-parse", "HEAD"]);
    let old = references(src).unwrap().remove(0);
    git(src, &["commit", "--allow-empty", "-m", "next"]);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("incremental.bundle");
    assert!(old.save(src, &file).is_err());
    assert!(!file.exists());
    git(
        src,
        &[
            "bundle",
            "create",
            file.to_str().unwrap(),
            "main",
            "^HEAD~1",
        ],
    );
    let target = repository(&[("other", b"other")]);
    let dst = target.path();
    let refs = git(dst, &["show-ref"]);
    let review = Bundle::review(dst, &file).unwrap();
    assert!(
        review.problem().unwrap().contains(&base),
        "{:?}",
        review.problem()
    );
    assert_eq!(review.references().len(), 1);
    assert!(review.import(dst, 0).is_err());
    assert_eq!(git(dst, &["show-ref"]), refs);
    assert!(Bundle::review(src, &file).unwrap().problem().is_none());
}

#[test]
fn multiref_bundle_creates_only_the_chosen_ref_and_truncated_pack_creates_none() {
    let source = repository(&[("input", b"source")]);
    let src = source.path();
    git(src, &["tag", "release"]);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("multiple.bundle");
    git(src, &["bundle", "create", file.to_str().unwrap(), "--all"]);
    let target = repository(&[("other", b"target")]);
    let dst = target.path();
    let review = Bundle::review(dst, &file).unwrap();
    let refs = git(dst, &["show-ref"]);
    let tag = review
        .references()
        .iter()
        .position(|r| r.name() == "refs/tags/release")
        .unwrap();
    let raw = fs::read(&file).unwrap();
    fs::write(&file, &raw[..raw.len() - 15]).unwrap();
    if let Ok(broken) = Bundle::review(dst, &file) {
        assert!(broken.import(dst, tag).is_err());
    }
    assert_eq!(git(dst, &["show-ref"]), refs);
    review.import(dst, tag).unwrap();
    assert_eq!(references(dst).unwrap().len(), 2);
    assert_eq!(
        git(
            dst,
            &[
                "rev-parse",
                &review.references()[tag].destination().unwrap()
            ]
        ),
        git(src, &["rev-parse", "HEAD"])
    );
}
