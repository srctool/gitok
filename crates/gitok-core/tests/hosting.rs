//! CLI tiruan di folder sementara. Tidak memakai akun, jaringan, atau PATH pengguna.
#![cfg(unix)]
use gitok_core::{
    Cancel, RemoteEntry,
    hosting::{Error, GitHubProvider, HostingProvider},
};
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
fn cli_installation_permissions_sign_in_and_retry() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("gh test");
    let remote = RemoteEntry {
        name: "upstream".into(),
        fetch: "git@github.com:org/project.git".into(),
        push: None,
    };
    let provider = GitHubProvider::new(&remote, Cancel::default())
        .unwrap()
        .with_program(Some(&path));
    let list = || provider.issues(false, None);
    assert_eq!(list().unwrap_err(), Error::MissingCli);
    fs::write(&path, "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(list().unwrap_err(), Error::PermissionDenied);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    for (message, expected) in [
        ("gh auth login", Error::Authentication),
        ("HTTP 401", Error::Authentication),
        ("dial tcp: no such host", Error::Offline),
        ("API rate limit exceeded (HTTP 403)", Error::RateLimit),
        ("HTTP 403", Error::Access),
    ] {
        fs::write(
            &path,
            format!("#!/bin/sh\necho '{message} SECRET_MARKER' >&2\nexit 1\n"),
        )
        .unwrap();
        let failure = list().unwrap_err();
        assert_eq!(failure, expected);
        assert!(!format!("{failure:?} {failure}").contains("SECRET_MARKER"));
    }
    fs::write(&path,r#"#!/bin/sh
test "$1 $2 $3 $4" = "api --hostname github.com graphql" || exit 1
test "$GH_PROMPT_DISABLED" = 1 || exit 1
case "$(cat)" in
    *viewer*issues*) echo '{"data":{"viewer":{"login":"ada"},"repository":{"issues":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}}' ;;
    *viewer*) echo '{"data":{"viewer":{"login":"ada"}}}' ;;
    *) exit 1 ;;
esac
"#).unwrap();
    assert_eq!(list().unwrap().account, "ada");
    fs::write(
        &path,
        r#"#!/bin/sh
case "$4" in
    graphql) echo '{"data":{"viewer":{"login":"ada"}}}' ;;
    repos/org/project/pulls/7)
        case "$*" in
           *"X-GitHub-Api-Version: 2026-03-10"*"application/vnd.github.diff"*) echo '+change' ;;
           *) exit 1 ;;
        esac ;;
    *) exit 1 ;;
esac
"#,
    )
    .unwrap();
    let diff = provider.diff(7).unwrap();
    assert_eq!(diff.account, "ada");
    assert_eq!(diff.patch, "+change\n");
}

mod common;

#[test]
fn local_fork_commit_and_push_need_no_github_cli() {
    const CHILD: &str = "GITOK_TEST_NO_GH";
    if std::env::var_os(CHILD).is_none() {
        let bin = tempfile::tempdir().unwrap();
        let git = gitok_core::find_program("git").unwrap();
        std::os::unix::fs::symlink(git, bin.path().join("git")).unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "local_fork_commit_and_push_need_no_github_cli"])
            .env(CHILD, "1")
            .env("TERM", "dumb")
            .env("PATH", bin.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        return;
    }
    use common::{git, repository, write};
    assert!(gitok_core::find_program("gh").is_none());
    let dir = repository(&[("file", b"base")]);
    let repo = dir.path();
    let remotes = tempfile::tempdir().unwrap();
    let fork = remotes.path().join("fork.git");
    let upstream = remotes.path().join("upstream.git");
    for (name, path) in [("origin", &fork), ("upstream", &upstream)] {
        let url = path.to_str().unwrap();
        git(repo, &["init", "--bare", "-q", url]);
        git(repo, &["remote", "add", name, url]);
    }
    let branch = git(repo, &["branch", "--show-current"]);
    git(repo, &["push", "-qu", "origin", &branch]);
    write(repo, "file", "changed");
    git(repo, &["add", "file"]);
    common::commit(repo, "local change").unwrap();
    let commit = git(repo, &["rev-parse", "HEAD"]);
    let target = common::status(repo).branch.push_target().unwrap();
    gitok_core::push(repo, &target, &Cancel::default()).unwrap();
    assert_eq!(
        git(&fork, &["rev-parse", &format!("refs/heads/{branch}")]),
        commit
    );
    assert!(git(&upstream, &["branch", "--list"]).is_empty());
}
