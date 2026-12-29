//! Versi 0 tidak punya penanda. Migrasi hanya ditulis saat pengguna menyimpan.
use super::{Content, FILE};
use crate::storage;
use serde::Deserialize;
use std::{
    fs,
    io::{self, ErrorKind, Write as _},
    path::Path,
};

const VERSION: u64 = 1;
const BACKUP: &str = "settings.json.bak";

enum Source {
    Missing,
    Valid(Box<Content>, Vec<u8>),
    Broken(io::Error),
}

// Periksa versi sebelum deserialisasi penuh. Versi baru mungkin juga
// mengubah tipe kolom lama dan tidak boleh dianggap sebagai file rusak.
fn read(folder: &Path, name: &str) -> io::Result<Source> {
    #[derive(Deserialize)]
    struct Header {
        #[serde(default)]
        schema_version: u64,
    }
    // Hanya file utama boleh ditautkan ke konfigurasi milik pengguna.
    if name == BACKUP && folder.join(name).is_symlink() {
        return Err(io::Error::other(
            "The settings backup must not be a symbolic link.",
        ));
    }
    let bytes = match fs::read(folder.join(name)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Source::Missing),
        Err(e) => return Err(e),
    };
    let header = match serde_json::from_slice::<Header>(&bytes) {
        Ok(header) => header,
        Err(e) => return Ok(Source::Broken(e.into())),
    };
    if header.schema_version > VERSION {
        return Err(io::Error::other(format!(
            "{name} uses settings version {}. Open it with a newer Gitok.",
            header.schema_version
        )));
    }
    match serde_json::from_slice::<Content>(&bytes) {
        Ok(mut content) => {
            content.schema_version = VERSION;
            Ok(Source::Valid(Box::new(content), bytes))
        }
        Err(e) => Ok(Source::Broken(e.into())),
    }
}

pub(super) fn load(folder: &Path) -> (Content, Option<String>) {
    let problem = match read(folder, FILE) {
        Ok(Source::Missing) => return Default::default(),
        Ok(Source::Valid(content, _)) => return (*content, None),
        Ok(Source::Broken(error)) => match read(folder, BACKUP) {
            Ok(Source::Valid(content, _)) => {
                return (
                    *content,
                    Some(format!(
                        "{FILE} could not be read. Using {BACKUP}. Save a preference to restore settings."
                    )),
                );
            }
            Ok(Source::Missing) => error.to_string(),
            Ok(Source::Broken(_)) | Err(_) => format!("Check both {FILE} and {BACKUP}."),
        },
        Err(e) => e.to_string(),
    };
    (
        Content::default(),
        Some(format!(
            "Your settings could not be read, so the defaults are used. {problem}"
        )),
    )
}

