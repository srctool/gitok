//! Read-only bisect decisions. No checkout, BISECT_* files or refs, even on cancellation.
use crate::{Commit, GitError, commit_by_oid, git};
use std::path::{Path, PathBuf};

/// One immutable decision. Keep the previous state if a read fails.
#[derive(Clone, Debug)]
pub struct Bisect {
    repo: PathBuf,
    good: Vec<String>,
    bad: String,
    candidate: Commit,
}

impl Bisect {
    pub fn start(repo: &Path, good: &str, bad: &str) -> Result<Self, GitError> {
        let good = commit_by_oid(repo, good)?.oid;
        let bad = commit_by_oid(repo, bad)?.oid;
        if good == bad {
            return Err(GitError::Failed("Choose two different commits.".into()));
        }
        if git::read(repo, ["rev-parse", "--is-shallow-repository"])? != b"false\n" {
            return Err(GitError::Failed(
                "Fetch the full history before starting bisect.".into(),
            ));
        }
        let base = git::read(repo, ["merge-base", &good, &bad])?;
        if base.strip_suffix(b"\n") != Some(good.as_bytes()) {
            return Err(GitError::Failed(
                "The good commit must be an ancestor of the bad commit.".into(),
            ));
        }
        Self::next(repo, vec![good], bad)
    }

    fn next(repo: &Path, good: Vec<String>, bad: String) -> Result<Self, GitError> {
        let mut args = vec!["rev-list", "--bisect", &bad, "--not"];
        args.extend(good.iter().map(String::as_str));
        args.push("--");
        let raw = git::read(repo, args)?;
        let candidate = commit_by_oid(repo, String::from_utf8_lossy(&raw).trim())?;
        Ok(Self {
            repo: repo.to_owned(),
            good,
            bad,
            candidate,
        })
    }

    /// When finished, this is the first bad commit and needs no further test.
    pub fn candidate(&self) -> &Commit {
        &self.candidate
    }

    pub fn finished(&self) -> bool {
        self.candidate.oid == self.bad
    }

    pub fn judge(&self, passed: bool) -> Result<Self, GitError> {
        if self.finished() {
            return Err(GitError::Failed("Bisect has already finished.".into()));
        }
        // Retain all exclusions. A merge may have good commits on both parents.
        let mut good = self.good.clone();
        let bad = if passed {
            good.push(self.candidate.oid.clone());
            self.bad.clone()
        } else {
            self.candidate.oid.clone()
        };
        Self::next(&self.repo, good, bad)
    }
}
