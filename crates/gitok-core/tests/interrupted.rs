//! Membatalkan git yang sedang berjalan, dan membuka repo setelah Gitok atau
//! git berhenti mendadak.

mod common;

use std::{
    fs::{self, File},
    path::Path,
    thread,
    time::{Duration, Instant, SystemTime},
};

use common::{Remotes, commit, git, hook, push, repository, save, status, write};
use gitok_core::{Cancel, GitError, pull, stage};

const PATIENCE: Duration = Duration::from_secs(30);

fn wait_for(what: &str, ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < PATIENCE, "timed out: {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn head(dir: &Path) -> String {
    git(dir, &["rev-parse", "HEAD"])
}

fn count(dir: &Path) -> String {
    git(dir, &["rev-list", "--count", "HEAD"])
}

/// Hook yang menandai bahwa ia sudah dimulai, lalu menunggu.
fn slow_hook(path: &Path, mark: &Path) {
    let mark = mark.to_str().unwrap().replace('\\', "/");
    hook(path, &format!("touch '{mark}'\nsleep 30"));
}

/// Jalankan `act`, lalu batalkan begitu `mark` muncul.
fn cancel_after<T: Send>(
    mark: &Path,
    act: impl FnOnce(&Cancel) -> Result<T, GitError> + Send,
) -> Result<T, GitError> {
    let cancel = Cancel::default();
    let start = Instant::now();
    let result = thread::scope(|scope| {
        let work = scope.spawn(|| act(&cancel));
        wait_for("hook started", || mark.exists());
        assert!(cancel.request());
        work.join().unwrap()
    });
    assert!(start.elapsed() < PATIENCE, "did not actually stop");
    result
}

#[test]
fn a_cancelled_push_can_be_repeated() {
    let remotes = Remotes::new(&["app"]);
    let (dir, _) = remotes.pair("app");
    save(&dir, "b.txt", "b\n");
    let mark = remotes.path().join("start");
    let pre_push = dir.join(".git/hooks/pre-push");
    slow_hook(&pre_push, &mark);
    let target = status(&dir).branch.push_target().unwrap();

    let result = cancel_after(&mark, |cancel| gitok_core::push(&dir, &target, cancel));
    let Err(GitError::Cancelled(effect)) = result else {
        panic!("{result:?}");
    };
    assert!(effect.contains("may already have received it"), "{effect}");
    assert_eq!(status(&dir).branch.ahead, 1);

    fs::remove_file(pre_push).unwrap();
    push(&dir).unwrap();
    assert_eq!(status(&dir).branch.ahead, 0);
}

#[test]
fn a_pull_is_only_cancelled_before_files_change() {
    let remotes = Remotes::new(&["app"]);
    let (first, second) = remotes.pair("app");
    save(&first, "b.txt", "new\n");
    push(&first).unwrap();
    let before = head(&second);

    let cancel = Cancel::default();
    assert!(cancel.request());
    let result = pull(&second, "main", None, &cancel);
    assert!(matches!(result, Err(GitError::Cancelled(_))), "{result:?}");
    assert_eq!(head(&second), before);
    assert!(!second.join("b.txt").exists());

    let cancel = Cancel::default();
    pull(&second, "main", None, &cancel).unwrap();
    assert!(!cancel.request(), "already finished, too late to cancel");
    assert!(second.join("b.txt").exists());
}

#[test]
fn a_command_that_was_cancelled_while_waiting_never_starts() {
    let remotes = Remotes::new(&["app"]);
    let (dir, _) = remotes.pair("app");
    save(&dir, "b.txt", "b\n");
    let mark = remotes.path().join("start");
    slow_hook(&dir.join(".git/hooks/pre-push"), &mark);
    let target = status(&dir).branch.push_target().unwrap();
    let cancel = Cancel::default();
    assert!(cancel.request());
    let result = gitok_core::push(&dir, &target, &cancel);
    assert!(matches!(result, Err(GitError::Cancelled(_))), "{result:?}");
    assert!(!mark.exists());
}

