mod common;
use common::{git, repository, write};
use gitok_core::{ChangeFilter, ChangeKind, Comparison, Diff, FileContent};

#[test]
fn revision_pair_is_read_only_and_survives_branch_changes() {
    let dir = repository(&[("file.txt", b"before\n"), ("old.rs", b"fn old(){}\n")]);
    let repo = dir.path();
    git(repo, &["tag", "-a", "v1", "-m", "first"]);
    git(repo, &["mv", "old.rs", "new.RS"]);
    write(repo, "file.txt", "after\n");
    git(repo, &["commit", "-am", "second"]);
    let tip = git(repo, &["rev-parse", "HEAD"]);
    write(repo, "file.txt", "staged");
    git(repo, &["add", "file.txt"]);
    write(repo, "file.txt", "working");
    let state = || {
        [
            git(repo, &["status", "--porcelain", "--branch"]),
            git(repo, &["write-tree"]),
            git(repo, &["diff"]),
        ]
    };
    let before = state();
    let pair = Comparison::read(repo, "v1", "main").unwrap();
    assert_eq!(pair.after().oid, tip);
    let changes = pair.changes(repo).unwrap();
    assert_eq!(changes.len(), 2);
    let filter = ChangeFilter {
        path: "old".into(),
        extension: ".rs".into(),
        kind: Some(ChangeKind::Renamed),
    };
    let renamed = changes.iter().find(|c| filter.matches(c)).unwrap();
    assert!(renamed.path.ends_with("new.RS"));
    let filter = ChangeFilter {
        path: "new".into(),
        ..filter
    };
    assert!(filter.matches(renamed));
    let file = changes
        .iter()
        .find(|c| c.kind == ChangeKind::Modified)
        .unwrap();
    assert!(!filter.matches(file));
    assert_eq!(before, state());
    git(repo, &["commit", "-m", "third"]);
    assert_eq!(pair.changes(repo).unwrap(), changes);
    assert_eq!(
        pair.versions(repo, file),
        [
            FileContent::Bytes(b"before\n".to_vec()),
            FileContent::Bytes(b"after\n".to_vec())
        ]
    );
    assert!(
        matches!(pair.diff(repo,file).unwrap(),Diff::Patch(text) if text.contains("-before") && text.contains("+after"))
    );
    assert!(Comparison::read(repo, "--help", "main").is_err());
    assert!(Comparison::read(repo, "v1", "missing").is_err());
    assert!(
        Comparison::read(repo, &tip, &tip)
            .unwrap()
            .changes(repo)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn parent_trees_select_both_pointers_even_with_unrelated_child_head() {
    use gitok_core::PointerComparison::*;
    let parent = repository(&[("readme", b"test")]);
    let repo = parent.path();
    let seed = repository(&[("code", b"one")]);
    git(
        repo,
        &[
            "submodule",
            "add",
            seed.path().to_str().unwrap(),
            "child repo",
        ],
    );
    let child = &repo.join("child repo");
    common::configure(child);
    git(repo, &["commit", "-am", "add"]);
    let first = git(child, &["rev-parse", "HEAD"]);
    write(child, "code", "two");
    git(child, &["commit", "-am", "two"]);
    let second = git(child, &["rev-parse", "HEAD"]);
    git(repo, &["commit", "-am", "advance"]);
    git(child, &["checkout", "-b", "other", &first]);
    write(child, "code", "three");
    git(child, &["commit", "-am", "three"]);
    git(repo, &["commit", "-am", "diverge"]);
    let head = git(child, &["rev-parse", "HEAD"]);
    let compare = |a, b| {
        let pair = Comparison::read(repo, a, b).unwrap();
        let changes = pair.changes(repo).unwrap();
        pair.submodule(repo, changes.iter().find(|f| f.is_submodule).unwrap())
            .unwrap()
    };
    assert_eq!(compare("HEAD~3", "HEAD~2"), Added(first.clone()));
    assert_eq!(compare("HEAD~2", "HEAD~3"), Deleted(first.clone()));
    let Ready { pair, drift } = compare("HEAD~2", "HEAD~1") else {
        panic!()
    };
    assert_eq!((drift.ahead, drift.behind), (1, 0));
    assert_eq!(pair.before().oid, first);
    assert_eq!(pair.after().oid, second);
    assert_eq!(pair.changes(child).unwrap().len(), 1);
    let Ready { drift, .. } = compare("HEAD~1", "HEAD~2") else {
        panic!()
    };
    assert_eq!((drift.ahead, drift.behind), (0, 1));
    let Ready { drift, .. } = compare("HEAD~1", "HEAD") else {
        panic!()
    };
    assert_eq!((drift.ahead, drift.behind), (1, 1));
    assert_eq!(git(child, &["rev-parse", "HEAD"]), head);
    let missing = "a".repeat(head.len());
    git(
        repo,
        &[
            "update-index",
            "--cacheinfo",
            "160000",
            &missing,
            "child repo",
        ],
    );
    git(repo, &["commit", "-m", "missing"]);
    assert_eq!(compare("HEAD^", "HEAD"), Missing(vec![missing]));
    std::fs::rename(child, repo.join("away")).unwrap();
    std::fs::create_dir(child).unwrap();
    assert_eq!(compare("HEAD^", "HEAD"), Unavailable);
}

#[test]
fn nested_pointer_comparisons_keep_the_parent_range_at_each_level() {
    use gitok_core::PointerComparison::Ready;
    let root = repository(&[("readme", b"parent")]);
    let parent = root.path();
    let backend = repository(&[("lib", b"backend")]);
    let shared = repository(&[("types.rs", b"v1")]);
    git(
        parent,
        &[
            "submodule",
            "add",
            backend.path().to_str().unwrap(),
            "backend",
        ],
    );
    let child = parent.join("backend");
    common::configure(&child);
    git(
        &child,
        &[
            "submodule",
            "add",
            shared.path().to_str().unwrap(),
            "shared",
        ],
    );
    let leaf = child.join("shared");
    common::configure(&leaf);
    git(&child, &["commit", "-am", "add shared"]);
    git(parent, &["commit", "-am", "add backend"]);
    git(parent, &["tag", "v1"]);
    for tag in ["v2", "v3"] {
        write(&leaf, "types.rs", tag);
        for dir in [leaf.as_path(), child.as_path(), parent] {
            git(dir, &["commit", "-am", tag]);
        }
        git(parent, &["tag", tag]);
    }
    let mut pair = Comparison::read(parent, "v1", "v2").unwrap();
    for dir in [parent, child.as_path()] {
        let changes = pair.changes(dir).unwrap();
        let Ready { pair: next, .. } = pair.submodule(dir, &changes[0]).unwrap() else {
            panic!()
        };
        pair = *next;
    }
    let changes = pair.changes(&leaf).unwrap();
    assert_eq!(
        pair.versions(&leaf, &changes[0]),
        [
            FileContent::Bytes(b"v1".to_vec()),
            FileContent::Bytes(b"v2".to_vec())
        ]
    );
    assert_eq!(std::fs::read(leaf.join("types.rs")).unwrap(), b"v3");
}

#[test]
fn display_options_do_not_change_the_patch_for_staging() {
    use gitok_core::{Area, DiffContext, DiffOptions};
    let text = |value: &str| {
        (1..=90)
            .map(|i| {
                if i == 45 {
                    format!("{value}\n")
                } else {
                    format!("row {i}\n")
                }
            })
            .collect::<String>()
    };
    let dir = repository(&[("code.rs", text("let x = 1;").as_bytes())]);
    let repo = dir.path();
    write(repo, "code.rs", text("let x=1;"));
    let change = &common::status(repo).unstaged[0];
    let patch = |context, ignore_whitespace| {
        let Diff::Patch(patch) = DiffOptions {
            context,
            ignore_whitespace,
        }
        .changes(repo, Area::Unstaged, change)
        .unwrap() else {
            panic!()
        };
        patch
    };
    let raw = patch(DiffContext::Standard, false);
    assert!(raw.contains("+let x=1;") && !raw.contains("row 35\n"));
    assert!(patch(DiffContext::Standard, true).is_empty());
    let expanded = patch(DiffContext::Expanded, false);
    assert!(expanded.contains("row 35\n") && !expanded.contains("row 1\n"));
    let full = patch(DiffContext::Full, false);
    assert!(full.contains("row 1\n") && full.contains("row 90\n"));
    assert_eq!(
        gitok_core::diff(repo, Area::Unstaged, change).unwrap(),
        Diff::Patch(raw)
    );
}

#[test]
fn editor_follows_a_unique_line_but_never_guesses_between_duplicates() {
    use gitok_core::reviewed_line;
    let dir = repository(&[("code.rs", b"same\r\nmoved\r\nsame\r\n")]);
    let line = |n, s| reviewed_line(dir.path(), "code.rs".as_ref(), n, s);
    assert_eq!(line(1, "moved"), Some(2));
    assert_eq!(line(1, "same"), Some(1));
    assert_eq!(line(2, "same"), None);
    assert_eq!(line(3, "deleted"), None);
    assert_eq!(
        reviewed_line(dir.path(), "../code.rs".as_ref(), 1, "same"),
        None
    );
}
