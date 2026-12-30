use gitok_core::snapshots::{Pointer, Repository, Snapshot};
pub(crate) const TITLE: &str = "Workspace snapshots";
pub(crate) const NAME: &str = "Snapshot name";
pub(crate) const PREVIEW: &str = "Review snapshot";
pub(crate) const SAVE: &str = "Save snapshot";
pub(crate) const BACK: &str = "Back";
pub(crate) const EMPTY: &str = "No snapshots saved for these repositories.";
pub(crate) const EXCLUDE: &str = "Exclude";
pub(crate) const RESET: &str = "Reset exclusions";
pub(crate) const NOTE: &str = "Capture working text, staging, HEAD and submodule pointers before running an agent or making changes. Stored locally without encryption. Exclude private files.";
pub(crate) const NO_FOLDER: &str = "Could not locate the local settings folder.";
pub(crate) const MOVED: &str = "The workspace changed. Review it again.";
pub(crate) const SAVED: &str = "Snapshot saved locally.";
pub(crate) fn label(s: &Snapshot, bytes: usize) -> String {
    let state = if s.partial() { "Partial" } else { "Complete" };
    let time = jiff::Timestamp::from_millisecond(s.saved())
        .map(|v| v.strftime("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_default();
    format!("{} · {time} · {state} · {bytes} bytes", s.name())
}
pub(crate) fn repo(r: &Repository) -> String {
    let name = r.path.display();
    if r.unavailable {
        return format!("{name} · skipped");
    }
    format!(
        "{name} · {} · {}",
        r.branch.as_deref().unwrap_or("detached"),
        r.head.as_deref().unwrap_or("no commits")
    )
}
pub(crate) fn entry(path: &std::path::Path, staged: bool, deleted: bool) -> String {
    let state = if staged {
        "index and working tree"
    } else {
        "working tree"
    };
    let suffix = if deleted { " · deleted" } else { "" };
    format!("{} · {state}{suffix}", path.display())
}
pub(crate) fn pointer(link: &Pointer) -> String {
    format!(
        "{} · index {} · checked out {}",
        link.path.display(),
        link.staged,
        link.checked_out.as_deref().unwrap_or("unavailable")
    )
}