pub(super) fn save(folder: &Path, content: &mut Content) -> io::Result<()> {
    content.schema_version = VERSION;
    // Periksa ulang file yang akan diganti, termasuk bila diubah proses lain.
    let primary = read(folder, FILE)?;
    let backup = read(folder, BACKUP)?;
    match primary {
        Source::Missing => storage::write(folder, BACKUP, content)?,
        Source::Valid(_, bytes) => {
            storage::write_atomic(folder, BACKUP, |file| file.write_all(&bytes))?;
        }
        Source::Broken(_) => {
            if !matches!(backup, Source::Valid(..)) {
                return Err(io::Error::other(format!(
                    "Repair or move {FILE} before saving. No usable backup was found."
                )));
            }
        }
    }
    storage::write(folder, FILE, content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{platform::folders, settings::Settings};

    fn channel_dir(temp: &tempfile::TempDir) -> std::path::PathBuf {
        let channel = folders::settings().unwrap();
        let dir = temp.path().join(channel.file_name().unwrap());
        fs::create_dir(&dir).unwrap();
        dir
    }

    #[test]
    fn legacy_settings_upgrade_on_save_and_keep_unknown_fields() {
        let temp = tempfile::tempdir().unwrap();
        let dir = channel_dir(&temp);
        let file = dir.join(FILE);
        let legacy = r#"{"split_diff":true,"custom":{"keep":42}}"#;
        fs::write(&file, legacy).unwrap();
        let (mut settings, problem) = Settings::load(Some(dir.clone()));
        assert!(problem.is_none() && settings.split_diff());
        assert_eq!(fs::read_to_string(&file).unwrap(), legacy);
        assert!(!dir.join(BACKUP).exists());
        settings.set_reduce_motion(true).unwrap();
        let saved: serde_json::Value = storage::read(&dir, FILE).unwrap();
        assert_eq!(saved["schema_version"], 1);
        assert_eq!(saved["custom"]["keep"], 42);
        assert_eq!(fs::read_to_string(dir.join(BACKUP)).unwrap(), legacy);
        let (again, problem) = Settings::load(Some(dir));
        assert!(problem.is_none() && again.split_diff() && again.reduces_motion());
    }

    #[test]
    fn recovery_preserves_the_last_good_copy_until_a_successful_save() {
        let temp = tempfile::tempdir().unwrap();
        let dir = channel_dir(&temp);
        let load = || Settings::load(Some(dir.clone()));
        let mut settings = load().0;
        settings.set_split_diff(true).unwrap();
        let good = fs::read(dir.join(FILE)).unwrap();
        assert_eq!(fs::read(dir.join(BACKUP)).unwrap(), good);
        settings.set_split_diff(false).unwrap();
        for broken in ["{", r#"{"schema_version":1,"agent":37}"#] {
            fs::write(dir.join(FILE), broken).unwrap();
            let (mut recovered, problem) = load();
            assert!(problem.unwrap().contains(BACKUP));
            assert!(recovered.split_diff());
            assert_eq!(fs::read_to_string(dir.join(FILE)).unwrap(), broken);
            recovered.set_reduce_motion(true).unwrap();
            assert_eq!(fs::read(dir.join(BACKUP)).unwrap(), good);
            let (again, problem) = load();
            assert!(problem.is_none() && again.split_diff() && again.reduces_motion());
        }
    }

    #[test]
    fn neither_corrupt_files_nor_future_versions_are_overwritten() {
        let temp = tempfile::tempdir().unwrap();
        let dir = channel_dir(&temp);
        let load = || Settings::load(Some(dir.clone()));
        let future = r#"{"schema_version":2,"agent":37}"#;
        for (file, backup) in [
            (future, r#"{"split_diff":true}"#),
            ("{", "{"),
            ("{", future),
        ] {
            fs::write(dir.join(FILE), file).unwrap();
            fs::write(dir.join(BACKUP), backup).unwrap();
            let (mut settings, problem) = load();
            assert!(problem.is_some() && !settings.split_diff());
            assert!(settings.set_split_diff(true).is_err());
            assert!(!settings.split_diff());
            assert_eq!(fs::read_to_string(dir.join(FILE)).unwrap(), file);
            assert_eq!(fs::read_to_string(dir.join(BACKUP)).unwrap(), backup);
        }
    }

    #[test]
    fn recovery_also_reads_the_unversioned_backup_after_migration() {
        let temp = tempfile::tempdir().unwrap();
        let dir = channel_dir(&temp);
        let legacy = r#"{"split_diff":true}"#;
        fs::write(dir.join(FILE), legacy).unwrap();
        let load = || Settings::load(Some(dir.clone()));
        load().0.set_split_diff(false).unwrap();
        fs::write(dir.join(FILE), "{").unwrap();
        let (mut recovered, problem) = load();
        assert!(problem.unwrap().contains(BACKUP) && recovered.split_diff());
        recovered.set_reduce_motion(true).unwrap();
        assert_eq!(fs::read_to_string(dir.join(BACKUP)).unwrap(), legacy);
        let restored: serde_json::Value = storage::read(&dir, FILE).unwrap();
        assert_eq!(restored["schema_version"], 1);
        assert_eq!(restored["split_diff"], true);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_at_the_backup_path_cannot_replace_another_file() {
        let temp = tempfile::tempdir().unwrap();
        let dir = channel_dir(&temp);
        let other = dir.join("other.json");
        fs::write(&other, "{}").unwrap();
        std::os::unix::fs::symlink(&other, dir.join(BACKUP)).unwrap();
        let mut settings = Settings::load(Some(dir.clone())).0;
        assert!(settings.set_split_diff(true).is_err());
        assert_eq!(fs::read_to_string(other).unwrap(), "{}");
        assert!(!dir.join(FILE).exists());
    }

    #[test]
    fn failed_backup_leaves_the_primary_unchanged() {
        let temp = tempfile::tempdir().unwrap();
        let dir = channel_dir(&temp);
        fs::write(dir.join(FILE), "{}").unwrap();
        fs::create_dir(dir.join(BACKUP)).unwrap();
        let mut settings = Settings::load(Some(dir.clone())).0;
        assert!(settings.set_split_diff(true).is_err());
        assert!(!settings.split_diff());
        assert_eq!(fs::read_to_string(dir.join(FILE)).unwrap(), "{}");
    }
}
