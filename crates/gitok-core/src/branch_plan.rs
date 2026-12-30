//! Review one workspace destination at a time. Keep the original intent on
//! retry so a missing switch target cannot silently become a new branch.
use crate::{BranchEntry, GitError, RepoStatus, branches, create_branch, git, switch};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BranchIntent {
    Create,
    Switch,
}

#[derive(Clone, Debug)]
pub struct BranchPlan {
    repo: PathBuf,
    worktree: std::sync::Arc<crate::WorktreeGuard>,
    name: String,
    intent: BranchIntent,
    status: RepoStatus,
    target: Option<(BranchEntry, String)>,
}

impl BranchPlan {
    pub fn review(repo: &Path, name: &str, intent: BranchIntent) -> Result<Self, GitError> {
        if crate::repository_root(repo)? != repo {
            return Err(GitError::Failed(
                "Repository root changed. Refresh the workspace.".into(),
            ));
        }
        let worktree = crate::WorktreeGuard::capture(repo).ok_or_else(|| {
            GitError::Failed("Cannot verify the worktree. Refresh the workspace.".into())
        })?;
        let status = RepoStatus::read_at_root(repo)?;
        if status.lock.is_some() || status.ongoing.is_some() || !status.conflicts.is_empty() {
            return Err(GitError::Failed(
                "Finish the current Git operation first.".into(),
            ));
        }
        if name.starts_with('-') || name == "HEAD" || name.starts_with("@{") {
            return Err(GitError::Failed("Choose a valid local branch.".into()));
        }
        let reference = format!("refs/heads/{name}");
        git::read(repo, ["check-ref-format", &reference])?;
        let local = branches(repo)?
            .into_iter()
            .find(|b| !b.is_remote && b.name == name);
        let target = match (intent, local) {
            (BranchIntent::Create, None) => None,
            (BranchIntent::Create, Some(_)) => {
                return Err(GitError::Failed("This local branch already exists.".into()));
            }
            (BranchIntent::Switch, None) => {
                return Err(GitError::Failed("This local branch is missing.".into()));
            }
            (BranchIntent::Switch, Some(branch)) => {
                if let Some(path) = &branch.worktree {
                    return Err(GitError::Failed(format!(
                        "In use by worktree {}.",
                        path.display()
                    )));
                }
                let tip = crate::branch_tip(repo, name)?.oid;
                if !branch.is_current {
                    crate::branches::refuse_to_strand(repo, None)?;
                    if status.branch.oid.is_some() {
                        git::check_tree_change(repo, &tip, name)?;
                    }
                }
                Some((branch, tip))
            }
        };
        Ok(Self {
            repo: repo.to_owned(),
            worktree: worktree.into(),
            name: name.to_owned(),
            intent,
            status,
            target,
        })
    }

    pub fn intent(&self) -> BranchIntent {
        self.intent
    }
    pub fn source(&self) -> &RepoStatus {
        &self.status
    }
    pub fn destination(&self) -> &str {
        &self.name
    }
    pub fn repo(&self) -> &Path {
        &self.repo
    }
    pub fn already_current(&self) -> bool {
        self.target.as_ref().is_some_and(|(b, _)| b.is_current)
    }

    pub fn run(&self) -> Result<(), GitError> {
        if !self.worktree.same_directories(&self.repo) {
            return Err(GitError::Failed(
                "The repository moved or was replaced. Review the workspace again.".into(),
            ));
        }
        let fresh = Self::review(&self.repo, &self.name, self.intent)?;
        if self.status != fresh.status
            || self.target.as_ref().map(|(_, id)| id) != fresh.target.as_ref().map(|(_, id)| id)
        {
            return Err(GitError::Failed(
                "The branch or working tree changed. Review this repository again.".into(),
            ));
        }
        match fresh.target {
            None => create_branch(&self.repo, &self.name),
            Some((b, _)) if b.is_current => Ok(()),
            Some((b, _)) => switch(&self.repo, &b),
        }
    }
}
