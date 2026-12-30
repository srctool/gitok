//! Explicit, local-only versions of working files. Never stage a restore.
use crate::{
    FileContent, GitError, RepoStatus, WorktreeGuard, agent_privacy, git,
    local_store::{Store, failure},
    versions,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};

const STORE: &str = "local-history-v1.json";
const QUOTA: usize = 8 * 1024 * 1024;
pub(crate) const MAX_FILE: usize = 512 * 1024;
const COUNT: usize = 256;
const WEEK_MS: i64 = 7 * 24 * 3600 * 1000;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    repo: PathBuf,
    path: PathBuf,
    saved: i64,
    text: String,
}

impl Version {
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn saved(&self) -> i64 {
        self.saved
    }
    pub fn bytes(&self) -> usize {
        self.text.len()
    }
}

fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

fn retain(all: &mut Vec<Version>, time: i64) -> Result<(), GitError> {
    all.retain(|v| v.saved > time.saturating_sub(WEEK_MS) && v.saved <= time);
    all.truncate(COUNT);
    // Exact encoded length including commas and brackets, even for escaped text.
    let mut size = 2;
    for (i, entry) in all.iter().enumerate() {
        size += serde_json::to_vec(entry).map_err(failure)?.len() + usize::from(i != 0);
        if size > QUOTA {
            all.truncate(i);
            break;
        }
    }
    Ok(())
}

struct Archive {
    store: Store,
    versions: Vec<Version>,
}
impl Archive {
    fn open(folder: &Path, repo: &Path) -> Result<Self, GitError> {
        let store = Store::open(folder, repo, STORE, QUOTA)?;
        let mut versions: Vec<Version> = store.read()?;
        let before = versions.len();
        retain(&mut versions, now())?;
        if before != versions.len() {
            store.save(&versions)?;
        }
        Ok(Self { store, versions })
    }
    fn insert(&mut self, repo: &Path, path: &Path, text: String) -> Result<(), GitError> {
        let saved = now();
        self.versions
            .retain(|v| v.path != path || v.repo != repo || v.text != text);
        self.versions.insert(
            0,
            Version {
                repo: repo.into(),
                path: path.into(),
                saved,
                text,
            },
        );
        retain(&mut self.versions, saved)?;
        if self.versions.is_empty() {
            return Err(failure("Cannot fit this file in Local History."));
        }
        self.store.save(&self.versions)
    }
    fn require(&self, v: &Version) -> Result<(), GitError> {
        if !self.versions.contains(v) {
            return Err(failure(
                "This version expired or was removed. Open Local History again.",
            ));
        }
        Ok(())
    }
}

pub fn list(folder: &Path, repo: &Path) -> Result<Vec<Version>, GitError> {
    Ok(Archive::open(folder, repo)?
        .versions
        .into_iter()
        .filter(|v| v.repo == repo)
        .collect())
}

pub fn remove(folder: &Path, repo: &Path, version: &Version) -> Result<(), GitError> {
    let mut archive = Archive::open(folder, repo)?;
    archive.versions.retain(|v| v.repo != repo || v != version);
    archive.store.save(&archive.versions)
}

/// Also used before restore: attributes, ownership and links can change after capture.
pub(crate) fn check_path(repo: &Path, path: &Path) -> Result<(), GitError> {
    let refused = || {
        failure("Only ordinary, non-sensitive files in this repository can be saved or restored.")
    };
    let relative = path
        .to_str()
        .filter(|s| !s.is_empty() && !s.contains(['\\', ':', '\0']))
        .ok_or_else(refused)?;
    if path.components().any(|part| {
        !matches!(part, Component::Normal(_)) || part.as_os_str().eq_ignore_ascii_case(".git")
    }) {
        return Err(refused());
    }
    let mut current = repo.to_owned();
    for parent in path.parent().ok_or_else(refused)?.components() {
        current.push(parent);
        if !fs::symlink_metadata(&current).is_ok_and(|m| m.is_dir())
            || current.join(".git").exists()
        {
            return Err(refused());
        }
    }
    if !same_file::is_same_file(crate::repository_root(&current)?, repo).unwrap_or(false)
        || agent_privacy::check(repo, [path]).is_err()
        || git::ignore_rule(repo, relative)?.is_some()
    {
        return Err(refused());
    }
    Ok(())
}

