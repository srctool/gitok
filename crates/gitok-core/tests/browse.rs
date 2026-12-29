mod common;
use common::{git, repository, write};
use gitok_core::{TreeKind, browse_blob, browse_diff, browse_tree};
use std::path::Path;

#[test]
fn browse_pinned_tree_and_compare_without_touching_head_index_or_worktree() {
    let dir = repository(&[("docs/[a].txt", b"old\n"), ("docs/a.txt", b"other\n")]);
    let repo = dir.path();
    let oid = git(repo, &["rev-parse", "HEAD"]);
    write(repo, "docs/[a].txt", "new\n");
    git(repo, &["commit", "-qam", "later"]);
    write(repo, "docs/[a].txt", "staged\n");
    git(repo, &["add", "."]);
    write(repo, "docs/[a].txt", "local\n");
    write(repo, "docs/a.txt", "unrelated\n");
    let state = || {
        (
            git(repo, &["rev-parse", "HEAD"]),
            git(repo, &["write-tree"]),
            git(repo, &["diff"]),
        )
    };
    let before = state();
    let root = browse_tree(repo, &oid).unwrap();
    assert_eq!(root[0].kind, TreeKind::Folder);
    let files = browse_tree(repo, &root[0].oid).unwrap();
    let file = files
        .iter()
        .find(|f| f.name == Path::new("[a].txt"))
        .unwrap();
    assert_eq!(browse_blob(repo, &file.oid).unwrap(), "old\n");
    let patch = browse_diff(repo, &oid, &root[0].name.join(&file.name)).unwrap();
    assert!(patch.contains("-old") && patch.contains("+local") && !patch.contains("unrelated"));
    assert_eq!(state(), before);
}

#[test]
fn previews_reject_binary_large_and_invalid_inputs() {
    let dir = repository(&[("binary", b"a\0b"), ("big", &vec![b'a'; 524289])]);
    let repo = dir.path();
    let oid = git(repo, &["rev-parse", "HEAD"]);
    for file in browse_tree(repo, &oid).unwrap() {
        assert!(browse_blob(repo, &file.oid).is_err());
    }
    assert!(browse_tree(repo, "HEAD").is_err());
    assert!(browse_diff(repo, &oid, Path::new("../outside")).is_err());
}
