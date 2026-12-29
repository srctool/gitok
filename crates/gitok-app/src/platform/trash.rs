//! Trash milik sistem, supaya file baru yang dibuang masih bisa diambil lagi.
//!
//! Tidak satu pun jalur di sini boleh menghapus permanen. Yang tidak bisa
//! dipindahkan harus gagal dengan alasannya, dan filenya tetap di tempatnya.

use std::path::Path;

use crate::i18n::platform as messages;
pub(crate) use messages::{MOVE_TO_TRASH as MOVE, TRASH_NAME as NAME};

pub(crate) struct SystemTrash;

impl gitok_core::Trash for SystemTrash {
    fn name(&self) -> &str {
        NAME
    }

    fn check(&self, path: &Path) -> Result<(), String> {
        system::check(path)
    }

    fn put(&self, path: &Path) -> Result<(), String> {
        system::put(path)
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::path::Path;

    use objc2_foundation::{NSFileManager, NSURL};

    /// Tidak ada yang bisa dipastikan lebih awal: `URLForDirectory` menyangka
    /// disk yang belum pernah dipakai membuang apa pun tidak punya Trash. Bila
    /// memang tidak ada, pemindahan file pertama gagal tanpa mengubah apa pun.
    pub(super) fn check(_: &Path) -> Result<(), String> {
        Ok(())
    }

    pub(super) fn put(path: &Path) -> Result<(), String> {
        // Selalu sebagai file: untuk symlink yang menunjuk ke folder, yang
        // dipindahkan adalah symlink itu sendiri.
        let url = NSURL::from_file_path(path).ok_or(super::messages::INVALID_TRASH_PATH)?;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, None)
            .map_err(|error| error.localizedDescription().to_string())
    }
}

/// Dipilih karena di Windows ia hanya mendaur ulang dan tidak pernah menghapus
/// sebagai gantinya. Lihat docs/keputusan.md sebelum menggantinya.
#[cfg(not(target_os = "macos"))]
fn put(path: &Path) -> Result<(), String> {
    use ::trash::Error;
    ::trash::delete(path).map_err(|error| match error {
        Error::Os { description, .. } | Error::Unknown { description } => description,
        #[cfg(unix)]
        Error::FileSystem { path, source } => format!("{}: {source}", path.display()),
        error => error.to_string(),
    })
}

#[cfg(windows)]
mod system {
    use std::path::{Component, Path, Prefix};

    use windows::{
        Win32::{Storage::FileSystem::GetDriveTypeW, System::WindowsProgramming::DRIVE_REMOTE},
        core::HSTRING,
    };

    pub(super) use super::put;

    /// Folder di jaringan tidak punya Recycle Bin.
    pub(super) fn check(path: &Path) -> Result<(), String> {
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return Err(super::messages::INVALID_TRASH_PATH.into());
        };
        let remote = match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                let root = HSTRING::from(format!("{}:\\", letter as char));
                // SAFETY: `root` adalah teks berakhiran nol selama panggilan ini.
                unsafe { GetDriveTypeW(&root) == DRIVE_REMOTE }
            }
            _ => true,
        };
        if remote {
            return Err(super::messages::NETWORK_TRASH.into());
        }
        Ok(())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod system {
    use std::{
        env,
        path::{Path, PathBuf},
    };

    use rustix::fs::{Access, access};

    pub(super) use super::put;

    /// Trash di disk lain pun bergantung pada yang di folder pengguna, sebagai
    /// cadangannya.
    pub(super) fn check(_: &Path) -> Result<(), String> {
        let trash = home_trash().ok_or(super::messages::UNKNOWN_HOME)?;
        for folder in ["files", "info"] {
            let folder = trash.join(folder);
            // Yang belum ada akan dibuat di dalam induknya.
            let existing = folder.ancestors().find(|folder| folder.exists());
            if existing.is_none_or(|folder| access(folder, Access::WRITE_OK).is_err()) {
                return Err(super::messages::trash_not_writable(&trash));
            }
        }
        Ok(())
    }

    /// <https://specifications.freedesktop.org/trash-spec/latest/>
    fn home_trash() -> Option<PathBuf> {
        let folder = |name| {
            let value = env::var_os(name).filter(|value| !value.is_empty());
            value.map(PathBuf::from)
        };
        folder("XDG_DATA_HOME")
            .or_else(|| Some(folder("HOME")?.join(".local/share")))
            .map(|data| data.join("Trash"))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use gitok_core::Trash as _;

    use super::*;

    #[test]
    #[ignore = "moves files to the system Trash (CI only)"]
    fn files_move_to_the_real_trash() {
        let temp = tempfile::TempDir::new().unwrap();
        let folder = temp.path().join("folder");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("content"), "important").unwrap();
        // Unik, supaya bisa dikenali di antara isi Trash yang lain.
        let name = temp.path().file_name().unwrap().to_str().unwrap();
        let file = temp.path().join(format!("{name} é.txt"));
        fs::write(&file, "new").unwrap();
        #[cfg(unix)]
        let link = {
            let link = temp.path().join(format!("{name} link"));
            std::os::unix::fs::symlink(&folder, &link).unwrap();
            link
        };
        let paths = [
            file,
            #[cfg(unix)]
            link,
        ];
        for path in &paths {
            assert_eq!(SystemTrash.check(path), Ok(()));
            assert_eq!(SystemTrash.put(path), Ok(()));
            assert!(fs::symlink_metadata(path).is_err());
            // Dipindahkan, bukan dihapus.
            #[cfg(not(target_os = "macos"))]
            {
                let items = ::trash::os_limited::list().unwrap();
                let name = path.file_name().unwrap();
                assert!(items.iter().any(|item| item.name == *name), "{name:?}");
            }
        }
        assert!(SystemTrash.put(&paths[0]).is_err());
        assert_eq!(fs::read(folder.join("content")).unwrap(), b"important");
    }
}