/// Kunci yang ditinggalkan komputer yang mati mendadak.
#[test]
fn a_lock_that_was_left_behind_is_shown_and_never_removed() {
    let temp = repository(&[("a.txt", b"initial\n")]);
    let dir = temp.path();
    write(dir, "a.txt", "edit\n");
    let lock = dir.join(".git/index.lock");
    let file = File::create(&lock).unwrap();
    // Yang baru saja dibuat biasanya milik git yang masih bekerja.
    assert_eq!(status(dir).lock, None);
    let long_ago = SystemTime::now() - Duration::from_secs(60);
    file.set_modified(long_ago).unwrap();
    drop(file);

    let shown = status(dir);
    assert!(shown.lock.as_ref().unwrap().ends_with(".git/index.lock"));
    assert_eq!(shown.unstaged.len(), 1);
    let reason = stage(dir, &shown.unstaged).unwrap_err().to_string();
    assert!(reason.contains("index.lock"), "{reason}");
    assert!(lock.exists());
    fs::remove_file(lock).unwrap();
    stage(dir, &shown.unstaged).unwrap();
    assert_eq!(status(dir).lock, None);
}

#[test]
fn a_program_left_running_by_a_hook_is_not_waited_for() {
    let temp = repository(&[("a.txt", b"initial\n")]);
    let dir = temp.path();
    hook(
        &dir.join(".git/hooks/post-commit"),
        "echo finished >&2\nsleep 20 &",
    );
    write(dir, "a.txt", "edit\n");
    stage(dir, &status(dir).unstaged).unwrap();
    let start = Instant::now();
    commit(dir, "with a background process").unwrap();
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(count(dir), "2");
}

/// Berhenti dengan halus lewat sinyal, dan mematikan Gitok selagi git berjalan.
#[cfg(unix)]
mod unix {
    use super::*;
    use common::NoTrash;
    use gitok_core::discard;
    use std::{
        os::unix::process::CommandExt as _,
        path::PathBuf,
        process::{Child, Command},
    };

    #[test]
    fn a_cancelled_commit_keeps_everything_staged() {
        let temp = repository(&[("a.txt", b"initial\n")]);
        let dir = temp.path();
        let mark = dir.join(".git/start");
        let pre_commit = dir.join(".git/hooks/pre-commit");
        slow_hook(&pre_commit, &mark);
        write(dir, "a.txt", "edit\n");
        stage(dir, &status(dir).unstaged).unwrap();
        let before = status(dir);

        let result = cancel_after(&mark, |cancel| {
            gitok_core::commit(dir, "cancelled", None, cancel)
        });
        assert!(matches!(result, Err(GitError::Cancelled(_))), "{result:?}");
        assert_eq!(status(dir), before);
        assert!(!dir.join(".git/index.lock").exists());

        fs::remove_file(pre_commit).unwrap();
        commit(dir, "now succeeds").unwrap();
        assert_eq!(count(dir), "2");
    }

    /// Commit-nya sudah ada saat hook sesudahnya dihentikan.
    #[test]
    fn a_commit_that_was_already_made_is_not_called_cancelled() {
        let temp = repository(&[("a.txt", b"initial\n")]);
        let dir = temp.path();
        let mark = dir.join(".git/start");
        slow_hook(&dir.join(".git/hooks/post-commit"), &mark);
        write(dir, "a.txt", "edit\n");
        stage(dir, &status(dir).unstaged).unwrap();
        let result = cancel_after(&mark, |cancel| {
            gitok_core::commit(dir, "already done", None, cancel)
        });
        let latest = git(dir, &["log", "-1", "--format=%h"]);
        assert_eq!(result, Ok(Some(latest.trim().to_owned())));
        assert_eq!(count(dir), "2");
        assert!(status(dir).is_clean());
    }

