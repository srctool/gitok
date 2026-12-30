mod common;

use common::{ODD_NAMES, git, repository, write};
use gitok_core::{files, find_commits};
use std::path::Path;

#[test]
fn file_search_keeps_exact_paths_and_skips_ignored_files() {
    let temp = repository(&[(".gitignore", b"build/\n"), ("src/initial", b"initial")]);
    let dir = temp.path();
    write(dir, "build/result", b"");
    for name in ODD_NAMES {
        write(dir, name, b"new");
    }
    let paths = files(dir).unwrap();
    assert_eq!(paths.len(), 2 + ODD_NAMES.len());
    for name in ODD_NAMES.into_iter().chain(["src/initial", ".gitignore"]) {
        assert!(
            paths.iter().any(|path| path == Path::new(name)),
            "{paths:?}"
        );
    }
}

#[test]
fn commit_search_is_literal_bounded_and_reaches_beyond_the_first_page() {
    let temp = repository(&[("a", b"content")]);
    let dir = temp.path();
    git(
        dir,
        &[
            "commit",
            "--allow-empty",
            "-m",
            "Second",
            "-m",
            "Content [.*] --all",
        ],
    );
    let oid = git(dir, &["rev-parse", "HEAD"]);
    git(dir, &["commit", "--allow-empty", "-m", "Third"]);
    for query in [
        "content [.*]",
        "--all",
        "SECOND",
        &oid[..7].to_uppercase(),
        &oid,
    ] {
        let found = find_commits(dir, query, 1).unwrap();
        assert_eq!(found.len(), 1, "{query}");
        assert_eq!(found[0].oid, oid);
    }
    assert_eq!(find_commits(dir, "", 1).unwrap()[0].subject, "Third");
    assert!(find_commits(dir, "HEAD~1", 5).unwrap().is_empty());
    assert!(find_commits(dir, "new", 5).unwrap().is_empty());
}

#[test]
fn advanced_search_filters_and_opens_the_matching_file() {
    let temp = repository(&[("a", b"old\n"), ("src/a b", b"old\n")]);
    let repo = temp.path();
    git(repo, &["switch", "-c", "topic"]);
    write(repo, "a", "unrelated");
    write(repo, "src/a b", "needle42\n");
    git(repo, &["add", "-A"]);
    git(
        repo,
        &[
            "commit",
            "--author=Jane Doe <jane@example.com>",
            "-m",
            "Update",
        ],
    );
    git(repo, &["switch", "main"]);
    for filter in ["-Sneedle42", r#"-G"^needle[0-9]+""#, r#"path:"src/a b""#] {
        let query = format!(
            r#"branch:topic author:"Jane Doe" since:2000-01-01 until:2099-12-31 {filter} Update"#
        );
        let found = find_commits(repo, &query, 2).unwrap();
        assert_eq!(found.len(), 1, "{query}");
        let details = gitok_core::details(repo, &found[0]).unwrap();
        let change = gitok_core::matching_change(repo, &query, &found[0], &details)
            .unwrap()
            .unwrap();
        assert_eq!(change.path, Path::new("src/a b"));
    }
    for query in [
        "branch:main -Sneedle42",
        "branch:topic author:Unknown",
        "branch:topic path:a -Sneedle42",
        "branch:topic until:1980-01-01",
    ] {
        assert!(find_commits(repo, query, 1).unwrap().is_empty(), "{query}");
    }
    for bad in [
        "since:2026-02-30",
        "branch:--all",
        "branch:main..topic",
        "-S",
        "-G[",
        "-Sfoo -Gbar",
        "path:\"broken",
    ] {
        assert!(find_commits(repo, bad, 2).is_err(), "{bad}");
    }
}

#[test]
fn workspace_search_matches_issue_numbers_and_never_reads_a_missing_child_as_its_parent() {
    use gitok_core::workspace_commits;
    let repo = repository(&[("one", b"first")]);
    let path = repo.path();
    git(
        path,
        &[
            "commit",
            "--allow-empty",
            "-m",
            "Resolve task",
            "-m",
            "Fixes owner/project#42.",
        ],
    );
    git(path, &["commit", "--allow-empty", "-m", "Fixes #420"]);
    let found = workspace_commits(path, "#42", 1).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].subject, "Resolve task");
    assert_eq!(workspace_commits(path, "-Sfirst", 5).unwrap().len(), 1);
    assert_eq!(workspace_commits(path, "Fixes", 5).unwrap().len(), 2);
    let child = path.join("child");
    std::fs::create_dir(&child).unwrap();
    assert!(workspace_commits(&child, "Fixes", 5).is_err());
}

#[test]
fn workspace_time_is_the_committer_instant_and_filters_include_the_whole_local_day() {
    let temp = repository(&[("a", b"one")]);
    let path = temp.path();
    let day = git(
        path,
        &["log", "-1", "--date=format-local:%Y-%m-%d", "--format=%cd"],
    )
    .parse::<jiff::civil::Date>()
    .unwrap();
    let next = day.tomorrow().unwrap();
    let until = day.yesterday().unwrap();
    let found =
        gitok_core::workspace_commits(path, &format!("since:{day} until:{day}"), 10).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].committed_at,
        git(path, &["log", "-1", "--format=%ct"])
            .parse::<i64>()
            .unwrap()
    );
    for q in [format!("since:{next}"), format!("until:{until}")] {
        assert!(
            gitok_core::workspace_commits(path, &q, 10)
                .unwrap()
                .is_empty()
        );
    }
}
