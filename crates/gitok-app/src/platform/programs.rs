//! Program lain yang bisa membuka folder repo: terminal, editor, dan pengelola
//! file.
//!
//! Hanya yang dikenal di sini yang ditawarkan, karena setiap terminal punya cara
//! sendiri untuk menerima foldernya.

use std::path::Path;

use gitok_core::GitError;

/// Sebutan untuk membuka folder di pengelola file milik sistem.
pub(crate) const SHOW_FILES: &str = if cfg!(target_os = "macos") {
    "Show in Finder"
} else if cfg!(windows) {
    "Show in File Explorer"
} else {
    "Show in the file manager"
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Terminal,
    Editor,
}

#[derive(Debug)]
pub(crate) struct Program {
    /// Disimpan di pengaturan, jadi tidak boleh berubah.
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    start: system::Start,
}

impl Kind {
    pub(crate) const ALL: [Self; 2] = [Self::Terminal, Self::Editor];

    fn known(self) -> &'static [Program] {
        match self {
            Self::Terminal => system::TERMINALS,
            Self::Editor => system::EDITORS,
        }
    }

    /// Yang terpasang di komputer ini, dari yang paling diutamakan. Memblokir,
    /// jadi panggil dari thread latar belakang.
    pub(crate) fn installed(self) -> Vec<&'static Program> {
        let known = self.known().iter();
        known
            .filter(|program| system::is_installed(&program.start))
            .collect()
    }
}

impl Program {
    pub(crate) fn open_line(&self, path: &Path, line: usize) -> Result<(), String> {
        if !path.is_absolute() || !path.is_file() || line == 0 {
            return Err("The reviewed file is no longer available.".into());
        }
        let program = system::editor_program(self)
            .ok_or_else(|| format!("The command for {} is unavailable.", self.name))?;
        let mut cmd = gitok_core::program_command(program);
        cmd.args(line_arguments(self.id, path, line));
        gitok_core::launch(cmd).map_err(|e| format!("Could not open {}. {e}", self.name))
    }

    /// Buka `folder`. Memblokir sampai programnya dimulai.
    pub(crate) fn open(&self, folder: &Path) -> Result<(), String> {
        if !folder.is_dir() {
            return Err(GitError::NoFolder(folder.to_owned()).to_string());
        }
        system::open(&self.start, folder)
            .map_err(|reason| format!("{} could not be opened. {reason}", self.name))
    }
}

fn line_arguments(id: &str, path: &Path, line: usize) -> Vec<std::ffi::OsString> {
    let mut target = path.as_os_str().to_owned();
    match id {
        "xcode" => vec![
            "xed".into(),
            "--line".into(),
            line.to_string().into(),
            target,
        ],
        "idea" | "pycharm" | "webstorm" | "rustrover" => {
            vec!["--line".into(), line.to_string().into(), target]
        }
        _ => {
            target.push(format!(":{line}"));
            if matches!(id, "zed" | "sublime") {
                vec![target]
            } else {
                vec!["--goto".into(), target]
            }
        }
    }
}

/// Alasan folder tidak bisa dibuka di pengelola file. Memblokir.
pub(crate) fn no_file_manager(folder: &Path) -> Option<String> {
    if !folder.is_dir() {
        return Some(GitError::NoFolder(folder.to_owned()).to_string());
    }
    // Di OS lain pengelola filenya bagian dari sistem.
    let is_missing =
        cfg!(all(unix, not(target_os = "macos"))) && gitok_core::find_program("xdg-open").is_none();
    is_missing.then(|| "xdg-open was not found. Install xdg-utils to open folders.".to_owned())
}

