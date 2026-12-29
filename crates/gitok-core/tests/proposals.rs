//! Auto Commit: pesan yang disusun untuk perubahan di sebuah repo.

mod common;

use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

use common::{ODD_NAMES, git, repository, save, write};
use gitok_core::{GitError, Proposal, Scope};
use tempfile::TempDir;

/// Pesan tanpa AI. Menyusunnya tidak boleh mengubah apa pun, termasuk untuk
/// diff yang dibaca agent.
fn message(dir: &Path) -> Result<String, GitError> {
    let before = everything(dir);
    let message = Proposal::new(dir).and_then(|proposal| {
        proposal.details(dir)?;
        Ok(proposal.plain_message())
    });
    assert_eq!(everything(dir), before);
    message
}

/// Area stage, folder kerja, dan riwayat, untuk dibandingkan.
fn everything(dir: &Path) -> [String; 4] {
    [
        git(dir, &["ls-files", "--stage"]),
        git(dir, &["status", "--porcelain=v2", "--untracked-files=all"]),
        git(dir, &["diff", "--no-ext-diff"]),
        git(dir, &["rev-list", "--all"]),
    ]
}

fn three_files() -> TempDir {
    repository(&[
        ("a.txt", b"one\ntwo\nthree\n"),
        ("b.txt", b"b\n"),
        ("src/c.rs", b"c\n"),
    ])
}

fn failure(result: Result<impl std::fmt::Debug, GitError>) -> String {
    match result {
        Err(GitError::Failed(reason)) => reason,
        result => panic!("{result:?}"),
    }
}

#[test]
fn one_edited_file() {
    let temp = three_files();
    let dir = temp.path();
    write(dir, "src/c.rs", "c2\n");
    assert_eq!(message(dir).unwrap(), "Update src/c.rs");
}

#[test]
fn edits_and_deletions_without_the_new_files() {
    let temp = three_files();
    let dir = temp.path();
    write(dir, ".gitignore", "ignore\n");
    git(dir, &["add", ".gitignore"]);
    git(dir, &["commit", "-qm", "ignore"]);
    write(dir, "a.txt", "edit\n");
    fs::remove_file(dir.join("b.txt")).unwrap();
    write(dir, "src/c.rs", "c2\n");
    write(dir, "new.txt", "new\n");
    write(dir, "ignore", "x\n");

    let proposal = Proposal::new(dir).unwrap();
    assert_eq!(proposal.scope(), Scope::Tracked);
    assert_eq!(proposal.changes().len(), 3);
    assert_eq!(
        message(dir).unwrap(),
        "Update 2 files, delete 1 file\n\n- Update a.txt\n- Delete b.txt\n- Update src/c.rs"
    );
}

#[test]
fn a_staged_rename() {
    let temp = three_files();
    let dir = temp.path();
    git(dir, &["mv", "a.txt", "z.txt"]);
    write(dir, "b.txt", "excluded\n");
    assert_eq!(message(dir).unwrap(), "Rename a.txt to z.txt");
}

#[test]
fn odd_names_are_not_patterns() {
    let files = ODD_NAMES.map(|name| (name, b"initial\n".as_slice()));
    let temp = repository(&files);
    let dir = temp.path();
    write(dir, "other.txt", "other\n");
    git(dir, &["add", "other.txt"]);
    git(dir, &["commit", "-qm", "other"]);
    for name in ODD_NAMES {
        write(dir, name, "edit\n");
    }
    let message = message(dir).unwrap();
    assert!(message.starts_with("Update 5 files\n\n"), "{message}");
    assert_eq!(message.lines().count(), 7, "{message}");
}

/// `git add --intent-to-add` berarti pengguna sudah memilih filenya.
#[test]
fn a_file_marked_to_be_added_later_is_included() {
    let temp = three_files();
    let dir = temp.path();
    write(dir, "new.txt", "new\n");
    git(dir, &["add", "--intent-to-add", "new.txt"]);
    assert_eq!(message(dir).unwrap(), "Add new.txt");
}

