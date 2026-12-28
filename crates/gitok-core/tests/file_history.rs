mod common;

use common::{ODD_NAMES, git, repository, save, write};
use gitok_core::{
    ChangeKind, Diff, RefKind, blame, commit_by_oid, commit_diff, committed_files, file_history,
    graph_log,
};
use std::path::Path;

fn head(repo: &Path) -> String {
    git(repo, &["rev-parse", "HEAD"])
}

#[test]
fn graph_includes_unmerged_tips_and_preserves_the_prefix() {
    let dir = repository(&[("base", b"base")]);
    let repo = dir.path();
    git(repo, &["switch", "-qc", "side"]);
    save(repo, "one", "side");
    git(repo, &["tag", "v1"]);
    git(repo, &["switch", "-q", "main"]);
    save(repo, "two", "main");
    git(repo, &["merge", "-q", "--no-ff", "side", "-m", "Merge"]);
    git(repo, &["switch", "-qc", "separate"]);
    save(repo, "more", "other");
    git(repo, &["switch", "-q", "main"]);
    let first = graph_log(repo, 3, true).unwrap();
    let full = graph_log(repo, 10, true).unwrap();
    assert_eq!(full.commits.len(), 5);
    assert!(first.has_more && !full.has_more);
    assert_eq!(first.commits, full.commits[..3]);
    assert_eq!(graph_log(repo, 10, false).unwrap().commits.len(), 4);
    for (i, commit) in full.commits.iter().enumerate() {
        for parent in &commit.parents {
            assert!(full.commits[i + 1..].iter().any(|c| &c.oid == parent));
        }
    }
    assert!(full.commits.iter().any(|c| c.is_merge()));
    assert!(full.commits.iter().any(|c| {
        c.refs
            .iter()
            .any(|r| r.kind == RefKind::Tag && r.name == "v1")
    }));
}

#[test]
fn history_follows_renames_and_opens_the_diff_using_the_old_name() {
    let dir = repository(&[("first.txt", b"first\n")]);
    let repo = dir.path();
    save(repo, "first.txt", "first\nsecond\n");
    for (from, to) in [
        ("first.txt", "middle name.txt"),
        ("middle name.txt", "é.txt"),
    ] {
        git(repo, &["mv", from, to]);
        git(repo, &["commit", "-qm", "Rename"]);
    }
    let path = Path::new("é.txt");
    let oid = head(repo);
    git(repo, &["rm", "-q", "é.txt"]);
    git(repo, &["commit", "-qm", "Delete"]);
    let latest = file_history(repo, &head(repo), path, 10).unwrap();
    assert_eq!(latest.revisions[0].change.kind, ChangeKind::Deleted);
    let short = file_history(repo, &oid, path, 2).unwrap();
    let full = file_history(repo, &oid, path, 10).unwrap();
    assert_eq!(full.revisions.len(), 4);
    assert!(short.has_more && !full.has_more);
    assert_eq!(short.revisions, full.revisions[..2]);
    assert_eq!(
        full.revisions[0].change.original.as_deref(),
        Some(Path::new("middle name.txt"))
    );
    let old = &full.revisions[2];
    assert_eq!(old.change.path, Path::new("first.txt"));
    let Diff::Patch(diff) = commit_diff(repo, &old.commit, &old.change).unwrap() else {
        panic!()
    };
    assert!(diff.contains("+second"));
    assert_eq!(committed_files(repo, &oid).unwrap(), [path]);
}

#[test]
fn blame_uses_committed_lines_and_resolves_the_original_author_before_a_rename() {
    let dir = repository(&[("old", b"start\nold\nend\n")]);
    let repo = dir.path();
    let before = head(repo);
    git(repo, &["mv", "old", "new"]);
    git(repo, &["commit", "-qm", "Move"]);
    git(repo, &["config", "user.name", "Renée"]);
    save(repo, "new", "start\n\tauthor name\nend\n");
    let after = head(repo);
    write(repo, "new", "staged");
    git(repo, &["add", "new"]);
    write(repo, "new", "unstaged");
    let status = git(repo, &["status", "--porcelain"]);
    let lines = blame(repo, &after, Path::new("new")).unwrap();
    assert_eq!(lines.len(), 3);
    assert_eq!(&*lines[0].oid, before);
    assert_eq!(lines[0].author, lines[2].author);
    assert_eq!(&*lines[1].author, "Renée");
    assert_eq!(&*lines[1].oid, after);
    assert_eq!(lines[1].text, "\tauthor name");
    assert_eq!(
        commit_by_oid(repo, &lines[0].oid).unwrap().subject,
        "initial"
    );
    assert_eq!(git(repo, &["status", "--porcelain"]), status);
}

#[test]
fn literal_paths_binary_and_empty_files_are_handled() {
    let dir = repository(&[
        ("empty", b""),
        ("binary", b"zero\0"),
        ("other.txt", b"other"),
    ]);
    let repo = dir.path();
    for name in ODD_NAMES {
        write(repo, name, "hello\n");
    }
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "Odd names"]);
    let oid = head(repo);
    for name in ODD_NAMES {
        let path = Path::new(name);
        let log = file_history(repo, &oid, path, 2).unwrap();
        assert_eq!(log.revisions.len(), 1);
        assert_eq!(log.revisions[0].change.path, path);
        assert_eq!(blame(repo, &oid, path).unwrap()[0].text, "hello");
    }
    assert!(blame(repo, &oid, Path::new("binary")).is_err());
    assert!(blame(repo, &oid, Path::new("empty")).unwrap().is_empty());
    assert!(file_history(repo, "--all", Path::new("other.txt"), 3).is_err());
    assert!(commit_by_oid(repo, "--all").is_err());
}

