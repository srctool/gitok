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

#[test]
fn menu_labels_keep_the_channel_and_shortcut() {
    assert_eq!(quit("Gitok Dev"), "Quit Gitok Dev");
    assert_eq!(shortcut("東京", "⌘K ⌘P"), "東京 (⌘K ⌘P)");
}
