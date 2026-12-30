//! User-invoked LFS operations. Never run install, uninstall, checkout or pull.
use crate::{
    GitError, RemoteEntry, RepoStatus, WorktreeGuard, environment, git, git_tools, process, remotes,
};
use serde::Deserialize;
use std::{
    fs,
    path::{Component, Path, PathBuf},
    process::Stdio,
    time::Duration,
};

#[derive(Deserialize)]
pub struct File {
    pub name: String,
    pub size: u64,
    pub checkout: bool,
    pub downloaded: bool,
}
#[derive(Deserialize)]
struct Files {
    files: Option<Vec<File>>,
}

fn error(s: impl ToString) -> GitError {
    GitError::Failed(s.to_string())
}
fn changed() -> GitError {
    error("The repository, LFS settings or selection changed. Review again.")
}

fn run(repo: &Path, approved: &Path, args: &[&str]) -> Result<Vec<u8>, GitError> {
    // Even 'track' without arguments can install hooks. Give LFS a disposable
    // hooks directory for every invocation, including reads and dry runs.
    let hooks = tempfile::tempdir().map_err(error)?;
    let mut cmd = environment::program_command(approved);
    cmd.current_dir(repo)
        .args(args)
        .stdin(Stdio::null())
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_PREFIX")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env("GIT_CONFIG_COUNT", "2")
        .env("GIT_CONFIG_KEY_0", "core.hooksPath")
        .env("GIT_CONFIG_VALUE_0", hooks.path())
        .env("GIT_CONFIG_KEY_1", "lfs.fetchrecentalways")
        .env("GIT_CONFIG_VALUE_1", "false")
        .env("GIT_TERMINAL_PROMPT", "0");
    if let Some(path) = environment::path() {
        cmd.env("PATH", path);
    }
    environment::detach(&mut cmd);
    environment::own_group(&mut cmd);
    let timeout = if args.first() == Some(&"fetch") {
        300
    } else {
        30
    };
    let result = process::run(cmd, &[], None, Some(Duration::from_secs(timeout))).map_err(error)?;
    if result.timed_out {
        return Err(error(
            "Git LFS timed out. Review local state before retrying.",
        ));
    }
    if !result.output.status.success() {
        return Err(error(
            "Git LFS could not complete this operation. Check the installation, filters and remote access.",
        ));
    }
    Ok(result.output.stdout)
}

fn attributes(repo: &Path) -> Result<Option<Vec<u8>>, GitError> {
    let path = repo.join(".gitattributes");
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Ok(m) if m.is_file() && m.len() <= 1024 * 1024 => fs::read(path).map(Some).map_err(error),
        _ => Err(error(
            "Review .gitattributes manually. It is linked, unavailable or exceeds 1 MiB.",
        )),
    }
}

fn endpoints(repo: &Path, program: &Path) -> Result<Vec<String>, GitError> {
    let raw = run(repo, program, &["env"])?;
    Ok(String::from_utf8_lossy(&raw)
        .lines()
        .filter(|line| line.starts_with("Endpoint"))
        .map(str::to_owned)
        .collect())
}

fn available(repo: &Path, program: &Path) -> Result<(), GitError> {
    if git_tools::available(git_tools::LFS, repo).as_deref() != Some(program) {
        return Err(error(
            "Git LFS is missing or moved. Check its installation in Git Tools.",
        ));
    }
    Ok(())
}

pub struct Status {
    root: PathBuf,
    guard: WorktreeGuard,
    program: PathBuf,
    pub patterns: String,
    pub files: Vec<File>,
    pub head: Option<String>,
    remotes: Vec<RemoteEntry>,
    endpoints: Vec<String>,
    attributes: Option<Vec<u8>>,
}

#[derive(Clone)]
pub enum Operation {
    Track(String),
    Fetch(usize),
}

impl Status {
    pub fn read(repo: &Path, program: &Path) -> Result<Self, GitError> {
        available(repo, program)?;
        let guard = WorktreeGuard::capture(repo).ok_or_else(changed)?;
        let head = RepoStatus::read_at_root(repo)?.branch.oid;
        let attrs = attributes(repo)?;
        let patterns = run(repo, program, &["track"])?;
        let data = run(repo, program, &["ls-files", "--json"])?;
        let files: Files = serde_json::from_slice(&data).map_err(|_| {
            error("Git LFS did not return a file list. Check the installed version.")
        })?;
        let destinations = remotes(repo)?
            .into_iter()
            .filter(|r| !r.name.starts_with('-') && !r.name.chars().any(char::is_control))
            .collect();
        Ok(Self {
            root: repo.to_owned(),
            program: program.to_owned(),
            guard,
            head,
            patterns: String::from_utf8_lossy(&patterns).into_owned(),
            files: files.files.unwrap_or_default(),
            attributes: attrs,
            remotes: destinations,
            endpoints: endpoints(repo, program)?,
        })
    }
    pub fn destinations(&self) -> impl Iterator<Item = &str> {
        self.remotes.iter().map(|r| r.name.as_str())
    }
    pub fn locations(&self) -> impl Iterator<Item = String> + '_ {
        self.endpoints
            .iter()
            .map(|s| git::redact_diagnostic(s.split(['?', '#']).next().unwrap_or_default()))
    }
    pub fn pattern(input: &str) -> Result<Operation, GitError> {
        let s = input.trim();
        if s.is_empty()
            || s.starts_with(['-', '!', '#'])
            || s.chars().any(char::is_control)
            || s.contains('\\')
            || Path::new(s)
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(error("Enter a relative pattern such as *.psd."));
        }
        Ok(Operation::Track(s.into()))
    }

    pub fn apply(&self, repo: &Path, operation: &Operation) -> Result<(), GitError> {
        if self.root != repo
            || !self.guard.matches(repo)
            || RepoStatus::read_at_root(repo)?.branch.oid != self.head
            || attributes(repo)? != self.attributes
        {
            return Err(changed());
        }
        available(repo, &self.program)?;
        match operation {
            Operation::Track(pattern) => {
                Self::pattern(pattern)?;
                if pattern.trim() != pattern {
                    return Err(changed());
                }
                run(repo, &self.program, &["track", "--", pattern])?;
            }
            Operation::Fetch(index) => {
                let remote = self.remotes.get(*index).ok_or_else(changed)?;
                let head = self.head.as_deref().ok_or_else(changed)?;
                if !remotes(repo)?.contains(remote)
                    || endpoints(repo, &self.program)? != self.endpoints
                {
                    return Err(changed());
                }
                run(repo, &self.program, &["fetch", &remote.name, head])?;
            }
        }
        Ok(())
    }
}
