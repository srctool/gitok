//! Pasangan revisi tetap. Setelah nama diterjemahkan, semua pembacaan
//! berikutnya memakai kedua hash, termasuk saat HEAD berpindah.
use crate::{Change, ChangeKind, Commit, GitError, commit_by_oid, git, history};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comparison {
    before: Commit,
    after: Commit,
}

pub(crate) fn resolve(repo: &Path, name: &str) -> Result<Commit, GitError> {
    let name = name.trim();
    if name.is_empty() || name.starts_with('-') || name.contains(['\0', '\n', '\r', ':']) {
        return Err(GitError::Failed("Enter a commit, branch or tag.".into()));
    }
    let rev = format!("{name}^{{commit}}");
    let bytes = git::read(repo, ["rev-parse", "--verify", "--end-of-options", &rev])?;
    let oid = String::from_utf8_lossy(&bytes);
    commit_by_oid(repo, oid.trim())
}

impl Comparison {
    pub fn read(repo: &Path, before: &str, after: &str) -> Result<Self, GitError> {
        Ok(Self {
            before: resolve(repo, before)?,
            after: resolve(repo, after)?,
        })
    }

    pub fn before(&self) -> &Commit {
        &self.before
    }
    pub fn after(&self) -> &Commit {
        &self.after
    }
    pub fn changes(&self, repo: &Path) -> Result<Vec<Change>, GitError> {
        history::changes(repo, &[&self.before.oid, &self.after.oid])
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChangeFilter {
    pub path: String,
    pub extension: String,
    pub kind: Option<ChangeKind>,
}

impl ChangeFilter {
    pub fn matches(&self, change: &Change) -> bool {
        if self.kind.is_some_and(|kind| kind != change.kind) {
            return false;
        }
        let ext = self.extension.trim().trim_start_matches('.');
        let path = self.path.trim();
        let matches = |p: &Path| {
            (path.is_empty() || p.to_string_lossy().contains(path))
                && (ext.is_empty() || p.extension().is_some_and(|s| s.eq_ignore_ascii_case(ext)))
        };
        matches(&change.path) || change.original.as_deref().is_some_and(matches)
    }
}

/// Hasil pembacaan dua gitlink, terpisah dari HEAD dan index lokal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PointerComparison {
    Added(String),
    Deleted(String),
    Unavailable,
    Missing(Vec<String>),
    Ready {
        pair: Box<Comparison>,
        drift: crate::Drift,
    },
}

fn gitlink(repo: &Path, oid: &str, path: &Path) -> Result<Option<String>, GitError> {
    let args = ["--literal-pathspecs", "ls-tree", "-z", oid, "--"];
    let data = git::read(
        repo,
        args.iter()
            .map(std::ffi::OsStr::new)
            .chain([path.as_os_str()]),
    )?;
    let Some(entry) = data.strip_prefix(b"160000 commit ") else {
        return Ok(None);
    };
    let hash = entry.split(|b| *b == b'\t').next().unwrap_or_default();
    Ok(Some(String::from_utf8_lossy(hash).into_owned()))
}

impl Comparison {
    pub fn submodule(&self, repo: &Path, change: &Change) -> Result<PointerComparison, GitError> {
        use PointerComparison::*;
        let old = change.original.as_deref().unwrap_or(&change.path);
        let before = gitlink(repo, &self.before.oid, old)?;
        let after = gitlink(repo, &self.after.oid, &change.path)?;
        let (from, to) = match (before, after) {
            (Some(a), Some(b)) => (a, b),
            (Some(a), None) => return Ok(Deleted(a)),
            (None, Some(b)) => return Ok(Added(b)),
            (None, None) => {
                return Err(GitError::Failed("No submodule at these revisions.".into()));
            }
        };
        let child = repo.join(&change.path);
        // Git dapat naik ke induk saat direktori anak masih kosong.
        let parent = repo
            .canonicalize()
            .map_err(|_| GitError::NoFolder(repo.to_owned()))?;
        let expected = parent.join(&change.path);
        if !change
            .path
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
            || child.canonicalize().ok().as_ref() != Some(&expected)
            || crate::repository_root(&child)
                .ok()
                .and_then(|p| p.canonicalize().ok())
                != Some(expected)
        {
            return Ok(Unavailable);
        }
        let exists = git::local_commits(&child, [&from, &to])?;
        let missing: Vec<_> = [&from, &to]
            .into_iter()
            .zip(exists)
            .filter(|(_, found)| !found)
            .map(|(id, _)| id.clone())
            .collect();
        if !missing.is_empty() {
            return Ok(Missing(missing));
        }
        let drift = crate::workspace::drift(&child, &from, &to)
            .ok_or_else(|| GitError::Failed("Cannot read submodule history.".into()))?;
        let pair = Box::new(Self::read(&child, &from, &to)?);
        Ok(Ready { pair, drift })
    }
}