pub(crate) fn read(repo: &Path, path: &Path) -> Result<Option<String>, GitError> {
    check_path(repo, path)?;
    let file = repo.join(path);
    let invalid = || failure("Local History supports regular UTF-8 text files up to 512 KiB.");
    match fs::symlink_metadata(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.is_file() && m.len() <= MAX_FILE as u64 => {}
        _ => return Err(invalid()),
    }
    let FileContent::Bytes(bytes) = versions::worktree(repo, path) else {
        return Err(invalid());
    };
    if bytes.len() > MAX_FILE || bytes.contains(&0) {
        return Err(invalid());
    }
    Ok(Some(String::from_utf8(bytes).map_err(|_| invalid())?))
}

pub fn record(folder: &Path, repo: &Path, path: &Path) -> Result<(), GitError> {
    let status = RepoStatus::read_at_root(repo)?;
    if !status
        .unstaged
        .iter()
        .chain(&status.staged)
        .any(|c| c.path == path && !c.is_submodule)
    {
        return Err(failure("Choose a changed file in this repository."));
    }
    let text = read(repo, path)?.ok_or_else(|| failure("The working file no longer exists."))?;
    Archive::open(folder, repo)?.insert(repo, path, text)
}

pub struct Restore {
    folder: PathBuf,
    version: Version,
    before: Option<String>,
    guard: WorktreeGuard,
}

impl Restore {
    pub fn review(folder: &Path, repo: &Path, version: &Version) -> Result<Self, GitError> {
        if version.repo != repo {
            return Err(failure("Open the original repository."));
        }
        let guard = WorktreeGuard::capture(repo)
            .ok_or_else(|| failure("Cannot verify this repository."))?;
        Archive::open(folder, repo)?.require(version)?;
        let before = read(repo, &version.path)?;
        Ok(Self {
            folder: folder.into(),
            version: version.clone(),
            before,
            guard,
        })
    }
    pub fn current(&self) -> Option<&str> {
        self.before.as_deref()
    }
    pub fn saved(&self) -> &str {
        &self.version.text
    }

    pub fn apply(&self, repo: &Path) -> Result<(), GitError> {
        let changed = || failure("The file or repository changed. Compare the versions again.");
        if self.version.repo != repo || !self.guard.matches(repo) {
            return Err(changed());
        }
        let status = RepoStatus::read_at_root(repo)?;
        if status.lock.is_some() || status.ongoing.is_some() || !status.conflicts.is_empty() {
            return Err(failure("Finish the current Git operation first."));
        }
        let path = &self.version.path;
        let mut archive = Archive::open(&self.folder, repo)?;
        archive.require(&self.version)?;
        if read(repo, path)? != self.before {
            return Err(changed());
        }
        if self.current() == Some(self.saved()) {
            return Ok(());
        }
        let target = repo.join(path);
        let mut new = tempfile::NamedTempFile::new_in(target.parent().ok_or_else(changed)?)
            .map_err(failure)?;
        new.write_all(self.saved().as_bytes()).map_err(failure)?;
        if let Some(text) = &self.before {
            let permissions = fs::symlink_metadata(&target)
                .map_err(failure)?
                .permissions();
            if permissions.readonly() {
                return Err(failure("The working file is read-only."));
            }
            new.as_file()
                .set_permissions(permissions)
                .map_err(failure)?;
            archive.insert(repo, path, text.clone())?;
        }
        if !self.guard.same_directories(repo) || read(repo, path)? != self.before {
            return Err(changed());
        }
        if self.before.is_some() {
            new.persist(target).map_err(failure)?;
        } else {
            new.persist_noclobber(target).map_err(failure)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expiration_and_limits_keep_newest_versions_within_encoded_quota() {
        let time = WEEK_MS * 3;
        let make = |age| Version {
            repo: "repo".into(),
            path: "file".into(),
            saved: time - age,
            text: String::new(),
        };
        let mut versions = vec![make(0), make(WEEK_MS - 1), make(WEEK_MS), make(-1)];
        retain(&mut versions, time).unwrap();
        assert_eq!(versions.len(), 2);
        let mut versions = (0..300).map(make).collect::<Vec<_>>();
        retain(&mut versions, time).unwrap();
        assert_eq!(versions.len(), COUNT);
        for v in versions.iter_mut().take(10) {
            v.text = "\"".repeat(MAX_FILE);
        }
        retain(&mut versions, time).unwrap();
        assert_eq!(versions.len(), 7);
        assert!(serde_json::to_vec(&versions).unwrap().len() <= QUOTA);
        assert_eq!(versions[0].saved, time);
    }
}
