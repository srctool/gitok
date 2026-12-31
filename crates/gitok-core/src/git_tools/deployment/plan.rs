//! Preview only committed content. Never run git-ftp in the source repository.
use super::{Destination, Transport};
use crate::{
    Cancel, GitError, environment, git,
    git_tools::{FTP, available, preview, temporary_directory},
    process,
};
use std::{fs, path::Path, process::Stdio, time::Duration};

const INVALID: &str =
    "Could not verify the deployment preview. Check git-ftp 1.6 and curl protocol support.";
const LIMIT: usize = 4 * 1024 * 1024;
const HOOK: &str = r#"#!/bin/sh
set -eu
printf '%s\0' "$2" "$3" "$4" > .git/plan
cat >> .git/plan
"#;

fn fail(message: &str) -> GitError {
    GitError::Failed(message.to_owned())
}

fn check(cancel: &Cancel) -> Result<(), GitError> {
    if cancel.is_requested() {
        return Err(fail("Deployment preview cancelled."));
    }
    Ok(())
}

pub(super) fn hash(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn read(repo: &Path, args: &[&str]) -> Result<String, GitError> {
    String::from_utf8(git::read(repo, args)?)
        .map(|s| s.trim_end_matches(['\r', '\n']).to_owned())
        .map_err(|_| fail(INVALID))
}

fn resolve(repo: &Path, revision: &str) -> Result<String, GitError> {
    let invalid = || fail("Choose a local commit, branch or tag in a SHA-1 repository.");
    if revision.is_empty() || revision.starts_with('-') || revision.chars().any(char::is_control) {
        return Err(invalid());
    }
    let id = read(
        repo,
        &[
            "--no-replace-objects",
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{revision}^{{commit}}"),
        ],
    )
    .map_err(|_| invalid())?;
    if !hash(&id) {
        return Err(invalid());
    }
    Ok(id)
}

impl Destination {
    pub fn endpoint(&self) -> Result<String, GitError> {
        let scheme = match self.transport {
            Transport::Sftp => "sftp",
            Transport::Ftps => "ftps",
            Transport::PlainFtp => "ftp",
        };
        // git-ftp 1.6 parses the hostname and writes paths into curl config.
        // Reject forms that it would truncate or reinterpret.
        if self.host.contains(':')
            || self.folder.contains("//")
            || !self
                .folder
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._~-".contains(&b))
            || self.folder == "/~"
            || self.folder.starts_with("/~/")
        {
            return Err(fail(
                "Use a hostname or IPv4 address and a simple absolute folder for git-ftp.",
            ));
        }
        let port = self.port.map(|p| format!(":{p}")).unwrap_or_default();
        Ok(format!(
            "{scheme}://{}{port}{}/",
            self.host,
            self.folder.trim_end_matches('/')
        ))
    }
}

fn valid_path(path: &str) -> bool {
    !path.starts_with("~/")
        && !path.chars().any(char::is_control)
        && !path.contains(['"', '\\', '%', '?'])
        && path
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && !part.eq_ignore_ascii_case(".git"))
        && ![".git-ftp-include", ".git-ftp.log", ".gitmodules"]
            .iter()
            .any(|name| path.eq_ignore_ascii_case(name))
}

fn validate_tree(repo: &Path, id: &str) -> Result<(), GitError> {
    let raw = git::read_up_to(
        repo,
        ["--no-replace-objects", "ls-tree", "-r", "-z", id],
        LIMIT,
        false,
    )?
    .ok_or_else(|| fail("The deployment file list is too large to review."))?;
    for item in raw.split(|&b| b == 0).filter(|item| !item.is_empty()) {
        let (meta, name) = std::str::from_utf8(item)
            .ok()
            .and_then(|s| s.split_once('\t'))
            .ok_or_else(|| fail(INVALID))?;
        if !(meta.starts_with("100644 blob ") || meta.starts_with("100755 blob "))
            || !valid_path(name)
        {
            return Err(fail(
                "Preview requires regular files, safe UTF-8 paths and no submodules, .git-ftp.log or .git-ftp-include.",
            ));
        }
    }
    Ok(())
}

// Separate HOME even from the checkout. A committed .gitconfig, .netrc or
// .curlrc must never configure the preview. Do not inherit relative PATH entries.
fn run(
    program: &Path,
    dir: &Path,
    home: &Path,
    args: &[&str],
    cancel: &Cancel,
) -> Result<(), GitError> {
    check(cancel)?;
    let private = home.to_str().ok_or_else(|| fail(INVALID))?;
    let search = environment::path()
        .map(ToOwned::to_owned)
        .or_else(|| std::env::var_os("PATH"))
        .unwrap_or_default();
    let path = std::env::join_paths(std::env::split_paths(&search).filter(|p| p.is_absolute()))
        .map_err(|_| fail(INVALID))?;
    let mut cmd = preview::command(
        program,
        dir,
        &[
            ("HOME", private),
            ("USERPROFILE", private),
            ("XDG_CONFIG_HOME", private),
            ("CURL_HOME", private),
            ("TMPDIR", private),
            ("TEMP", private),
            ("TMP", private),
            ("PATH", path.to_str().ok_or_else(|| fail(INVALID))?),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            (
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            ),
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GIT_ALLOW_PROTOCOL", ""),
            ("GIT_NO_LAZY_FETCH", "1"),
        ],
    );
    cmd.args(args).stdin(Stdio::null());
    environment::detach(&mut cmd);
    environment::own_group(&mut cmd);
    let result = process::run(cmd, &[], Some(cancel), Some(Duration::from_secs(60)))
        .map_err(|_| fail(INVALID))?;
    check(cancel)?;
    if result.timed_out || !result.output.status.success() {
        return Err(fail(INVALID));
    }
    Ok(())
}

