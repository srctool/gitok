//! Program git pilihan pengguna dipakai semua perintah.

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use common::Remotes;

// Pemilihan Git berlaku untuk seluruh proses tes.
static PROGRAM: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn script(folder: &Path, name: &str, unix: &str, windows: &str) -> PathBuf {
    if cfg!(windows) {
        let program = folder.join(format!("{name}.cmd"));
        fs::write(&program, windows.replace('\n', "\r\n")).unwrap();
        program
    } else {
        let program = folder.join(name);
        // Ditulis oleh proses lain: Linux menolak menjalankan program yang masih
        // terbuka untuk ditulis.
        let write = Command::new("/bin/sh")
            .args(["-c", r#"printf '%s' "$2" > "$1"; chmod 755 "$1""#, "sh"])
            .arg(&program)
            .arg(unix)
            .status();
        assert!(write.unwrap().success());
        program
    }
}

#[test]
fn every_command_uses_the_chosen_git_program() {
    let _guard = PROGRAM.lock().unwrap();
    let remotes = Remotes::new(&["app"]);
    let (repo, _) = remotes.pair("app");
    let folder = remotes.path();
    let real = gitok_core::find_program("git").unwrap();
    let log = folder.join("calls.txt");
    let wrapper = script(
        &folder,
        "my git",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexec '{}' \"$@\"\n",
            log.display(),
            real.display()
        ),
        &format!(
            "@echo off\necho %*>> \"{}\"\n\"{}\" %*\n",
            log.display(),
            real.display()
        ),
    );

    assert!(gitok_core::git_version(Path::new("git")).is_err());
    let version = gitok_core::git_version(&wrapper).unwrap();
    assert!(version.starts_with("git version"), "{version}");
    let not_git = script(
        &folder,
        "other",
        "#!/bin/sh\necho hello\n",
        "@echo off\necho hello\n",
    );
    let error = gitok_core::git_version(&not_git).unwrap_err().to_string();
    assert!(error.contains("is not Git"), "{error}");
    let error = gitok_core::git_version(&folder.join("missing"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("could not be run"), "{error}");

    gitok_core::set_git_program(Some(wrapper));
    let entries = gitok_core::remotes(&repo).unwrap();
    assert_eq!(entries.len(), 1);
    gitok_core::add_remote(&repo, "backup", "https://example.org/backup.git").unwrap();
    let called = fs::read_to_string(&log).unwrap();
    assert!(called.contains("remote -v"), "{called}");
    assert!(called.contains("remote add"), "{called}");
    assert_eq!(common::status(&repo).branch.label(), "main");

    gitok_core::set_git_program(None);
    assert_eq!(gitok_core::remotes(&repo).unwrap().len(), 2);
}

#[test]
fn probing_a_saved_path_distinguishes_missing_invalid_old_and_current_git() {
    let dir = tempfile::tempdir().unwrap();
    let check = |program: PathBuf| gitok_core::probe_git(Some(program), true);
    assert!(
        check(dir.path().join("moved"))
            .unwrap_err()
            .to_string()
            .contains("no longer exists")
    );
    let wrong = script(
        dir.path(),
        "wrong",
        "#!/bin/sh\necho hello\n",
        "@echo hello\n",
    );
    assert!(check(wrong).unwrap_err().to_string().contains("is not Git"));
    for (version, supported) in [
        ("2.22.3", false),
        ("2.37.9", false),
        ("2.38.0", true),
        ("2.38.1 (Apple Git-145)", true),
        ("3.0.0", true),
        ("2.48.2.windows.1", true),
    ] {
        let file = script(
            dir.path(),
            version.split_whitespace().next().unwrap(),
            &format!("#!/bin/sh\necho 'git version {version}'\n"),
            &format!("@echo git version {version}\n"),
        );
        let result = check(file.clone());
        if supported {
            let program = result.unwrap();
            assert_eq!(program.path, file);
            assert_eq!(program.version, format!("git version {version}"));
        } else {
            let error = result.unwrap_err().to_string();
            assert!(
                error.contains("Git 2.38") && error.contains(version),
                "{error}"
            );
        }
    }
    #[cfg(unix)]
    {
        let denied = dir.path().join("denied");
        fs::write(&denied, "no execute permission").unwrap();
        assert!(
            check(denied)
                .unwrap_err()
                .to_string()
                .contains("could not be run")
        );
    }
}

#[test]
fn a_failed_index_write_keeps_the_index_and_working_file() {
    let _guard = PROGRAM.lock().unwrap();
    let repo = common::repository(&[("a.txt", b"initial\n")]);
    let tools = tempfile::tempdir().unwrap();
    common::write(repo.path(), "a.txt", "edited\n");
    let preview = common::status(repo.path()).unstaged;
    let index = repo.path().join(".git/index");
    let original = fs::read(&index).unwrap();
    for (i, reason) in ["No space left on device", "Permiso denegado"]
        .iter()
        .enumerate()
    {
        let message = format!("fatal: .git/index: {reason}");
        let fake = script(
            tools.path(),
            &format!("git-{i}"),
            &format!("#!/bin/sh\ncat >/dev/null\necho '{message}' >&2\nexit 1\n"),
            &format!("@echo off\necho {message} >&2\nexit /b 1\n"),
        );
        gitok_core::set_git_program(Some(fake));
        let result = gitok_core::stage(repo.path(), &preview);
        gitok_core::set_git_program(None);
        let error = result.unwrap_err().to_string();
        assert_eq!(error, message);
        assert_eq!(fs::read(&index).unwrap(), original);
        assert_eq!(fs::read(repo.path().join("a.txt")).unwrap(), b"edited\n");
        assert!(common::status(repo.path()).staged.is_empty());
    }
}

#[test]
fn a_partial_write_reports_only_confirmed_results_and_preserves_the_rest() {
    let _guard = PROGRAM.lock().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let real = gitok_core::find_program("git").unwrap();
    for (i, (op, reason)) in [
        ("add", "No space left on device"),
        ("restore", "Permission denied"),
    ]
    .into_iter()
    .enumerate()
    {
        let repo =
            common::repository(&[("a", b"original"), ("b", b"original"), ("c", b"original")]);
        let dir = repo.path();
        let before = common::git(dir, &["rev-parse", "HEAD"]);
        for path in ["a", "b", "c"] {
            common::write(dir, path, "edited");
        }
        let status = common::status(dir);
        let context = gitok_core::health::OperationContext::capture(dir, &status.branch, None);
        let changes = status.unstaged;
        let git = real.display();
        let fake = script(
            tools.path(),
            &format!("partial-{i}"),
            &format!(
                r#"#!/bin/sh
if [ "$4" = --literal-pathspecs ] && [ "$5" = {op} ]; then
    cat >/dev/null
    '{git}' -C "$3" {op} -- a || exit 1
    printf truncated > "$3/b"
    echo 'fatal: {reason}' >&2
    exit 1
fi
exec '{git}' "$@"
"#
            ),
            &format!(
                r#"@echo off
if "%~4"=="--literal-pathspecs" if "%~5"=="{op}" (
    "{git}" -C "%~3" {op} -- a
    echo truncated>"%~3/b"
    echo fatal: {reason} >&2
    exit /b 1
)
"{git}" %*
"#
            ),
        );
        gitok_core::set_git_program(Some(fake));
        let result = if op == "add" {
            gitok_core::stage(dir, &changes)
        } else {
            gitok_core::discard(dir, &changes, &common::NoTrash)
        };
        gitok_core::set_git_program(None);
        use gitok_core::health::{CommandResult, FileProgress, Outcome};
        let failure = result.unwrap_err();
        let report = context.diagnose(CommandResult::Failed(&failure), 0);
        assert_eq!(report.outcome, Outcome::Partial);
        assert_eq!(
            report.files,
            Some(FileProgress {
                completed: 1,
                remaining: 1,
                unverified: 1
            })
        );
        let error = failure.to_string();
        assert_eq!(common::git(dir, &["rev-parse", "HEAD"]), before);
        assert_eq!(fs::read(dir.join("c")).unwrap(), b"edited");
        assert!(fs::read(dir.join("b")).unwrap().starts_with(b"truncated"));
        let expected = if op == "add" {
            "Staged: a."
        } else {
            "Restored: a."
        };
        assert!(
            error.contains(reason)
                && error.contains(expected)
                && error.contains("Unverified: b.")
                && error.contains("c."),
            "{error}"
        );
    }
}

#[test]
fn remote_access_diagnostics_are_specific_and_redact_secrets() {
    use gitok_core::health::AccessProblem::*;
    let _guard = PROGRAM.lock().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let repo = common::repository(&[("a.txt", b"base")]);
    let context = gitok_core::health::OperationContext::capture(
        repo.path(),
        &common::status(repo.path()).branch,
        None,
    );
    for (i, (stderr, expected)) in [
        (
            "fatal: unable to access origin: Could not resolve host: offline.invalid",
            Some(Connection),
        ),
        ("remote: Token has expired", Some(ExpiredCredential)),
        (
            "fatal: Authentication failed for origin",
            Some(Authentication),
        ),
        (
            "git@example.org: Permission denied (publickey).",
            Some(SshKey),
        ),
        ("Host key verification failed.", Some(HostKey)),
        (
            "remote: Write access to repository not granted.",
            Some(WriteDenied),
        ),
        (
            "remote: GH013: Repository rule violations found",
            Some(BranchRule),
        ),
        (
            "fatal: unable to access origin: The requested URL returned error: 403",
            None,
        ),
        ("remote: custom validation declined", None),
        ("local protected branch rule", None),
        ("remote: review the protected branch documentation", None),
        ("fatal: local file: Permission denied", None),
    ]
    .into_iter()
    .enumerate()
    {
        let secret = "https://name:dummy_secret@example.invalid/project";
        let fake = script(
            tools.path(),
            &format!("remote-{i}"),
            &format!("#!/bin/sh\necho '{stderr}' >&2\necho '{secret}' >&2\nexit 1\n"),
            &format!("@echo off\necho {stderr} 1>&2\necho {secret} 1>&2\nexit /b 1\n"),
        );
        gitok_core::set_git_program(Some(fake));
        let result = common::fetch(repo.path());
        gitok_core::set_git_program(None);
        let error = result.unwrap_err();
        let report = context.diagnose(gitok_core::health::CommandResult::Failed(&error), 0);
        assert_eq!(report.access, expected, "{stderr}");
        assert_eq!(report.outcome, gitok_core::health::Outcome::Unknown);
        assert!(!format!("{report:?} {error:?}").contains("dummy_secret"));
        let detail = report.detail.unwrap();
        assert!(detail.contains(stderr), "{detail}");
        if let Some(problem) = expected {
            assert!(detail.starts_with(problem.advice()), "{detail}");
        } else {
            assert!(detail.starts_with(stderr), "{detail}");
        }
    }
}
