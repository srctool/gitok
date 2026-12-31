mod common;
use common::{git, repository, write};
use gitok_core::{
    Cancel,
    git_tools::{
        Tool,
        deployment::{Destination, Plan, Transport},
    },
};
use std::path::Path;

fn profile() -> Destination {
    Destination::new(
        "Preview",
        Transport::Ftps,
        "site.example.org",
        990.try_into().ok(),
        "/public",
    )
    .unwrap()
}

#[test]
fn no_guessing_for_unsupported_destinations() {
    assert_eq!(
        profile().endpoint().unwrap(),
        "ftps://site.example.org:990/public/"
    );
    for (host, path) in [
        ("::1", "/www"),
        ("host", "/a b"),
        ("host", "/~/file"),
        ("host", "/folder\""),
    ] {
        let dest = Destination::new("Test", Transport::Sftp, host, None, path).unwrap();
        assert!(dest.endpoint().is_err());
    }
}

#[test]
fn invalid_revisions_and_unsafe_entries_stop_before_running_the_tool() {
    let temp = repository(&[("file", b"v1")]);
    let repo = temp.path();
    let preview = |rev, base| {
        Plan::preview(
            repo,
            Path::new("missing"),
            &profile(),
            rev,
            base,
            &Cancel::default(),
        )
        .unwrap_err()
        .to_string()
    };
    assert!(preview("--help", None).contains("local commit"));
    for bad in ["HEAD", "", "0123456789abcdef0123456789abcdef01234567"] {
        assert!(preview("HEAD", Some(bad)).contains("last deployed"));
    }
    let cancel = Cancel::default();
    cancel.request();
    assert!(
        Plan::preview(
            repo,
            Path::new("missing"),
            &profile(),
            "HEAD",
            None,
            &cancel
        )
        .unwrap_err()
        .to_string()
        .contains("cancelled")
    );
    write(repo, ".git-ftp-include", "!../outside");
    git(repo, &["add", ".git-ftp-include"]);
    git(repo, &["commit", "-qm", "include"]);
    assert!(preview("HEAD", None).contains("regular files"));
    let base = git(repo, &["rev-parse", "HEAD"]);
    assert!(preview("HEAD~", Some(&base)).contains("regular files"));
}

#[test]
fn preview_uses_a_fixed_commit_and_git_ftp_ignore_without_touching_the_source() {
    let temp = repository(&[
        ("index.html", b"v1"),
        ("old", b"old"),
        (".git-ftp-ignore", b".git-ftp-ignore\nprivate/*\n"),
        ("private/a", b"ignore"),
    ]);
    let repo = temp.path();
    let Some(tool) = Tool::Ftp.check(repo).unwrap() else {
        eprintln!("git-ftp unavailable, skipping the integration check");
        return;
    };
    git(repo, &["tag", "-a", "v1", "-m", "first"]);
    let base = git(repo, &["rev-parse", "HEAD"]);
    git(repo, &["rm", "-q", "old", "private/a"]);
    write(repo, "index.html", "v2");
    write(repo, "new file", "new");
    write(repo, "private/b", "ignore");
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "update"]);
    let id = git(repo, &["rev-parse", "HEAD"]);
    write(repo, "staged", "not committed");
    git(repo, &["add", "staged"]);
    write(repo, ".git-ftp-ignore", "*");
    write(repo, "untracked", "untouched");
    git(repo, &["config", "git-ftp.url", "ftp://wrong.invalid/"]);
    let state = || {
        [
            git(repo, &["status", "--porcelain"]),
            git(repo, &["show-ref"]),
            git(repo, &["worktree", "list", "--porcelain"]),
            git(repo, &["config", "--local", "--list"]),
        ]
    };
    let before = state();
    let preview = |rev, prev| {
        Plan::preview(repo, &tool.path, &profile(), rev, prev, &Cancel::default()).unwrap()
    };
    let initial = preview("v1", None);
    assert_eq!(initial.revision, base);
    assert_eq!(initial.uploads, ["index.html", "old"]);
    assert!(initial.deletions.is_empty());
    let update = preview("main", Some(&base));
    assert_eq!(update.revision, id);
    assert_eq!(update.uploads, ["index.html", "new file"]);
    assert_eq!(update.deletions, ["old"]);
    let same = preview(&id, Some(&id));
    assert!(same.uploads.is_empty() && same.deletions.is_empty());
    assert_eq!(state(), before);
}
