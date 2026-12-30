//! ZIP export of a pinned commit. No checkout or submodule initialization.
use crate::{Commit, GitError, WorktreeGuard, compare, git, release};
use std::path::{Path, PathBuf};

pub struct Archive {
    root: PathBuf,
    guard: WorktreeGuard,
    commit: Commit,
    submodules: Vec<(PathBuf, String)>,
}

fn changed() -> GitError {
    GitError::Failed("The source repository changed. Review the archive again.".into())
}

impl Archive {
    pub fn review(repo: &Path, revision: &str) -> Result<Self, GitError> {
        let guard = WorktreeGuard::capture(repo).ok_or_else(changed)?;
        if !guard.matches(repo) {
            return Err(changed());
        }
        let commit = compare::resolve(repo, revision)?;
        let submodules = links(repo, &commit.oid)?;
        Ok(Self {
            root: repo.into(),
            guard,
            commit,
            submodules,
        })
    }

    pub fn commit(&self) -> &Commit {
        &self.commit
    }
    pub fn submodules(&self) -> &[(PathBuf, String)] {
        &self.submodules
    }

    pub fn save(&self, path: &Path) -> Result<(), GitError> {
        if !self.guard.matches(&self.root)
            || links(&self.root, &self.commit.oid)? != self.submodules
        {
            return Err(changed());
        }
        let tmp = git::export(
            &self.root,
            ["archive", "--format=zip", &self.commit.oid, "--"],
            path,
        )?;
        if !self.guard.matches(&self.root) {
            return Err(changed());
        }
        tmp.persist_noclobber(path)
            .map_err(|e| GitError::Failed(e.error.to_string()))?;
        Ok(())
    }
}

fn links(repo: &Path, oid: &str) -> Result<Vec<(PathBuf, String)>, GitError> {
    let listing = git::read(repo, ["ls-tree", "-rz", "--full-tree", oid])?;
    release::links(&listing, true)
}