#[test]
fn the_first_commit() {
    let temp = TempDir::new().unwrap();
    let dir = temp.path();
    git(dir, &["init", "-qb", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.invalid"]);
    assert!(failure(Proposal::new(dir)).contains("nothing to commit"));
    write(dir, "a.txt", "a\n");
    assert!(failure(Proposal::new(dir)).contains("Stage the new files first"));
    git(dir, &["add", "a.txt"]);
    let details = Proposal::new(dir).unwrap().details(dir).unwrap();
    assert!(details.contains("- Add a.txt\n") && details.contains("+a\n"));
    assert_eq!(message(dir).unwrap(), "Add a.txt");
}

#[test]
fn a_submodule_is_only_included_when_it_was_staged() {
    let library = repository(&[("lib.txt", b"1\n")]);
    let temp = three_files();
    let dir = temp.path();
    let url = library.path().to_str().unwrap();
    git(dir, &["submodule", "add", "-q", url, "lib"]);
    git(dir, &["commit", "-qm", "submodule"]);
    let inner = dir.join("lib");
    git(&inner, &["config", "user.name", "Test"]);
    git(&inner, &["config", "user.email", "test@example.invalid"]);
    save(&inner, "lib.txt", "2\n");
    let reason = failure(Proposal::new(dir));
    assert!(reason.contains("Stage the submodule first"), "{reason}");

    write(dir, "a.txt", "edit\n");
    assert_eq!(message(dir).unwrap(), "Update a.txt");

    git(dir, &["add", "lib"]);
    write(&inner, "lib.txt", "not committed\n");
    assert_eq!(message(dir).unwrap(), "Update submodule lib");
}

#[test]
fn refused_while_something_else_is_unfinished() {
    let temp = three_files();
    let dir = temp.path();
    git(dir, &["switch", "-qc", "other"]);
    save(dir, "a.txt", "other\n");
    git(dir, &["switch", "-q", "main"]);
    save(dir, "a.txt", "main\n");
    let merge = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["merge", "-q", "other"])
        .output();
    assert!(!merge.unwrap().status.success());
    assert!(failure(message(dir)).contains("Resolve the conflicts first"));

    write(dir, "a.txt", "finished\n");
    git(dir, &["add", "a.txt"]);
    assert!(failure(message(dir)).contains("operation in progress"));
}

/// Hanya waktu ubahnya, atau akhir barisnya, yang berbeda.
#[test]
fn files_with_the_same_content_are_not_mentioned() {
    let temp = three_files();
    let dir = temp.path();
    git(dir, &["config", "core.autocrlf", "input"]);
    write(dir, "b.txt", "b\r\n");
    assert!(failure(message(dir)).contains("nothing to commit"));
}

/// Ukuran dan waktunya sama seperti yang dicatat git, jadi hanya isinya yang
/// berbeda. Ini terjadi bila file diubah pada detik yang sama dengan commit.
#[test]
fn an_edit_right_after_the_last_commit_is_included() {
    let temp = three_files();
    let dir = temp.path();
    let time = SystemTime::now() - Duration::from_secs(60);
    let stamp = |name: &str| {
        let file = fs::File::options().write(true).open(dir.join(name));
        file.unwrap().set_modified(time).unwrap();
    };
    // Waktu yang satu ini tidak bisa diatur.
    git(dir, &["config", "core.trustctime", "false"]);
    stamp("b.txt");
    git(dir, &["update-index", "--refresh"]);
    stamp(".git/index");
    write(dir, "b.txt", "B\n");
    stamp("b.txt");
    write(dir, "src/c.rs", "longer\n");

    // Tidak lewat `message`: `git status` akan memperbarui area stage-nya, dan
    // yang diuji tidak terjadi lagi.
    assert_eq!(
        Proposal::new(dir).unwrap().plain_message(),
        "Update 2 files\n\n- Update b.txt\n- Update src/c.rs"
    );
}

/// Bila ada yang di-stage, hanya itu yang dibaca: bukan bagian lain dari file
/// yang sama, dan bukan file lain.
#[test]
fn only_what_is_staged_is_described() {
    let temp = three_files();
    let dir = temp.path();
    // Konfigurasi pengguna tidak ikut mengubahnya.
    git(dir, &["config", "color.ui", "always"]);
    git(dir, &["config", "diff.external", "false"]);
    write(dir, "a.txt", "ONE\ntwo\nthree\n");
    fs::write(dir.join("image.bin"), [0, 159, 146, 150, 0, 1]).unwrap();
    write(dir, "big.txt", "long line\n".repeat(20_000));
    git(dir, &["add", "a.txt", "image.bin", "big.txt"]);
    write(dir, "a.txt", "ONE\ntwo\nSECRET\n");
    write(dir, "b.txt", "SECRET\n");
    write(dir, "new.txt", "SECRET\n");

    let proposal = Proposal::new(dir).unwrap();
    assert_eq!(proposal.scope(), Scope::Staged);
    assert_eq!(
        message(dir).unwrap(),
        "Add 2 files, update 1 file\n\n- Update a.txt\n- Add big.txt\n- Add image.bin"
    );
    let details = proposal.details(dir).unwrap();
    for part in [
        "Changed files:\n- Update a.txt\n- Add big.txt\n- Add image.bin\n",
        "-one\n+ONE\n",
        "Binary files /dev/null and b/image.bin differ",
        "[the rest of this file is not shown]",
    ] {
        assert!(details.contains(part), "{part}: {details}");
    }
    assert!(!details.contains("SECRET") && !details.contains('\u{1b}'));
    assert!(details.len() < 10_000, "{}", details.len());
}

/// Submodule dan worktree menyimpan area stage-nya di tempat lain.
#[test]
fn works_in_a_worktree() {
    let temp = three_files();
    let other = TempDir::new().unwrap();
    let dir = other.path().join("other tree");
    let path = dir.to_str().unwrap();
    git(temp.path(), &["worktree", "add", "-qb", "other", path]);
    write(&dir, "a.txt", "edit\n");
    assert_eq!(message(&dir).unwrap(), "Update a.txt");
}

#[test]
fn protected_paths_block_both_sides_of_a_rename_but_not_local_messages() {
    for (from, to) in [(".env.local", "public"), ("public", ".env.local")] {
        let temp = repository(&[(from, b"sensitive value\n")]);
        let repo = temp.path();
        git(repo, &["mv", from, to]);
        let proposal = Proposal::new(repo).unwrap();
        assert!(Proposal::local(repo).unwrap().plain_message().contains(to));
        let reason = failure(proposal.details(repo));
        assert!(reason.contains("protected file"));
        assert!(!reason.contains("sensitive value"));
        let review = gitok_core::review(
            repo,
            gitok_core::Agent::Claude,
            &repo.join("missing-agent"),
            Scope::Staged,
            &gitok_core::Cancel::default(),
        );
        assert_eq!(review.unwrap_err(), reason);
    }
}

#[test]
fn attributes_limit_agent_access_to_the_selected_scope() {
    let temp = three_files();
    let repo = temp.path();
    write(repo, ".git/info/attributes", "src/** gitok-sensitive\n");
    write(repo, "src/c.rs", "private text\n");
    write(repo, "a.txt", "safe text\n");
    let all = Proposal::new(repo).unwrap();
    assert!(failure(all.details(repo)).contains("protected file"));
    git(repo, &["add", "a.txt"]);
    let staged = Proposal::new(repo).unwrap();
    let text = staged.details(repo).unwrap();
    assert!(text.contains("safe text"));
    assert!(!text.contains("private text") && !text.contains("src/c.rs"));
    write(
        repo,
        ".git/info/attributes",
        "*.txt gitok-sensitive=private\n",
    );
    assert!(failure(staged.details(repo)).contains("protected file"));
}

#[test]
fn a_linked_worktree_cannot_send_a_protected_file() {
    let temp = repository(&[("private.txt", b"protected\n")]);
    let repo = temp.path();
    let other = TempDir::new().unwrap();
    let folder = other.path().join("linked");
    git(
        repo,
        &["worktree", "add", "-b", "linked", folder.to_str().unwrap()],
    );
    write(repo, ".git/info/attributes", "*.txt gitok-sensitive\n");
    let trees = gitok_core::worktrees(repo, repo).unwrap();
    let linked = trees.entries.iter().find(|w| !w.is_main).unwrap();
    let error = gitok_core::edit_worktree_file(
        repo,
        linked,
        Path::new("private.txt"),
        "edit",
        gitok_core::Agent::Claude,
        &repo.join("missing-agent"),
        &gitok_core::Cancel::default(),
    )
    .unwrap_err();
    assert!(error.contains("protected file"), "{error}");
    assert_eq!(
        fs::read_to_string(folder.join("private.txt")).unwrap(),
        "protected\n"
    );
}
