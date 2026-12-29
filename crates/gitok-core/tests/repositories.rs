//! Tes terhadap repo git sungguhan di folder sementara.

use std::{fs, path::Path, process::Command};

use gitok_core::{
    ChangeKind, Drift, GitError, RepoNode, RepoState, RepoStatus, Workspace,
    update::{self, Version},
};
use tempfile::TempDir;

fn git(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        // Submodule dari path lokal ditolak git secara default.
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn commit(dir: &Path, file: &str, content: &str) {
    fs::write(dir.join(file), content).unwrap();
    git(dir, &["add", "--", file]);
    git(dir, &["commit", "-qm", file]);
}

fn repository(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-qb", "main"]);
    commit(dir, "README.md", "initial\n");
}

/// `app` dengan submodule `libs/auth` (berisi submodule `vendor/core`) dan
/// `libs/ui baru`.
fn project() -> TempDir {
    let temp = TempDir::new().unwrap();
    let origin = |name: &str| temp.path().join("origin").join(name);
    for name in ["core", "auth", "ui"] {
        repository(&origin(name));
    }
    let add = |dir: &Path, name: &str, path: &str| {
        git(
            dir,
            &[
                "submodule",
                "add",
                "-q",
                origin(name).to_str().unwrap(),
                path,
            ],
        );
        git(dir, &["commit", "-qm", "submodule"]);
    };
    add(&origin("auth"), "core", "vendor/core");
    let app = temp.path().join("app");
    repository(&app);
    add(&app, "auth", "libs/auth");
    add(&app, "ui", "libs/ui new");
    git(
        &app,
        &["submodule", "update", "-q", "--init", "--recursive"],
    );
    temp
}

fn repo<'a>(workspace: &'a Workspace, name: &str) -> &'a RepoNode {
    workspace
        .repos
        .iter()
        .find(|repo| repo.name() == name)
        .unwrap_or_else(|| panic!("{name} not found"))
}

fn status<'a>(workspace: &'a Workspace, name: &str) -> &'a RepoStatus {
    repo(workspace, name).status().unwrap()
}

#[test]
fn lists_nested_submodules_after_their_parent() {
    let temp = project();
    // Dibuka dari subfolder: akar proyek tetap ditemukan.
    let workspace = Workspace::open(&temp.path().join("app/libs")).unwrap();

    let tree = workspace
        .repos
        .iter()
        .map(|repo| (repo.name(), repo.depth))
        .collect::<Vec<_>>();
    assert_eq!(
        tree,
        [
            ("app".into(), 0),
            ("libs/auth".into(), 1),
            ("vendor/core".into(), 2),
            ("libs/ui new".into(), 1),
        ]
    );
    for repo in &workspace.repos {
        assert!(repo.status().unwrap().is_clean(), "{}", repo.name());
        assert_eq!(repo.drift, None);
    }
    assert!(status(&workspace, "vendor/core").branch.is_detached());
}

#[test]
fn submodule_edits_belong_to_the_submodule() {
    let temp = project();
    let auth = temp.path().join("app/libs/auth");
    fs::write(auth.join("README.md"), "modified\n").unwrap();
    fs::write(auth.join("new.txt"), "new\n").unwrap();
    git(&auth, &["add", "new.txt"]);

    let workspace = Workspace::open(&temp.path().join("app")).unwrap();
    let auth = status(&workspace, "libs/auth");
    assert_eq!(auth.staged.len(), 1);
    assert_eq!(auth.staged[0].kind, ChangeKind::Added);
    assert_eq!(auth.unstaged.len(), 1);
    assert_eq!(auth.unstaged[0].kind, ChangeKind::Modified);
    assert!(status(&workspace, "app").is_clean());
}

#[test]
fn new_submodule_commits_move_the_pointer_in_the_parent() {
    let temp = project();
    let auth = temp.path().join("app/libs/auth");
    commit(&auth, "one.txt", "1\n");
    commit(&auth, "two.txt", "2\n");

    let workspace = Workspace::open(&temp.path().join("app")).unwrap();
    let app = status(&workspace, "app");
    assert_eq!(app.unstaged.len(), 1);
    assert_eq!(app.unstaged[0].path, Path::new("libs/auth"));
    assert!(app.unstaged[0].is_submodule);
    assert_eq!(
        repo(&workspace, "libs/auth").drift,
        Some(Drift {
            ahead: 2,
            behind: 0
        })
    );
}

#[test]
fn uninitialized_submodules_are_listed_and_can_be_initialized() {
    let temp = project();
    let app = temp.path().join("app");
    git(&app, &["submodule", "-q", "deinit", "-f", "libs/ui new"]);

    let workspace = Workspace::open(&app).unwrap();
    let ui = repo(&workspace, "libs/ui new");
    assert_eq!(ui.state, RepoState::Uninitialized);

    // Clone-nya masih ada di .git/modules, jadi tidak perlu akses remote.
    ui.initialize().unwrap();
    let workspace = Workspace::open(&app).unwrap();
    assert!(status(&workspace, "libs/ui new").is_clean());
}

#[test]
fn a_broken_submodule_does_not_hide_the_others() {
    let temp = project();
    let app = temp.path().join("app");
    fs::write(app.join("libs/auth/.git"), "gitdir: does/not/exist\n").unwrap();

    let workspace = Workspace::open(&app).unwrap();
    assert!(matches!(
        repo(&workspace, "libs/auth").state,
        RepoState::Failed(_)
    ));
    assert!(status(&workspace, "libs/ui new").is_clean());
}

#[test]
fn a_plain_folder_is_reported_as_such() {
    let temp = TempDir::new().unwrap();
    assert_eq!(
        Workspace::open(temp.path()),
        Err(GitError::NotARepository(temp.path().to_owned()))
    );
}

#[test]
fn a_folder_that_is_gone_is_reported_as_such() {
    let temp = TempDir::new().unwrap();
    let gone = temp.path().join("missing");
    assert_eq!(
        Workspace::open(&gone),
        Err(GitError::NoFolder(gone.clone()))
    );
}

#[test]
fn update_check_finds_the_highest_release_tag() {
    let temp = TempDir::new().unwrap();
    let repo = temp.path().join("release");
    repository(&repo);
    let url = repo.to_str().unwrap();
    let version = |text: &str| text.parse::<Version>().unwrap();

    assert_eq!(update::check(url, version("0.1.0")), Ok(None));
    for tag in ["v0.1.0", "v0.9.0", "v0.10.0", "v1.0.0-beta", "other"] {
        git(&repo, &["tag", tag]);
    }
    assert_eq!(
        update::check(url, version("0.1.0")),
        Ok(Some(version("0.10.0")))
    );
    // Tag nonkanonis akan mengarah ke URL yang berbeda setelah diformat.
    git(&repo, &["tag", "v02.0.0"]);
    assert_eq!(update::check(url, version("0.10.0")), Ok(None));
    assert_eq!(update::check(url, version("1.0.0")), Ok(None));
    assert!(update::check("/does/not/exist", version("0.1.0")).is_err());
}
