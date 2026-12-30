//! Transfer exact bytes. The shortened, UTF-8 display diff is never a source of patches.
use crate::{
    Area, Change, ChangeKind, GitError, RepoStatus, WorktreeGuard, git, paths::path_bytes,
};
use std::{
    collections::HashSet,
    ffi::OsStr,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const LIMIT: usize = 64 * 1024 * 1024;
const APPLY: [&str; 4] = [
    "-c",
    "apply.ignoreWhitespace=no",
    "apply",
    "--whitespace=nowarn",
];

fn error(message: impl ToString) -> GitError {
    GitError::Failed(message.to_string())
}

fn too_large() -> GitError {
    error("The patch exceeds 64 MiB. Split it into smaller patches.")
}

pub struct Patch(Vec<u8>);

impl Patch {
    pub fn export(repo: &Path, area: Area, selected: &[Change]) -> Result<Self, GitError> {
        if selected.is_empty() || area == Area::Conflicts {
            return Err(error("Select staged or unstaged files to export."));
        }
        let status = RepoStatus::read_at_root(repo)?;
        let mut seen = HashSet::new();
        let mut paths = HashSet::new();
        let mut bytes = Vec::new();
        for change in selected {
            if !status.changes(area).contains(change) || !seen.insert(&change.path) {
                return Err(error("The selection changed. Review the files again."));
            }
            if change.is_submodule || path_bytes(&change.path)?.ends_with(b"/") {
                return Err(error("Open the nested repository to export its changes."));
            }
            paths.insert(path_bytes(&change.path)?);
            let new = change.kind == ChangeKind::Untracked;
            let mut args: Vec<&OsStr> = vec!["--literal-pathspecs".as_ref(), "diff".as_ref()];
            if area == Area::Staged {
                args.push("--cached".as_ref());
            } else if new {
                if !fs::symlink_metadata(repo.join(&change.path)).is_ok_and(|m| m.is_file()) {
                    return Err(error("Stage new links before exporting them."));
                }
                args.push("--no-index".as_ref());
            }
            args.extend(
                [
                    "--patch",
                    "--binary",
                    "--full-index",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-renames",
                    "--src-prefix=a/",
                    "--dst-prefix=b/",
                    "--",
                ]
                .map(OsStr::new),
            );
            if new {
                args.push("/dev/null".as_ref());
            } else if change.kind == ChangeKind::Renamed {
                let original = change
                    .original
                    .as_ref()
                    .ok_or_else(|| error("Missing rename source."))?;
                paths.insert(path_bytes(original)?);
                args.push(original.as_os_str());
            }
            args.push(change.path.as_os_str());
            let part =
                git::read_up_to(repo, args, LIMIT - bytes.len(), new)?.ok_or_else(too_large)?;
            if part.is_empty() {
                return Err(error("A selected file has no diff. Refresh the selection."));
            }
            bytes.extend(part);
        }
        // Even a literal pathspec can expand to a directory after a file-to-folder
        // replacement. Never include descendants that the user did not choose.
        let stat = git::ask(repo, ["apply", "--numstat", "-z", "-"], &bytes)?;
        for row in stat.split(|&b| b == 0).filter(|row| !row.is_empty()) {
            let file = row.splitn(3, |&b| b == b'\t').nth(2);
            if !file.is_some_and(|f| paths.contains(f)) {
                return Err(error(
                    "The patch includes another path. Review the selection again.",
                ));
            }
        }
        Ok(Self(bytes))
    }

    pub fn read(file: &Path) -> Result<Self, GitError> {
        if !fs::metadata(file).is_ok_and(|m| m.is_file()) {
            return Err(error("Choose a readable patch file."));
        }
        let mut bytes = Vec::new();
        fs::File::open(file)
            .map_err(error)?
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(error)?;
        if bytes.len() > LIMIT {
            return Err(too_large());
        }
        Ok(Self(bytes))
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn save(&self, file: &Path) -> Result<(), GitError> {
        let mut tmp = tempfile::NamedTempFile::new_in(file.parent().unwrap_or(Path::new(".")))
            .map_err(error)?;
        tmp.write_all(&self.0).map_err(error)?;
        tmp.persist_noclobber(file).map_err(|e| error(e.error))?;
        Ok(())
    }

    pub fn review(self, repo: &Path) -> Result<Review, GitError> {
        let guard =
            WorktreeGuard::capture(repo).ok_or_else(|| error("Cannot verify this worktree."))?;
        let status = RepoStatus::read_at_root(repo)?;
        let stat = git::ask(repo, ["apply", "--numstat", "--summary", "-"], &self.0)?;
        let conflict = self.check(repo).err().map(|e| e.to_string());
        Ok(Review {
            repo: repo.into(),
            guard,
            status,
            patch: self,
            summary: String::from_utf8_lossy(&stat).into_owned(),
            conflict,
        })
    }

    fn check(&self, repo: &Path) -> Result<(), GitError> {
        git::ask(repo, APPLY.into_iter().chain(["--check", "-"]), &self.0).map(|_| ())
    }
}

pub struct Review {
    repo: PathBuf,
    guard: WorktreeGuard,
    status: RepoStatus,
    patch: Patch,
    summary: String,
    conflict: Option<String>,
}

impl Review {
    pub fn patch(&self) -> &Patch {
        &self.patch
    }
    pub fn summary(&self) -> &str {
        &self.summary
    }
    pub fn conflict(&self) -> Option<&str> {
        self.conflict.as_deref()
    }

    pub fn apply(&self, repo: &Path) -> Result<(), GitError> {
        if let Some(message) = self.conflict() {
            return Err(error(message));
        }
        if repo != self.repo
            || !self.guard.matches(repo)
            || RepoStatus::read_at_root(repo)? != self.status
        {
            return Err(error("The worktree changed. Review the patch again."));
        }
        self.patch.check(repo)?;
        // No --reject, --3way, --unsafe-paths or --index. Use only the bytes reviewed above.
        git::write(repo, APPLY.into_iter().chain(["-"]), self.patch.0.clone())
    }
}