    #[test]
    fn a_stubborn_hook_is_stopped_in_the_end() {
        let temp = repository(&[("a.txt", b"initial\n")]);
        let dir = temp.path();
        let mark = dir.join(".git/start");
        hook(
            &dir.join(".git/hooks/pre-commit"),
            &format!(
                "trap '' TERM\necho $$ > '{0}.pid'\ntouch '{0}'\nsleep 60; sleep 60",
                mark.display()
            ),
        );
        write(dir, "a.txt", "edit\n");
        stage(dir, &status(dir).unstaged).unwrap();
        let result = cancel_after(&mark, |cancel| {
            gitok_core::commit(dir, "cancelled", None, cancel)
        });
        assert!(matches!(result, Err(GitError::Cancelled(_))), "{result:?}");
        assert_eq!(count(dir), "1");
        // Bukan hanya git-nya: hook yang tertinggal masih bisa mengubah file.
        let hook = fs::read_to_string(dir.join(".git/start.pid")).unwrap();
        wait_for("hook stopped", || {
            let alive = Command::new("kill").args(["-0", hook.trim()]).output();
            !alive.unwrap().status.success()
        });
    }

    /// Dijalankan sebagai "Gitok" di proses sendiri, supaya bisa dimatikan.
    #[test]
    #[ignore = "invoked by a different test in this file"]
    fn gitok() {
        let Some(dir) = std::env::var_os("GITOK_TEST_REPO").map(PathBuf::from) else {
            return;
        };
        match std::env::var("GITOK_TEST_STEP").unwrap().as_str() {
            "commit" => drop(commit(&dir, &message())),
            "push" => drop(push(&dir)),
            "discard" => {
                let mut changes = status(&dir).unstaged;
                changes.retain(|change| !change.path.ends_with(KEPT));
                drop(discard(&dir, &changes, &NoTrash));
            }
            step => panic!("{step}"),
        }
    }

    const KEPT: &str = "important.txt";

    /// Lebih besar dari yang muat di pipa.
    fn message() -> String {
        format!("Title\n\n{}\nend", "long content\n".repeat(20_000))
    }

    /// Matikan Gitok begitu `mark` muncul, tanpa menyentuh git-nya.
    fn die_during(step: &str, dir: &Path, path: Option<&Path>, mark: &Path) {
        let mut gitok = Command::new(std::env::current_exe().unwrap());
        gitok
            .args(["--ignored", "--exact", "unix::gitok"])
            .env("GITOK_TEST_REPO", dir)
            .env("GITOK_TEST_STEP", step)
            // Tanpa ini PATH dicari lewat shell login.
            .env("TERM", "dumb")
            .process_group(0);
        if let Some(tools) = path {
            let all = std::env::var("PATH").unwrap();
            gitok.env("PATH", format!("{}:{all}", tools.display()));
        }
        let mut gitok: Child = gitok.spawn().unwrap();
        wait_for("git is running", || mark.exists());
        // Yang ditulis lewat pipa sempat mengisinya sampai penuh.
        thread::sleep(Duration::from_millis(300));
        gitok.kill().unwrap();
        gitok.wait().unwrap();
    }

    #[test]
    fn a_commit_outlives_gitok_and_is_whole() {
        let temp = repository(&[("a.txt", b"initial\n")]);
        let dir = temp.path();
        let mark = dir.join(".git/start");
        hook(
            &dir.join(".git/hooks/pre-commit"),
            &format!("touch '{}'\nsleep 2", mark.display()),
        );
        write(dir, "a.txt", "edit\n");
        stage(dir, &status(dir).unstaged).unwrap();
        die_during("commit", dir, None, &mark);

        // Belum selesai: yang terlihat adalah keadaan sebelum commit.
        let reopened = status(dir);
        assert_eq!((reopened.staged.len(), count(dir).as_str()), (1, "1"));
        wait_for("commit finished", || count(dir) == "2");
        assert!(status(dir).is_clean());
        assert_eq!(git(dir, &["log", "-1", "--format=%B"]), message());
        // Tidak ada yang mengulangnya.
        thread::sleep(Duration::from_millis(500));
        assert_eq!(count(dir), "2");
    }

    #[test]
    fn an_interrupted_push_is_not_repeated_or_lost() {
        let remotes = Remotes::new(&["app"]);
        let (dir, _) = remotes.pair("app");
        save(&dir, "b.txt", "b\n");
        let mark = remotes.path().join("start");
        let pre_push = dir.join(".git/hooks/pre-push");
        hook(
            &pre_push,
            &format!("touch '{}'\nsleep 1\nexit 1", mark.display()),
        );
        die_during("push", &dir, None, &mark);
        thread::sleep(Duration::from_millis(1500));
        let reopened = status(&dir);
        assert_eq!((reopened.branch.ahead, reopened.lock), (1, None));
        fs::remove_file(pre_push).unwrap();
        push(&dir).unwrap();
        assert_eq!(status(&dir).branch.ahead, 0);
    }

