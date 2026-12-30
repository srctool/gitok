//! A bounded, private JSON file outside the working tree. Hold the writer lock
//! across read/modify/write so a second Gitok window cannot drop another save.
use crate::GitError;
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub(crate) fn failure(e: impl ToString) -> GitError {
    GitError::Failed(e.to_string())
}

pub(crate) struct Store {
    lock: File,
    file: PathBuf,
    limit: usize,
}

impl Drop for Store {
    fn drop(&mut self) {
        // A concurrently spawned Git process can briefly inherit the file
        // descriptor on Unix. Release the lock before closing our handle.
        let _ = self.lock.unlock();
    }
}

impl Store {
    pub(crate) fn open(
        folder: &Path,
        repo: &Path,
        name: &str,
        limit: usize,
    ) -> Result<Self, GitError> {
        Self::open_many(folder, std::slice::from_ref(&repo), name, limit)
    }

    pub(crate) fn open_many(
        folder: &Path,
        repos: &[&Path],
        name: &str,
        limit: usize,
    ) -> Result<Self, GitError> {
        let invalid = || failure("Local versions must be stored outside the repository.");
        if !folder.is_absolute()
            || repos.is_empty()
            || repos.iter().any(|repo| folder.starts_with(repo))
        {
            return Err(invalid());
        }
        let roots = repos
            .iter()
            .filter(|p| p.exists())
            .map(|p| p.canonicalize())
            .collect::<io::Result<Vec<_>>>()
            .map_err(failure)?;
        if roots.is_empty() {
            return Err(invalid());
        }
        let inside = |path: &Path| {
            roots.iter().any(|root| {
                path.ancestors()
                    .any(|p| p == root || same_file::is_same_file(p, root).unwrap_or(false))
            })
        };
        let ancestor = folder
            .ancestors()
            .find(|p| p.exists())
            .ok_or_else(invalid)?;
        if inside(&ancestor.canonicalize().map_err(failure)?) {
            return Err(invalid());
        }
        fs::create_dir_all(folder).map_err(failure)?;
        let folder = folder.canonicalize().map_err(failure)?;
        if inside(&folder) {
            return Err(invalid());
        }
        let file = folder.join(name);
        let lock = file.with_extension("lock");
        if file.is_symlink() || lock.is_symlink() {
            return Err(failure("Refusing to follow a linked version store."));
        }
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(lock)
            .map_err(failure)?;
        lock.try_lock()
            .map_err(|_| failure("Another window is updating local versions. Try again."))?;
        Ok(Self { lock, file, limit })
    }

    pub(crate) fn read<T: DeserializeOwned + Default>(&self) -> Result<T, GitError> {
        let file = match File::open(&self.file) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
            Err(e) => return Err(failure(e)),
        };
        let mut bytes = Vec::new();
        file.take(self.limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(failure)?;
        if bytes.len() > self.limit {
            return Err(failure("Local version store exceeds its size limit."));
        }
        serde_json::from_slice(&bytes).map_err(failure)
    }

    pub(crate) fn save(&self, value: &impl Serialize) -> Result<(), GitError> {
        let bytes = serde_json::to_vec(value).map_err(failure)?;
        if bytes.len() > self.limit {
            return Err(failure("The local version storage limit was reached."));
        }
        let mut temp =
            tempfile::NamedTempFile::new_in(self.file.parent().unwrap()).map_err(failure)?;
        temp.write_all(&bytes).map_err(failure)?;
        temp.as_file().sync_all().map_err(failure)?;
        temp.persist(&self.file).map_err(failure)?;
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn closing_the_store_releases_the_lock_even_if_a_child_inherits_the_descriptor() {
        let repository = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let open = || Store::open(folder.path(), repository.path(), "test.json", 1024);
        let store = open().unwrap();
        let inherited = store.lock.try_clone().unwrap();
        assert!(open().is_err());
        drop(store);
        let reopened = open().unwrap();
        drop(inherited);
        assert!(open().is_err());
        drop(reopened);
        assert!(open().is_ok());
    }
}
