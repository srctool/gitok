pub(crate) const SHOW_FILES: &str = if cfg!(target_os = "macos") {
    "Show in Finder"
} else if cfg!(windows) {
    "Show in File Explorer"
} else {
    "Show in the file manager"
};

pub(crate) const REVIEWED_FILE_MISSING: &str = "The reviewed file is no longer available.";
pub(crate) const XDG_MISSING: &str = "xdg-open was not found. Install xdg-utils to open folders.";
#[cfg(not(target_os = "macos"))]
pub(crate) const NOT_INSTALLED: &str = "It is no longer installed.";
#[cfg(not(target_os = "macos"))]
pub(crate) const CONHOST_MISSING: &str = "conhost was not found.";
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) const DEFAULT_TERMINAL: &str = "Default terminal";

pub(crate) fn command_missing(name: &str) -> String {
    format!("The command for {name} is unavailable.")
}

pub(crate) fn launch_error(name: &str, error: impl std::fmt::Display) -> String {
    format!("Could not open {name}. {error}")
}

pub(crate) fn open_error(name: &str, reason: &str) -> String {
    format!("{name} could not be opened. {reason}")
}

pub(crate) const FILE_MENU: &str = "File";
pub(crate) const SETTINGS_MENU: &str = "Settings…";
pub(crate) const PALETTE_MENU: &str = "Command Palette…";
pub(crate) const OPEN_MENU: &str = "Open Folder…";
pub(crate) const ESCAPE: &str = "Esc";

pub(crate) fn quit(name: &str) -> String {
    format!("Quit {name}")
}

pub(crate) fn shortcut(label: &str, key: &str) -> String {
    format!("{label} ({key})")
}

/// Sebutannya di sistem ini.
pub(crate) const TRASH_NAME: &str = if cfg!(windows) {
    "Recycle Bin"
} else {
    "Trash"
};

pub(crate) const MOVE_TO_TRASH: &str = if cfg!(windows) {
    "Move to Recycle Bin"
} else {
    "Move to Trash"
};

#[cfg(any(windows, target_os = "macos"))]
pub(crate) const INVALID_TRASH_PATH: &str = "The path is not valid.";
#[cfg(windows)]
pub(crate) const NETWORK_TRASH: &str = "Folders on the network have no Recycle Bin.";
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) const UNKNOWN_HOME: &str = "Your home folder is not known.";

#[cfg(any(test, all(unix, not(target_os = "macos"))))]
pub(crate) fn trash_not_writable(path: &std::path::Path) -> String {
    format!("{} cannot be written to.", path.display())
}

#[test]
fn trash_messages_keep_the_system_name_and_path() {
    assert_eq!(MOVE_TO_TRASH, format!("Move to {TRASH_NAME}"));
    assert_eq!(
        trash_not_writable(std::path::Path::new("/東京/Été/Trash")),
        "/東京/Été/Trash cannot be written to."
    );
}

#[test]
fn menu_labels_keep_the_channel_and_shortcut() {
    assert_eq!(quit("Gitok Dev"), "Quit Gitok Dev");
    assert_eq!(shortcut("東京", "⌘K ⌘P"), "東京 (⌘K ⌘P)");
}