    /// Daftar path yang terpotong pernah berakhir dengan nama foldernya, dan
    /// git mengembalikan seluruh isi folder itu.
    #[test]
    fn a_discard_never_reaches_files_that_were_not_chosen() {
        const FOLDER: &str = "folder-with-a-long-name-01";
        // Panjangnya dipilih supaya potongan 64 KB berakhir tepat di nama
        // foldernya: 65536 = 601 x 109 + 27.
        let names = (0..1500)
            .map(|index| format!("{FOLDER}/{index:05}-{}.txt", "x".repeat(71)))
            .collect::<Vec<_>>();
        assert_eq!(names[0].len() + 1, 109);
        assert_eq!(65536 % 109, FOLDER.len() + 1);
        let kept = format!("{FOLDER}/{KEPT}");
        let mut files = vec![(kept.as_str(), &b"initial\n"[..])];
        files.extend(names.iter().map(|name| (name.as_str(), &b"initial\n"[..])));
        let temp = repository(&files);
        let dir = temp.path();
        for (name, _) in &files {
            write(dir, name, "edit\n");
        }

        // Git yang lambat membaca, supaya Gitok sempat mati lebih dulu.
        let tools = tempfile::TempDir::new().unwrap();
        let mark = tools.path().join("start");
        let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|folder| folder.join("git"))
            .find(|file| file.is_file())
            .unwrap();
        hook(
            &tools.path().join("git"),
            &format!(
                "case \" $* \" in *' restore '*) touch '{}'; sleep 1;; esac\nexec '{}' \"$@\"",
                mark.display(),
                real.display()
            ),
        );
        die_during("discard", dir, Some(tools.path()), &mark);
        wait_for("discard finished", || {
            // Yang tersisa hanya yang tidak dipilih.
            status(dir).unstaged.len() <= 1
        });
        thread::sleep(Duration::from_millis(200));
        assert_eq!(fs::read(dir.join(&kept)).unwrap(), b"edit\n");
    }
}

#[test]
fn a_corrupt_index_is_not_rebuilt_and_the_new_edit_survives() {
    let repo = repository(&[("a.txt", b"initial\n")]);
    let dir = repo.path();
    let before = head(dir);
    write(dir, "a.txt", "preview\n");
    let shown = status(dir);
    write(dir, "a.txt", "later edit\n");
    let index = dir.join(".git/index");
    let broken = b"damaged";
    fs::write(&index, broken).unwrap();
    assert!(stage(dir, &shown.unstaged).is_err());
    assert_eq!(fs::read(&index).unwrap(), broken);
    assert_eq!(head(dir), before);
    assert_eq!(
        fs::read_to_string(dir.join("a.txt")).unwrap(),
        "later edit\n"
    );
}

#[test]
fn an_unknown_hook_error_keeps_its_reason_without_exposing_credentials() {
    let repo = repository(&[("a.txt", b"initial\n")]);
    let dir = repo.path();
    let before = head(dir);
    write(dir, "a.txt", "change\n");
    stage(dir, &status(dir).unstaged).unwrap();
    hook(
        &dir.join(".git/hooks/pre-commit"),
        r#"echo 'E123: validasi gagal /home/privat/project/file.txt' >&2
echo 'https://name:dummy_password@example.invalid/repo' >&2
echo 'Authorization: Bearer dummy_key' >&2
echo 'GH_TOKEN=ghp_dummy_value' >&2
exit 1"#,
    );
    let error = commit(dir, "not committed").unwrap_err();
    let diagnostic = format!("{error:?} {error}");
    for secret in ["dummy_password", "dummy_key", "dummy_value", "privat"] {
        assert!(!diagnostic.contains(secret), "{diagnostic}");
    }
    assert!(diagnostic.contains("E123: validasi gagal"));
    assert!(!diagnostic.contains("credential helper"));
    assert_eq!(head(dir), before);
    assert_eq!(status(dir).staged.len(), 1);
}
