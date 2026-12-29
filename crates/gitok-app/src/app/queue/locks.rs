//! Koordinasi antarantrean dan antarproses Gitok dengan profil yang sama.
//! File tetap ada agar jendela lain tidak membuka inode baru selagi terkunci.
//! Sistem operasi melepas kunci saat handle terakhir ditutup.
use super::{Action, Job, Kind, Lane};
use crate::i18n::operations as messages;
use gitok_core::GitError;
use std::{
    collections::hash_map::DefaultHasher,
    fs::{self, File, TryLockError},
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};

#[cfg(not(test))]
fn directory() -> Result<PathBuf, GitError> {
    crate::platform::folders::settings()
        .map(|path| path.join("locks"))
        .ok_or_else(|| GitError::Failed(messages::LOCK_FOLDER_MISSING.into()))
}

#[cfg(test)]
fn directory() -> Result<PathBuf, GitError> {
    thread_local! {
        static DIR:tempfile::TempDir=tempfile::tempdir().unwrap();
    }
    Ok(DIR.with(|dir| dir.path().to_owned()))
}

fn failure(error: std::io::Error) -> GitError {
    GitError::Failed(messages::coordination_error(error))
}

#[derive(Default)]
pub(super) struct Locks(Vec<File>);

impl Drop for Locks {
    fn drop(&mut self) {
        // Jangan menunggu salinan handle milik proses yang baru di-fork.
        for file in &self.0 {
            let _ = file.unlock();
        }
    }
}

impl Locks {
    fn take(&mut self, dir: &Path, repo: &Path, lanes: &[&str]) -> Result<(), GitError> {
        let mut hash = DefaultHasher::new();
        repo.canonicalize()
            .as_deref()
            .unwrap_or(repo)
            .hash(&mut hash);
        let key = hash.finish();
        for lane in lanes {
            let file = File::options()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(dir.join(format!("{key:016x}-{lane}")))
                .map_err(failure)?;
            match file.try_lock() {
                Ok(()) => {}
                Err(TryLockError::WouldBlock) => {
                    return Err(GitError::Failed(messages::repo_in_use(repo)));
                }
                Err(TryLockError::Error(error)) => return Err(failure(error)),
            }
            self.0.push(file);
        }
        Ok(())
    }

    fn acquire(repos: &[PathBuf], lanes: &[&str]) -> Result<Self, GitError> {
        let dir = directory()?;
        fs::create_dir_all(&dir).map_err(failure)?;
        let mut locks = Self::default();
        for repo in repos {
            locks.take(&dir, repo, lanes)?;
        }
        Ok(locks)
    }
}

const ALL: &[&str] = &["files", "message", "remote", "trees", "fetch"];

fn lanes(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Create
        | Kind::Config
        | Kind::Replay
        | Kind::Rewrite
        | Kind::SmartSync
        | Kind::Initialize => ALL,
        Kind::Commit => &["files", "message", "remote"],
        Kind::Pull => &["files", "remote", "fetch"],
        Kind::Checkout => &["files", "remote"],
        _ => match kind.lane() {
            Lane::Files => &["files"],
            Lane::Message => &["message"],
            Lane::Remote => &["remote", "fetch"],
            Lane::Worktrees => &["trees"],
        },
    }
}

pub(super) fn reserve(job: &Job) -> Result<Locks, GitError> {
    let paths = match &job.action {
        Action::SmartSync(plan, _) => plan.repos(),
        Action::UpdateSubmodule { parent, .. } if parent != &job.repo => {
            &[job.repo.clone(), parent.clone()]
        }
        Action::PullWorktree(plan) => {
            let mut locks = Locks::acquire(
                std::slice::from_ref(&job.repo),
                &["trees", "remote", "fetch"],
            )?;
            locks.take(&directory()?, plan.path(), ALL)?;
            return Ok(locks);
        }
        Action::RemoveWorktree(path) | Action::AddWorktree { path, .. } if path != &job.repo => {
            let mut locks = Locks::acquire(std::slice::from_ref(&job.repo), lanes(Kind::Worktree))?;
            locks.take(&directory()?, path, ALL)?;
            return Ok(locks);
        }
        _ => std::slice::from_ref(&job.repo),
    };
    Locks::acquire(paths, lanes(job.action.kind()))
}

pub(in crate::app) fn auto_fetch(
    repo: &Path,
    cancel: &gitok_core::Cancel,
) -> Result<bool, GitError> {
    let _lock = Locks::acquire(&[repo.to_owned()], &["fetch"])?;
    gitok_core::fetch_unasked(repo, cancel)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn another_process_cannot_write_until_the_first_finishes() {
        const KEY: &str = "GITOK_TEST_LOCK_PROBE";
        if let Some(path) = std::env::var_os(KEY) {
            let root = PathBuf::from(path);
            let mut locks = Locks::default();
            let result = locks.take(&root, &root, lanes(Kind::Commit));
            if root.join("held").exists() {
                assert!(
                    matches!(result,Err(GitError::Failed(msg)) if msg.contains("Another Gitok"))
                );
            } else {
                result.unwrap();
            }
            fs::write(root.join("checked"), b"ok").unwrap();
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let probe = |path: &Path| {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .arg("another_process_cannot_write_until_the_first_finishes")
                .env(KEY, path)
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            assert!(path.join("checked").is_file());
            fs::remove_file(path.join("checked")).unwrap();
        };
        let path = temp.path();
        let mut locks = Locks::default();
        locks.take(path, path, lanes(Kind::Edit)).unwrap();
        fs::write(path.join("held"), b"").unwrap();
        probe(path);
        drop(locks);
        fs::remove_file(path.join("held")).unwrap();
        probe(path);
    }

    #[test]
    fn windows_share_lanes_and_failed_reservations_release_every_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        for path in [&a, &b] {
            fs::create_dir(path).unwrap();
        }
        let lock = |path: &Path, kind| Locks::acquire(&[path.to_owned()], lanes(kind));
        let push = lock(&b, Kind::Push).unwrap();
        assert!(lock(&b.join("."), Kind::Fetch).is_err());
        assert!(lock(&b, Kind::Edit).is_ok());
        assert!(Locks::acquire(&[a.clone(), b.clone()], ALL).is_err());
        assert!(lock(&a, Kind::SmartSync).is_ok());
        drop(push);
        let sync = Locks::acquire(&[a.clone(), b.clone()], ALL).unwrap();
        assert!(lock(&a, Kind::Commit).is_err());
        assert!(lock(&b, Kind::Edit).is_err());
        drop(sync);
        assert!(lock(&a, Kind::Commit).is_ok());
    }
}
