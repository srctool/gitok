//! Cone mode includes files immediately inside every ancestor and all files
//! under a selected directory. Derive the preview from the index, not a walk
//! of the working tree, so excluded directories remain selectable.
use crate::{GitError, RepoStatus, git};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

fn error(s: impl Into<String>) -> GitError {
    GitError::Failed(s.into())
}
fn config(repo: &Path, name: &str) -> Result<bool, GitError> {
    Ok(git::read(
        repo,
        ["config", "--bool", "--default", "false", "--get", name],
    )?
    .trim_ascii()
        == b"true")
}
fn names(bytes: &[u8]) -> Result<impl Iterator<Item = &str>, GitError> {
    Ok(std::str::from_utf8(bytes)
        .map_err(|_| error("Sparse checkout requires UTF-8 paths."))?
        .split('\0')
        .filter(|s| !s.is_empty()))
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SparseFolders {
    pub folders: BTreeSet<String>,
    pub selected: BTreeSet<String>,
    pub enabled: bool,
}
impl SparseFolders {
    pub fn read(repo: &Path) -> Result<Self, GitError> {
        if crate::repository_root(repo)? != repo {
            return Err(error("Refresh the workspace before changing checkout."));
        }
        let enabled = config(repo, "core.sparseCheckout")?;
        let mut selected = BTreeSet::new();
        if enabled {
            if !config(repo, "core.sparseCheckoutCone")? {
                return Err(error(
                    "This checkout uses custom patterns. Manage it with Git.",
                ));
            }
            let output = git::read(
                repo,
                ["-c", "core.quotePath=false", "sparse-checkout", "list"],
            )?;
            selected = std::str::from_utf8(&output)
                .map_err(|_| error("Cannot read the selected folders."))?
                .lines()
                .map(str::to_owned)
                .collect();
        }
        let output = git::read(repo, ["ls-tree", "-rd", "-z", "--name-only", "HEAD"])?;
        let folders = names(&output)?.map(str::to_owned).collect();
        Ok(Self {
            folders,
            selected,
            enabled,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SparsePlan {
    repo: PathBuf,
    head: String,
    current: SparseFolders,
    target: Option<BTreeSet<String>>,
    added: Vec<String>,
    removed: Vec<String>,
}

struct Cone<'a> {
    selected: &'a BTreeSet<String>,
    ancestors: BTreeSet<&'a str>,
}
impl<'a> Cone<'a> {
    fn new(selected: &'a BTreeSet<String>) -> Self {
        let mut ancestors = BTreeSet::new();
        for path in selected {
            for (i, _) in path.match_indices('/') {
                ancestors.insert(&path[..i]);
            }
        }
        Self {
            selected,
            ancestors,
        }
    }
    fn includes(&self, file: &str) -> bool {
        let Some((parent, _)) = file.rsplit_once('/') else {
            return true;
        };
        self.ancestors.contains(parent)
            || file
                .match_indices('/')
                .any(|(i, _)| self.selected.contains(&file[..i]))
    }
}
impl SparsePlan {
    pub fn review(repo: &Path, target: Option<BTreeSet<String>>) -> Result<Self, GitError> {
        let current = SparseFolders::read(repo)?;
        let status = RepoStatus::read_at_root(repo)?;
        if !status.is_clean()
            || status.lock.is_some()
            || !git::read(
                repo,
                [
                    "status",
                    "--porcelain",
                    "-z",
                    "--untracked-files=all",
                    "--ignore-submodules=none",
                ],
            )?
            .is_empty()
        {
            return Err(error(
                "Commit or stash local changes and finish Git operations first.",
            ));
        }
        let head = status
            .branch
            .oid
            .ok_or_else(|| error("Create a commit first."))?;
        if let Some(paths) = &target
            && (paths.is_empty()
                || paths.iter().any(|p| {
                    !current.folders.contains(p)
                        || p.starts_with('"')
                        || p.trim() != p
                        || p.contains(['\r', '\n', '\\', '*', '?', '[', ']'])
                }))
        {
            return Err(error(
                "Choose tracked folders without pattern characters or line breaks.",
            ));
        }
        let cone = target.as_ref().map(Cone::new);
        let mut added = Vec::new();
        let mut removed = Vec::new();
        let index = git::read(repo, ["ls-files", "--stage", "-v", "-z"])?;
        for line in names(&index)? {
            let (info, path) = line
                .split_once('\t')
                .ok_or_else(|| error("Cannot read the index."))?;
            let visible = match info.as_bytes().first() {
                Some(b'H') => true,
                Some(b'S') => false,
                _ => {
                    return Err(error(format!(
                        "Check local index flags for {path} before continuing."
                    )));
                }
            };
            let include = cone.as_ref().is_none_or(|c| c.includes(path));
            if visible == include {
                continue;
            }
            if info.split_whitespace().nth(1) == Some("160000") {
                return Err(error(format!(
                    "Keep submodule {path} in the current scope."
                )));
            }
            if include {
                if repo.join(path).symlink_metadata().is_ok() {
                    return Err(error(format!("A local path blocks checkout of {path}.")));
                }
                added.push(path.into());
            } else {
                removed.push(path.into());
            }
        }
        if let Some(cone) = &cone {
            // Git can delete ignored files when it removes entire directories.
            let others = git::read(
                repo,
                [
                    "ls-files",
                    "--others",
                    "--directory",
                    "--no-empty-directory",
                    "-z",
                ],
            )?;
            for path in names(&others)? {
                if !cone.includes(path) {
                    return Err(error(format!(
                        "Move ignored or untracked content outside the excluded folder first: {path}"
                    )));
                }
            }
        }
        Ok(Self {
            repo: repo.to_owned(),
            head,
            current,
            target,
            added,
            removed,
        })
    }
    pub fn added(&self) -> &[String] {
        &self.added
    }
    pub fn removed(&self) -> &[String] {
        &self.removed
    }
    pub fn full(&self) -> bool {
        self.target.is_none()
    }
    pub fn apply(&self, repo: &Path) -> Result<(), GitError> {
        if repo != self.repo || Self::review(repo, self.target.clone())? != *self {
            return Err(error("Checkout changed. Review the folders again."));
        }
        if let Some(paths) = &self.target {
            let input = paths.iter().map(|p| format!("{p}\n")).collect::<String>();
            git::write(
                repo,
                [
                    "-c",
                    "submodule.recurse=false",
                    "sparse-checkout",
                    "set",
                    "--cone",
                    "--stdin",
                ],
                input.into_bytes(),
            )
        } else {
            git::write(
                repo,
                [
                    "-c",
                    "submodule.recurse=false",
                    "sparse-checkout",
                    "disable",
                ],
                vec![],
            )
        }
    }
}