#[test]
fn a_rename_merged_from_a_side_branch_retains_the_original_history() {
    let dir = repository(&[("before", b"first\n")]);
    let repo = dir.path();
    let original = head(repo);
    git(repo, &["switch", "-qc", "side"]);
    git(repo, &["mv", "before", "after"]);
    git(repo, &["commit", "-qm", "Move on side"]);
    let rename = head(repo);
    git(repo, &["switch", "-q", "main"]);
    save(repo, "other", "main");
    git(repo, &["merge", "-q", "--no-ff", "side", "-m", "Merge"]);
    let latest = head(repo);
    let page = file_history(repo, &latest, Path::new("after"), 1).unwrap();
    assert!(page.has_more);
    assert_eq!(page.revisions[0].commit.oid, rename);
    let history = file_history(repo, &latest, Path::new("after"), 10).unwrap();
    let revisions = &history.revisions;
    assert_eq!(
        revisions.last().unwrap().commit.oid,
        original,
        "{revisions:?}"
    );
    assert!(
        revisions
            .iter()
            .any(|r| r.commit.oid == rename
                && r.change.original.as_deref() == Some(Path::new("before"))),
        "{revisions:?}"
    );
    for revision in revisions {
        assert!(matches!(
            commit_diff(repo, &revision.commit, &revision.change).unwrap(),
            Diff::Patch(_)
        ));
    }
}

#[test]
fn files_created_or_resolved_during_a_merge_diff_against_the_first_parent() {
    let dir = repository(&[("file", b"old\n")]);
    let repo = dir.path();
    git(repo, &["switch", "-qc", "side"]);
    save(repo, "other", "side");
    git(repo, &["switch", "-q", "main"]);
    save(repo, "another", "main");
    git(repo, &["merge", "-q", "--no-ff", "--no-commit", "side"]);
    write(repo, "new", "resolved\n");
    write(repo, "file", "resolved\n");
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "Merge"]);
    let oid = head(repo);
    for (name, kind) in [("file", ChangeKind::Modified), ("new", ChangeKind::Added)] {
        let history = file_history(repo, &oid, Path::new(name), 1).unwrap();
        assert_eq!(history.has_more, name == "file");
        let revision = &history.revisions[0];
        assert_eq!(revision.commit.oid, oid);
        assert_eq!(revision.change.kind, kind);
        let Diff::Patch(patch) = commit_diff(repo, &revision.commit, &revision.change).unwrap()
        else {
            panic!()
        };
        assert!(patch.contains("+resolved"));
    }
}

#[test]
fn a_former_directory_is_not_part_of_a_files_history() {
    let dir = repository(&[("name/first", b"a"), ("name/second", b"b")]);
    let repo = dir.path();
    git(repo, &["rm", "-qr", "name"]);
    save(repo, "name", "new file");
    let history = file_history(repo, &head(repo), Path::new("name"), 10).unwrap();
    assert_eq!(history.revisions.len(), 1);
    assert_eq!(history.revisions[0].change.kind, ChangeKind::Added);
}

#[test]
fn blame_rejects_large_blobs_and_never_runs_text_conversion() {
    let dir = repository(&[
        ("large", &vec![b'a'; 4 * 1024 * 1024 + 1]),
        (".gitattributes", b"file diff=custom\n"),
        ("file", b"original\n"),
    ]);
    let repo = dir.path();
    git(repo, &["config", "diff.custom.textconv", "git --version"]);
    let oid = head(repo);
    assert!(
        blame(repo, &oid, Path::new("large"))
            .unwrap_err()
            .to_string()
            .contains("too large")
    );
    let lines = blame(repo, &oid, Path::new("file")).unwrap();
    assert_eq!(lines[0].text, "original");
}

#[test]
fn solo_and_hide_filter_roots_before_paging_without_changing_head() {
    use gitok_core::{GraphFilter, Ref, RefKind};
    let dir = common::repository(&[("f", b"base")]);
    let repo = dir.path();
    let reference = |kind, name: &str| Ref {
        kind,
        name: name.into(),
    };
    let main = reference(RefKind::Head, "main");
    assert!(
        GraphFilter::Hide(main.clone())
            .log(repo, 5)
            .unwrap()
            .commits
            .is_empty()
    );
    common::git(repo, &["checkout", "-b", "topic"]);
    common::write(repo, "f", "feature");
    common::git(repo, &["commit", "-am", "feature"]);
    common::git(repo, &["tag", "-a", "release", "-m", "release"]);
    common::git(repo, &["update-ref", "refs/remotes/origin/dev", "HEAD"]);
    common::git(repo, &["checkout", "main"]);
    let before = common::git(repo, &["rev-parse", "HEAD"]);
    for item in [
        reference(RefKind::Branch, "topic"),
        reference(RefKind::Remote, "origin/dev"),
        reference(RefKind::Tag, "release"),
    ] {
        let log = GraphFilter::Solo(item.clone()).log(repo, 1).unwrap();
        assert!(log.has_more);
        assert_eq!(log.commits[0].refs, [item]);
    }
    let log = GraphFilter::Hide(main).log(repo, 10).unwrap();
    assert_eq!(log.commits.len(), 2);
    assert!(log.commits[1].refs.is_empty());
    assert_eq!(common::git(repo, &["rev-parse", "HEAD"]), before);
}
