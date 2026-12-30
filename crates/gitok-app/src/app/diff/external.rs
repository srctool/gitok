//! Berikan salinan kedua sisi diff, bukan path asli di working tree.
use super::Gitok;
use crate::i18n::{changes as messages, review as review_text};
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
            self.notice = Some(String::from(review_text::CHOOSE_EXTERNAL_DIFF).into());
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
            gitok_core::launch(command).map_err(|err| messages::launch_diff(&program, err))?;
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
            return Err(messages::unavailable_tool(path));
        }
    };
    gitok_core::find_program(name).ok_or_else(|| messages::missing_tool(name))
}

pub(super) fn copies(
    names: [&Path; 2],
    pair: [FileContent; 2],
) -> Result<(TempDir, [PathBuf; 2]), String> {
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
    let folder = builder.tempdir_in(base).map_err(messages::prepare_diff)?;
    let mut paths = [PathBuf::new(), PathBuf::new()];
    for (i, content) in pair.into_iter().enumerate() {
        let (directory, side) = [("Before", messages::BEFORE), ("After", messages::AFTER)][i];
        let data = match content {
            FileContent::Missing => vec![],
            FileContent::Bytes(bytes) => bytes,
            FileContent::TooLarge => {
                return Err(messages::diff_limit(side));
            }
            FileContent::Unavailable => {
                return Err(messages::unavailable_version(side));
            }
        };
        let name = names[i].file_name().ok_or(review_text::NO_FILENAME)?;
        let dir = folder.path().join(directory);
        fs::create_dir(&dir).map_err(messages::prepare_diff)?;
        paths[i] = dir.join(name);
        fs::write(&paths[i], data).map_err(messages::prepare_diff)?;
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
        let error = copies(names, [FileContent::Missing, FileContent::Unavailable]).unwrap_err();
        assert_eq!(
            error,
            "The After version is unavailable. Refresh the diff and try again."
        );
        let error = copies(names, [FileContent::TooLarge, FileContent::Missing]).unwrap_err();
        assert_eq!(error, "Before exceeds the 16 MiB external diff limit.");
    }
    #[test]
    fn missing_executable_reports_where_to_fix_the_choice() {
        let dir = tempfile::tempdir().unwrap();
        let error = executable(&DiffTool::Custom(dir.path().join("gone"))).unwrap_err();
        assert!(error.contains("gone") && error.contains("Settings"));
    }
}
