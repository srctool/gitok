//! Review one path. Broader rules never remove other files from the index.
use crate::{GitError, RepoStatus, WorktreeGuard, git};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IgnoreTarget {
    Team,
    Local,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IgnoreScope {
    File,
    Folder,
    Extension,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IgnoreAction {
    Ignore,
    Unstage,
    StopTracking,
}

#[derive(Debug, PartialEq, Eq)]
pub struct IgnorePlan {
    repo: PathBuf,
    worktree: Arc<WorktreeGuard>,
    path: String,
    scope: IgnoreScope,
    target: IgnoreTarget,
    file: PathBuf,
    before: Option<Vec<u8>>,
    head: Option<String>,
    index: Vec<u8>,
    pattern: String,
    existing: Option<String>,
    affected: Vec<String>,
    action: IgnoreAction,
}

fn error(message: &str) -> GitError {
    GitError::Failed(message.into())
}

fn literal(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        if matches!(c, '*' | '?' | '[' | ']' | '\\' | ' ') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn previous(file: &Path) -> Result<Option<Vec<u8>>, GitError> {
    if file.is_symlink() || file.parent().is_some_and(Path::is_symlink) {
        return Err(error("Cannot update a linked ignore file or directory."));
    }
    match fs::symlink_metadata(file) {
        Ok(m) if m.is_file() && m.len() <= 1024 * 1024 => {
            let data = fs::read(file).map_err(|e| error(&e.to_string()))?;
            if data.contains(&0) {
                return Err(error("Cannot edit a binary ignore file."));
            }
            Ok(Some(data))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Err(error("Cannot safely read this ignore file (limit 1 MiB).")),
    }
}

impl IgnorePlan {
    pub fn review(
        repo: &Path,
        path: &Path,
        target: IgnoreTarget,
        scope: IgnoreScope,
    ) -> Result<Self, GitError> {
        if path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
            || path.file_name().is_none()
            || path
                .components()
                .any(|p| p.as_os_str().eq_ignore_ascii_case(".git"))
        {
            return Err(error("Select a file inside this repository."));
        }
        let worktree =
            WorktreeGuard::capture(repo).ok_or_else(|| error("Cannot verify the repository."))?;
        let status = RepoStatus::read_at_root(repo)?;
        let name = path
            .to_str()
            .filter(|s| !s.contains(['\r', '\n', '\\']))
            .ok_or_else(|| {
                error("This filename cannot be represented safely in an ignore rule.")
            })?;
        if status.lock.is_some()
            || status.ongoing.is_some()
            || !status.conflicts.is_empty()
            || !repo.join(path).is_file()
            || repo.join(path).is_symlink()
            || path.file_name() == Some(".gitignore".as_ref())
            || !status.staged.iter().chain(&status.unstaged).any(|change| {
                change.path == path && !change.is_submodule && change.original.is_none()
            })
            || status.staged.iter().any(|c| {
                c.path == path
                    && (c.original.is_some() || matches!(c.kind, crate::ChangeKind::Deleted))
            })
        {
            return Err(error(
                "Choose an existing changed file without conflicts, renames or staged deletions.",
            ));
        }
        let file = match target {
            IgnoreTarget::Team => repo.join(".gitignore"),
            IgnoreTarget::Local => {
                let bytes = git::read(
                    repo,
                    [
                        "rev-parse",
                        "--path-format=absolute",
                        "--git-path",
                        "info/exclude",
                    ],
                )?;
                crate::paths::path_from_bytes(bytes.strip_suffix(b"\n").unwrap_or(&bytes))
            }
        };
        let before = previous(&file)?;
        let key = match scope {
            IgnoreScope::File => name.to_owned(),
            IgnoreScope::Folder => name
                .rsplit_once('/')
                .map(|(parent, _)| format!("{parent}/"))
                .ok_or_else(|| error("Select a file inside a folder."))?,
            IgnoreScope::Extension => format!(
                ".{}",
                path.extension()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| error("This file has no extension."))?
            ),
        };
        let pattern = format!(
            "{}{}",
            if scope == IgnoreScope::Extension {
                "*"
            } else {
                "/"
            },
            literal(&key)
        );
        let existing = git::ignore_rule(repo, name)?;
        let index = git::read(
            repo,
            [
                "--literal-pathspecs",
                "ls-files",
                "--stage",
                "-z",
                "--",
                name,
            ],
        )?;
        let action = if index.is_empty() {
            IgnoreAction::Ignore
        } else {
            git::read(repo, ["--literal-pathspecs","rm","--dry-run","--cached","--",name])
                .map_err(|_|error("Git cannot safely remove this index entry. Preserve the staged version before continuing."))?;
            if status.branch.oid.is_none()
                || git::read(
                    repo,
                    ["--literal-pathspecs", "ls-tree", "-z", "HEAD", "--", name],
                )?
                .is_empty()
            {
                IgnoreAction::Unstage
            } else {
                IgnoreAction::StopTracking
            }
        };
        let insensitive = git::read(
            repo,
            [
                "config",
                "--type=bool",
                "--default=false",
                "--get",
                "core.ignorecase",
            ],
        )? == b"true\n";
        let normalized = |value: &str| {
            if insensitive {
                value.to_ascii_lowercase()
            } else {
                value.to_owned()
            }
        };
        let key = normalized(&key);
        let mut affected = vec![name.to_owned()];
        for c in &status.unstaged {
            if c.kind != crate::ChangeKind::Untracked || c.path == path {
                continue;
            }
            let candidate = c
                .path
                .to_str()
                .ok_or_else(|| error("Cannot preview a non-UTF-8 filename."))?;
            let normalized = normalized(candidate);
            let matches = match scope {
                IgnoreScope::File => false,
                IgnoreScope::Folder => normalized.starts_with(&key),
                IgnoreScope::Extension => normalized.split('/').any(|part| part.ends_with(&key)),
            };
            if matches {
                affected.push(candidate.into());
            }
        }
        Ok(Self {
            repo: repo.into(),
            worktree: worktree.into(),
            path: name.into(),
            scope,
            target,
            file,
            before,
            head: status.branch.oid,
            index,
            pattern,
            existing,
            affected,
            action,
        })
    }

    pub fn pattern(&self) -> &str {
        &self.pattern
    }
    pub fn existing(&self) -> Option<&str> {
        self.existing.as_deref()
    }
    pub fn affected(&self) -> &[String] {
        &self.affected
    }
    pub fn action(&self) -> IgnoreAction {
        self.action
    }

    pub fn apply(&self, repo: &Path) -> Result<(), GitError> {
        if repo != self.repo
            || !self.worktree.matches(repo)
            || Self::review(repo, Path::new(&self.path), self.target, self.scope)? != *self
        {
            return Err(error(
                "The repository, rule or affected files changed. Review again.",
            ));
        }
        let mut contents = self.before.clone().unwrap_or_default();
        let start = contents.len();
        let eol: &[u8] = if contents.windows(2).any(|w| w == b"\r\n") {
            b"\r\n"
        } else {
            b"\n"
        };
        if start > 0 && !contents.ends_with(b"\n") {
            contents.extend(eol);
        }
        contents.extend(self.pattern.as_bytes());
        contents.extend(eol);
        let update = || -> std::io::Result<()> {
            if let Some(parent) = self.file.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut output = fs::OpenOptions::new()
                .append(true)
                .create_new(self.before.is_none())
                .open(&self.file)?;
            output.write_all(&contents[start..])
        };
        update().map_err(|e| error(&e.to_string()))?;
        let result = self.finish(repo);
        if result.is_err() {
            // Only undo our exact append. Never replace concurrent edits.
            let rollback = || -> std::io::Result<()> {
                if previous(&self.file).ok().flatten() != Some(contents) {
                    return Err(std::io::Error::other("Changed"));
                }
                if self.before.is_some() {
                    fs::OpenOptions::new()
                        .write(true)
                        .open(&self.file)?
                        .set_len(start as u64)
                } else {
                    fs::remove_file(&self.file)
                }
            };
            if rollback().is_err() {
                return Err(error(
                    "Could not revert the ignore rule. Inspect the file and index before retrying.",
                ));
            }
        }
        result
    }

    fn finish(&self, repo: &Path) -> Result<(), GitError> {
        if git::ignore_rule(repo, &self.path)?.is_none() {
            return Err(error(
                "Another rule overrides this pattern. The index was left unchanged.",
            ));
        }
        if self.action != IgnoreAction::Ignore {
            git::write(
                repo,
                ["--literal-pathspecs", "rm", "--cached", "--", &self.path],
                vec![],
            )?;
        }
        Ok(())
    }
}