/// Buka folder di pengelola file host. Dipakai di Flatpak, karena portal sistem
/// di dalam sandbox tidak selalu melihat folder repo.
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn reveal(folder: &Path) -> Result<(), String> {
    if let Some(reason) = no_file_manager(folder) {
        return Err(reason);
    }
    let program = gitok_core::find_program("xdg-open")
        .ok_or_else(|| "xdg-open was not found. Install xdg-utils to open folders.".to_owned())?;
    let mut command = gitok_core::program_command(program);
    command.arg(folder);
    gitok_core::launch(command).map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
mod system {
    use std::{path::Path, process::Command};

    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;

    use super::Program;

    /// Bundle identifier. Aplikasinya bisa terpasang di folder mana saja.
    pub(super) type Start = &'static str;

    const fn app(id: &'static str, name: &'static str, start: Start) -> Program {
        Program { id, name, start }
    }

    pub(super) const TERMINALS: &[Program] = &[
        app("terminal", "Terminal", "com.apple.Terminal"),
        app("iterm", "iTerm", "com.googlecode.iterm2"),
        app("ghostty", "Ghostty", "com.mitchellh.ghostty"),
        app("warp", "Warp", "dev.warp.Warp-Stable"),
    ];

    pub(super) const EDITORS: &[Program] = &[
        app("vscode", "VS Code", "com.microsoft.VSCode"),
        app("cursor", "Cursor", "com.todesktop.230313mzl4w4u92"),
        app("windsurf", "Windsurf", "com.exafunction.windsurf"),
        app("vscodium", "VSCodium", "com.vscodium"),
        app("zed", "Zed", "dev.zed.Zed"),
        app("sublime", "Sublime Text", "com.sublimetext.4"),
        app("idea", "IntelliJ IDEA", "com.jetbrains.intellij"),
        app("webstorm", "WebStorm", "com.jetbrains.WebStorm"),
        app("pycharm", "PyCharm", "com.jetbrains.pycharm"),
        app("rustrover", "RustRover", "com.jetbrains.rustrover"),
        app("xcode", "Xcode", "com.apple.dt.Xcode"),
    ];

    pub(super) fn editor_program(program: &Program) -> Option<std::path::PathBuf> {
        if program.id == "xcode" {
            return Some("/usr/bin/xcrun".into());
        }
        let workspace = NSWorkspace::sharedWorkspace();
        let app =
            workspace.URLForApplicationWithBundleIdentifier(&NSString::from_str(program.start))?;
        let root = std::path::PathBuf::from(app.path()?.to_string()).join("Contents");
        let cli = match program.id {
            "vscode" => "Resources/app/bin/code",
            "cursor" => "Resources/app/bin/cursor",
            "windsurf" => "Resources/app/bin/windsurf",
            "vscodium" => "Resources/app/bin/codium",
            "zed" => "MacOS/cli",
            "sublime" => "SharedSupport/bin/subl",
            "idea" => "MacOS/idea",
            "webstorm" => "MacOS/webstorm",
            "pycharm" => "MacOS/pycharm",
            "rustrover" => "MacOS/rustrover",
            _ => return None,
        };
        let file = root.join(cli);
        file.is_file().then_some(file)
    }

    pub(super) fn is_installed(bundle: &Start) -> bool {
        let bundle = NSString::from_str(bundle);
        let workspace = NSWorkspace::sharedWorkspace();
        let app = workspace.URLForApplicationWithBundleIdentifier(&bundle);
        app.is_some()
    }

    pub(super) fn open(bundle: &Start, folder: &Path) -> Result<(), String> {
        let mut command = Command::new("/usr/bin/open");
        command.args(["-b", bundle]).arg(folder);
        let output = command.output().map_err(|error| error.to_string())?;
        if output.status.success() {
            return Ok(());
        }
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    use std::{
        ffi::OsString,
        path::{Path, PathBuf},
        process::Command,
    };

    use super::Program;

    /// Diganti dengan foldernya. Folder itu juga selalu menjadi direktori kerja.
    const FOLDER: &str = "{folder}";

    #[derive(Debug)]
    pub(super) struct Start {
        /// Namanya di PATH. Bisa berbeda di setiap distribusi.
        programs: &'static [&'static str],
        arguments: &'static [&'static str],
        in_console: bool,
    }

    const fn terminal(
        id: &'static str,
        name: &'static str,
        programs: &'static [&'static str],
        arguments: &'static [&'static str],
    ) -> Program {
        let start = Start {
            programs,
            arguments,
            in_console: false,
        };
        Program { id, name, start }
    }

    const fn editor(
        id: &'static str,
        name: &'static str,
        programs: &'static [&'static str],
    ) -> Program {
        terminal(id, name, programs, &[FOLDER])
    }

    /// Program konsol, yang butuh jendela untuk tampil.
    #[cfg(windows)]
    const fn shell(
        id: &'static str,
        name: &'static str,
        programs: &'static [&'static str],
    ) -> Program {
        let start = Start {
            programs,
            arguments: &[],
            in_console: true,
        };
        Program { id, name, start }
    }

    #[cfg(windows)]
    pub(super) const TERMINALS: &[Program] = &[
        // Bukan foldernya: titik koma di namanya dianggap pemisah perintah.
        terminal(
            "windows-terminal",
            "Windows Terminal",
            &["wt"],
            &["-d", "."],
        ),
        shell("pwsh", "PowerShell 7", &["pwsh"]),
        shell("powershell", "PowerShell", &["powershell"]),
        shell("cmd", "Command Prompt", &["cmd"]),
    ];

    #[cfg(not(windows))]
    pub(super) const TERMINALS: &[Program] = &[
        // Pilihan pengguna di Debian, Ubuntu, dan turunannya.
        terminal("default", "Default terminal", &["x-terminal-emulator"], &[]),
        terminal(
            "gnome-terminal",
            "GNOME Terminal",
            &["gnome-terminal"],
            &["--working-directory={folder}"],
        ),
        terminal(
            "gnome-console",
            "GNOME Console",
            &["kgx"],
            &["--working-directory={folder}"],
        ),
        terminal(
            "ptyxis",
            "Ptyxis",
            &["ptyxis"],
            &["--new-window", "--working-directory={folder}"],
        ),
        terminal("konsole", "Konsole", &["konsole"], &["--workdir", FOLDER]),
        terminal(
            "xfce4-terminal",
            "Xfce Terminal",
            &["xfce4-terminal"],
            &["--working-directory={folder}"],
        ),
        terminal(
            "ghostty",
            "Ghostty",
            &["ghostty"],
            &["--working-directory={folder}"],
        ),
        terminal("kitty", "kitty", &["kitty"], &["--directory", FOLDER]),
        terminal(
            "alacritty",
            "Alacritty",
            &["alacritty"],
            &["--working-directory", FOLDER],
        ),
        terminal(
            "wezterm",
            "WezTerm",
            &["wezterm"],
            &["start", "--cwd", FOLDER],
        ),
        terminal("foot", "foot", &["foot"], &["--working-directory={folder}"]),
        terminal("xterm", "XTerm", &["xterm"], &[]),
    ];

    pub(super) const EDITORS: &[Program] = &[
        editor("vscode", "VS Code", &["code"]),
        editor("cursor", "Cursor", &["cursor"]),
        editor("windsurf", "Windsurf", &["windsurf"]),
        editor("vscodium", "VSCodium", &["codium"]),
        editor("zed", "Zed", &["zed", "zeditor"]),
        editor("sublime", "Sublime Text", &["subl"]),
        editor("idea", "IntelliJ IDEA", &["idea", "idea64"]),
        editor("webstorm", "WebStorm", &["webstorm", "webstorm64"]),
        editor("pycharm", "PyCharm", &["pycharm", "pycharm64"]),
        editor("rustrover", "RustRover", &["rustrover", "rustrover64"]),
    ];

    pub(super) fn editor_program(program: &Program) -> Option<PathBuf> {
        find(&program.start)
    }

    pub(super) fn is_installed(start: &Start) -> bool {
        find(start).is_some()
    }

    fn find(start: &Start) -> Option<PathBuf> {
        let mut names = start.programs.iter();
        names.find_map(|name| gitok_core::find_program(name))
    }

    pub(super) fn open(start: &Start, folder: &Path) -> Result<(), String> {
        let program = find(start).ok_or("It is no longer installed.")?;
        let mut command = if start.in_console {
            let window = gitok_core::find_program("conhost").ok_or("conhost was not found.")?;
            let mut command = Command::new(window);
            command.arg(program);
            command
        } else {
            gitok_core::program_command(program)
        };
        command
            .args(
                start
                    .arguments
                    .iter()
                    .map(|argument| fill(argument, folder)),
            )
            .current_dir(folder);
        gitok_core::launch(command).map_err(|error| error.to_string())
    }

    fn fill(argument: &str, folder: &Path) -> OsString {
        let Some((before, after)) = argument.split_once(FOLDER) else {
            return argument.into();
        };
        let mut filled = OsString::from(before);
        filled.push(folder);
        filled.push(after);
        filled
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn editor_arguments_keep_the_path_and_line_together() {
        let file = Path::new("a folder/one file.rs");
        assert_eq!(
            line_arguments("vscode", file, 12),
            ["--goto", "a folder/one file.rs:12"]
        );
        assert_eq!(line_arguments("zed", file, 12), ["a folder/one file.rs:12"]);
        assert_eq!(
            line_arguments("idea", file, 12),
            ["--line", "12", "a folder/one file.rs"]
        );
        assert_eq!(
            line_arguments("xcode", file, 12),
            ["xed", "--line", "12", "a folder/one file.rs"]
        );
    }

    #[test]
    fn every_program_can_be_told_apart() {
        for kind in Kind::ALL {
            let ids = kind.known().iter().map(|program| program.id);
            assert_eq!(ids.collect::<HashSet<_>>().len(), kind.known().len());
        }
    }

    #[test]
    fn a_folder_that_is_gone_starts_nothing() {
        let temp = tempfile::TempDir::new().unwrap();
        let gone = temp.path().join("missing");
        for program in Kind::ALL.into_iter().flat_map(Kind::known) {
            let reason = program.open(&gone).unwrap_err();
            assert!(reason.contains("was not found"), "{reason}");
        }
        assert!(no_file_manager(&gone).is_some());
    }
}
