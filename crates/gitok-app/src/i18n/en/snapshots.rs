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

pub(crate) const COMPARE: &str = "Compare";
pub(crate) const REVIEW_RESTORE: &str = "Compare before restoring";
pub(crate) const RESTORE: &str = "Restore this repository";
pub(crate) const CURRENT: &str = "Captured paths already match.";
pub(crate) const INDEX: &str = "Staging";
pub(crate) const WORKING: &str = "Working file";
pub(crate) const DELETE: &str = "Delete working file";
pub(crate) const LINK: &str = "Submodule pointer";
pub(crate) const PROGRESS: &str = "Restoring repository snapshot";
pub(crate) const DONE: &str = "Reviewed snapshot restored in this repository.";
pub(crate) const HELP: &str = "Current → saved. Choose a change to inspect it. Restore applies all listed changes for one repository. Other paths, branches and checkouts stay in place.";
pub(crate) const MODE: &str =
    "No text changes. This operation changes file presence or permissions.";

pub(crate) const REMOVE: &str = "Delete";
pub(crate) const CONFIRM: &str = "Confirm deletion";
pub(crate) const LIMITS: &str = "Storage limits";
pub(crate) const DAYS: &str = "Retention";
pub(crate) const SPACE: &str = "Quota";
pub(crate) const APPLY: &str = "Apply limits";
pub(crate) const EXPIRE: &str = "These limits affect all workspaces in this app channel. Applying a shorter retention permanently removes expired snapshots. A smaller quota will be rejected if the remaining snapshots do not fit.";
pub(crate) fn days(n: u32) -> String {
    format!("{n} days")
}
pub(crate) fn space(n: u32) -> String {
    format!("{n} MiB")
}
pub(crate) fn usage(bytes: usize, limits: gitok_core::snapshots::Limits) -> String {
    format!(
        "All workspaces · {bytes} bytes of {} MiB · {} days",
        limits.mib, limits.days
    )
}
