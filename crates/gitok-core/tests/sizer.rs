mod common;
use common::{git, repository, write};
use gitok_core::{
    Cancel,
    git_tools::{Tool, sizer::analyze},
};
use std::fs;

#[test]
fn only_reachable_objects_count_and_local_state_is_preserved() {
    let tmp = repository(&[("data.bin", &[42; 4096])]);
    let root = tmp.path();
    let Some(tool) = Tool::Sizer.check(root).unwrap() else {
        eprintln!("skipped  git-sizer unavailable");
        return;
    };
    write(root, "data.bin", "tiny");
    git(root, &["commit", "-qam", "shrink"]);
    write(root, "data.bin", [13; 9000]);
    git(root, &["add", "data.bin"]);
    write(root, "data.bin", "working copy");
    let snapshot = || {
        (
            git(root, &["show-ref"]),
            git(root, &["ls-files", "--stage"]),
            fs::read(root.join("data.bin")).unwrap(),
            fs::read(root.join(".git/config")).unwrap(),
        )
    };
    let before = snapshot();
    let report = analyze(root, &tool.path, &Cancel::default()).unwrap();
    assert_eq!(report.unique_commit_count.value, 2);
    assert_eq!(report.unique_blob_count.value, 2);
    assert_eq!(report.unique_blob_size.value, 4100);
    assert_eq!(report.max_blob_size.value, 4096);
    assert!(report.max_blob_size.location.unwrap().contains("data.bin"));
    assert_eq!(snapshot(), before);
    let nested = root.join("nested");
    fs::create_dir(&nested).unwrap();
    assert!(analyze(&nested, &tool.path, &Cancel::default()).is_err());
    let stop = Cancel::default();
    stop.request();
    assert!(analyze(root, &tool.path, &stop).is_err());
}

#[test]
fn a_different_executable_never_inherits_approval() {
    let tmp = repository(&[("readme", b"start")]);
    let error = analyze(
        tmp.path(),
        &tmp.path().join("git-sizer"),
        &Cancel::default(),
    )
    .unwrap_err();
    assert!(error.contains("Git Tools"));
}
