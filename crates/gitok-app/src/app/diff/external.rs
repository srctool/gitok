//! Berikan salinan kedua sisi diff, bukan path asli di working tree.
use super::Gitok;
use crate::settings::DiffTool;
use gitok_core::FileContent;
use gpui_kit::{AppContext as _, Context};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

impl Gitok {
    pub(in crate::app) fn external_diff(&mut self, cx: &mut Context<Self>) {
        let Some(tool) = self.settings.diff_tool().cloned() else {
            self.notice =
                Some(String::from("Choose an External Diff Tool in Settings first.").into());
            cx.notify();
            return;
        };
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let Some(file) = self.navigation.tab().file.as_ref() else {
            return;
        };
        if file.change.is_submodule || !file.full_screen || file.shown.is_none() {
            return;
        }
        let source = file.source.clone();
        let change = file.change.clone();
        let opening = cx.background_spawn(async move {
            let program = executable(&tool)?;
            let pair = source.versions(&repo, &change);
            let before = change.original.as_deref().unwrap_or(&change.path);
            let (folder, paths) = copies([before, &change.path], pair)?;
            let mut command = gitok_core::program_command(&program);
            if tool == DiffTool::VsCode {
                command.arg("--diff");
            }
            command.args(paths);
            gitok_core::launch(command).map_err(|err| {
                format!(
                    "Could not open {}. Check External Diff Tool in Settings. {err}",
                    program.display()
                )
            })?;
            Ok::<_, String>(folder)
        });
        self.clear_news();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = opening.await;
            let _ = this.update(cx, |app, cx| {
                match result {
                    // Peluncur bisa keluar sebelum jendela pembanding membaca file.
                    Ok(folder) => app.outside.comparisons.push(folder),
                    Err(reason) => app.notice = Some(reason.into()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn executable(tool: &DiffTool) -> Result<PathBuf, String> {
    let name = match tool {
        DiffTool::Meld => "meld",
        DiffTool::KDiff3 => "kdiff3",
        DiffTool::VsCode => "code",
        DiffTool::Custom(path) => {
            if path.is_absolute() && path.is_file() {
                return Ok(path.clone());
            }
            return Err(format!(
                "{} is unavailable. Choose an executable in Settings → External Diff Tool.",
                path.display()
            ));
        }
    };
    gitok_core::find_program(name).ok_or_else(|| {
        format!("Could not find {name} on PATH. Install it or choose another External Diff Tool in Settings.")
    })
}

fn copies(names: [&Path; 2], pair: [FileContent; 2]) -> Result<(TempDir, [PathBuf; 2]), String> {
    let failure =
        |e: std::io::Error| format!("Could not prepare temporary files for comparison. {e}");
    let mut builder = tempfile::Builder::new();
    builder.prefix("gitok-diff-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    // Folder /tmp Flatpak tidak terlihat dari host.
    #[cfg(target_os = "linux")]
    let base = std::env::var_os("FLATPAK_ID")
        .and_then(|_| std::env::var_os("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(target_os = "linux"))]
    let base = std::env::temp_dir();
    let folder = builder.tempdir_in(base).map_err(failure)?;
    let mut paths = [PathBuf::new(), PathBuf::new()];
    for (i, content) in pair.into_iter().enumerate() {
        let side = ["Before", "After"][i];
        let data = match content {
            FileContent::Missing => vec![],
            FileContent::Bytes(bytes) => bytes,
            FileContent::TooLarge => {
                return Err(format!("{side} exceeds the 16 MiB external diff limit."));
            }
            FileContent::Unavailable => {
                return Err(format!(
                    "The {side} version is unavailable. Refresh the diff and try again."
                ));
            }
        };
        let name = names[i]
            .file_name()
            .ok_or("The file name is unavailable.")?;
        let dir = folder.path().join(side);
        fs::create_dir(&dir).map_err(failure)?;
        paths[i] = dir.join(name);
        fs::write(&paths[i], data).map_err(failure)?;
    }
    Ok((folder, paths))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_preserve_order_rename_and_bytes_and_are_cleaned_up() {
        let names = [Path::new("old/a b.txt"), Path::new("new/z.txt")];
        let (folder, [left, right]) = copies(
            names,
            [
                FileContent::Bytes(b"a\0b".to_vec()),
                FileContent::Bytes(b"new".to_vec()),
            ],
        )
        .unwrap();
        assert!(left.ends_with("Before/a b.txt"));
        assert!(right.ends_with("After/z.txt"));
        assert_eq!(fs::read(&left).unwrap(), b"a\0b");
        assert_eq!(fs::read(&right).unwrap(), b"new");
        drop(folder);
        assert!(!left.exists() && !right.exists());
    }
    #[test]
    fn only_missing_versions_are_empty() {
        let names = [Path::new("a"); 2];
        for index in 0..2 {
            let mut pair = [FileContent::Bytes(vec![1]), FileContent::Bytes(vec![1])];
            pair[index] = FileContent::Missing;
            let (_folder, paths) = copies(names, pair).unwrap();
            assert_eq!(fs::read(&paths[index]).unwrap(), Vec::<u8>::new());
            assert_eq!(fs::read(&paths[1 - index]).unwrap(), vec![1]);
        }
        for error in [FileContent::Unavailable, FileContent::TooLarge] {
            assert!(copies(names, [FileContent::Missing, error]).is_err());
        }
    }
    #[test]
    fn missing_executable_reports_where_to_fix_the_choice() {
        let dir = tempfile::tempdir().unwrap();
        let error = executable(&DiffTool::Custom(dir.path().join("gone"))).unwrap_err();
        assert!(error.contains("gone") && error.contains("Settings"));
    }
}