fn snapshot(
    repo: &Path,
    dir: &Path,
    home: &Path,
    id: &str,
    cancel: &Cancel,
) -> Result<(), GitError> {
    let objects = read(
        repo,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "objects",
        ],
    )?;
    if !Path::new(&objects).is_absolute() || objects.contains(['\r', '\n']) {
        return Err(fail(INVALID));
    }
    let git = available("git", repo).ok_or(GitError::NotInstalled)?;
    run(
        &git,
        dir,
        home,
        &[
            "init",
            "-q",
            "--template=",
            "--object-format=sha1",
            "-b",
            "preview",
        ],
        cancel,
    )?;
    fs::write(
        dir.join(".git/objects/info/alternates"),
        format!("{objects}\n"),
    )
    .map_err(|_| fail(INVALID))?;
    run(
        &git,
        dir,
        home,
        &["checkout", "--detach", "--force", id],
        cancel,
    )?;
    let hooks = dir.join(".git/hooks");
    fs::create_dir_all(&hooks).map_err(|_| fail(INVALID))?;
    let hook = hooks.join("pre-ftp-push");
    fs::write(&hook, HOOK).map_err(|_| fail(INVALID))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o700)).map_err(|_| fail(INVALID))?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub destination: Destination,
    pub revision: String,
    pub previous: Option<String>,
    pub uploads: Vec<String>,
    pub deletions: Vec<String>,
}

impl Plan {
    /// The previous revision is the exact contents of the server's .git-ftp.log.
    /// None means the user explicitly selected a first upload.
    pub fn preview(
        repo: &Path,
        tool: &Path,
        destination: &Destination,
        revision: &str,
        previous: Option<&str>,
        cancel: &Cancel,
    ) -> Result<Self, GitError> {
        Self::prepare(repo, tool, destination, revision, previous, cancel).map(|(plan, _)| plan)
    }

    pub(super) fn prepare(
        repo: &Path,
        tool: &Path,
        destination: &Destination,
        revision: &str,
        previous: Option<&str>,
        cancel: &Cancel,
    ) -> Result<(Self, tempfile::TempDir), GitError> {
        git::offline(|| {
            check(cancel)?;
            let url = destination.endpoint()?;
            let id = resolve(repo, revision.trim())?;
            if let Some(base) = previous {
                if !hash(base) || resolve(repo, base).as_deref().ok() != Some(base) {
                    return Err(fail(
                        "The last deployed commit must be a full SHA-1 available locally.",
                    ));
                }
                validate_tree(repo, base)?;
            }
            validate_tree(repo, &id)?;
            if available(FTP, repo).as_deref() != Some(tool) {
                return Err(fail("git-ftp is missing or moved. Check Git Tools."));
            }
            let mut plan = Self {
                destination: destination.clone(),
                revision: id,
                previous: previous.map(str::to_owned),
                uploads: Vec::new(),
                deletions: Vec::new(),
            };
            let temp = temporary_directory().map_err(|_| fail(INVALID))?;
            if previous == Some(&plan.revision) {
                return Ok((plan, temp));
            }
            let dir = temp.path().join("tree");
            fs::create_dir(&dir).map_err(|_| fail(INVALID))?;
            snapshot(repo, &dir, temp.path(), &plan.revision, cancel)?;
            // Even "init --dry-run" can create remote directories. Supplying
            // --commit skips the marker download, --all selects all tracked files.
            let mut args = vec![
                "push",
                "--dry-run",
                "--commit",
                previous.unwrap_or(&plan.revision),
            ];
            if previous.is_none() {
                args.push("--all");
            }
            args.push(&url);
            run(tool, &dir, temp.path(), &args, cancel)?;
            let file = dir.join(".git/plan");
            if fs::metadata(&file).map_err(|_| fail(INVALID))?.len() > LIMIT as u64 {
                return Err(fail("The deployment file list is too large to review."));
            }
            plan.parse(&fs::read_to_string(file).map_err(|_| fail(INVALID))?, &url)?;
            Ok((plan, temp))
        })
    }

    fn parse(&mut self, raw: &str, url: &str) -> Result<(), GitError> {
        let mut fields = raw
            .strip_suffix('\0')
            .ok_or_else(|| fail(INVALID))?
            .split('\0');
        if fields.next() != Some(url)
            || fields.next() != Some(&self.revision)
            || fields.next() != Some(self.previous.as_deref().unwrap_or(&self.revision))
        {
            return Err(fail(INVALID));
        }
        for field in fields {
            let (action, path) = field
                .split_once(' ')
                .filter(|(_, path)| valid_path(path))
                .ok_or_else(|| fail(INVALID))?;
            match action {
                "A" => self.uploads.push(path.to_owned()),
                "D" if self.previous.is_some() => self.deletions.push(path.to_owned()),
                _ => return Err(fail(INVALID)),
            }
        }
        Ok(())
    }
}
