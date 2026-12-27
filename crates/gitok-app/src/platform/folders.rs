//! Letak file milik pengguna yang disimpan Gitok.

use std::{env, path::PathBuf};

use crate::channel;

/// Folder pengaturan kanal ini, sesuai kebiasaan sistemnya. Belum tentu ada;
/// `None` bila sistem tidak memberi tahu folder pengguna.
pub(crate) fn settings() -> Option<PathBuf> {
    if let Some(folder) = portable_data() {
        return Some(folder);
    }
    if cfg!(target_os = "macos") {
        let library = env::home_dir()?.join("Library/Application Support");
        Some(library.join(channel::BUNDLE_ID))
    } else if cfg!(windows) {
        Some(absolute("APPDATA")?.join(channel::NAME))
    } else {
        let folder = absolute("XDG_CONFIG_HOME").or_else(|| Some(env::home_dir()?.join(".config")));
        Some(folder?.join(channel::NAME.to_lowercase().replace(' ', "-")))
    }
}

/// Paket portable menyimpan pengaturan di samping programnya.
fn portable_data() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    portable_data_beside(&exe)
}

fn portable_data_beside(exe: &std::path::Path) -> Option<PathBuf> {
    let folder = exe.parent()?;
    folder
        .join("portable")
        .is_file()
        .then(|| folder.join("data"))
}

/// Folder relatif di sini berarti salah atur, dan menurut XDG diabaikan.
fn absolute(variable: &str) -> Option<PathBuf> {
    let folder = PathBuf::from(env::var_os(variable)?);
    folder.is_absolute().then_some(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_channel_has_its_own_folder() {
        let folder = settings().unwrap();
        let name = folder.file_name().unwrap().to_str().unwrap();
        let (dev, production) = if cfg!(target_os = "macos") {
            ("local.gitok.dev", "local.gitok")
        } else if cfg!(windows) {
            ("Gitok Dev", "Gitok")
        } else {
            ("gitok-dev", "gitok")
        };
        let expected = if channel::PRODUCTION { production } else { dev };
        assert_eq!(name, expected);
        assert!(folder.is_absolute());
    }

    #[test]
    fn a_portable_marker_keeps_settings_beside_the_program() {
        let temp = tempfile::TempDir::new().unwrap();
        let exe = temp.path().join("Gitok.exe");
        std::fs::write(&exe, []).unwrap();
        assert_eq!(portable_data_beside(&exe), None);
        std::fs::write(temp.path().join("portable"), []).unwrap();
        assert_eq!(portable_data_beside(&exe), Some(temp.path().join("data")));
    }
}
