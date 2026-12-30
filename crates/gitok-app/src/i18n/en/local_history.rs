pub(crate) const TITLE: &str = "Local History";
pub(crate) const SAVE: &str = "Save working file";
pub(crate) const COMPARE: &str = "Compare";
pub(crate) const REMOVE: &str = "Remove";
pub(crate) const CONFIRM: &str = "Confirm removal";
pub(crate) const BACK: &str = "Back to versions";
pub(crate) const RESTORE: &str = "Restore working file";
pub(crate) const PROGRESS: &str = "Restoring local version";
pub(crate) const DONE: &str = "Local version restored. Staging is unchanged.";
pub(crate) const NOTE: &str = "Manual saves only. Text up to 512 KiB is stored unencrypted outside Git for up to 7 days, 256 versions or 8 MiB. Avoid secrets.";
pub(crate) const EMPTY: &str =
    "No saved versions here. Right-click a file in Changes to save a version.";
pub(crate) const PREVIEW: &str =
    "Current → saved. Restore backs up the current file and leaves staging unchanged.";
pub(crate) const MISSING: &str = "File missing. Restore recreates it without staging.";
pub(crate) const SAME: &str = "The working file already matches this version.";
pub(crate) const MOVED: &str = "The repository changed. Open Local History again.";
pub(crate) const NO_FOLDER: &str = "Cannot locate the local settings folder.";
pub(crate) const SAVED: &str = "Working file saved to Local History.";
pub(crate) fn version(v: &gitok_core::local_history::Version) -> String {
    let time = jiff::Timestamp::from_millisecond(v.saved())
        .map(|t| t.strftime("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_default();
    format!("{time} · {} bytes", v.bytes())
}
