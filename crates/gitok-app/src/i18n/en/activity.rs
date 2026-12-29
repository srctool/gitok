pub(crate) const NEW_BRANCH_NAME: &str = "New branch name";
pub(crate) const CREATE_RECOVERY_BRANCH: &str = "Create recovery branch";
pub(crate) const READING_REFLOG: &str = "Reading local reflog…";
pub(crate) const EMPTY_REFLOG: &str = "No local reflog entries.";
pub(crate) const EMPTY_WINDOW: &str = "No Gitok operations for this repository in this window yet.";
pub(crate) const THIS_WINDOW: &str = "This window";
pub(crate) const LOCAL_REFLOG: &str = "Local reflog";
pub(crate) const PREVIEW_HELP: &str =
    "Only time, operation, duration and result are included. Review the JSON before sharing.";
pub(crate) const PREVIEW_DIAGNOSTICS: &str = "Preview diagnostics";
pub(crate) const RECOVERY_HELP: &str = "View a commit to inspect its files and choose Recover. Reflogs expire and cannot guarantee recovery of uncommitted changes.";
pub(crate) const COPY_JSON: &str = "Copy JSON";
pub(crate) const COPIED: &str = "Copied the previewed JSON.";
pub(crate) const SAVE_JSON: &str = "Save JSON…";
pub(crate) const SAVED: &str = "Saved the previewed JSON.";
pub(crate) const FILE_EXISTS: &str = "File already exists. Choose a new name.";

pub(crate) fn save_error(error: impl std::fmt::Display) -> String {
    format!("Could not save diagnostics. {error}")
}

pub(crate) fn choose_error(error: impl std::fmt::Display) -> String {
    format!("Could not choose a file. {error}")
}

pub(crate) fn recovery_description(oid: &str) -> String {
    format!(
        "Create a new branch at {oid}. Your current branch, staged changes and working files will stay in place."
    )
}

pub(crate) fn view_commit(oid: &str) -> String {
    format!("View {oid}")
}

pub(crate) fn review_undo(oid: &str) -> String {
    format!("Review undo {oid}")
}

pub(crate) const COMMIT_POINTERS: &str = "commit pointers";
pub(crate) const PULL: &str = "pull";
pub(crate) const COMMIT_STAGED: &str = "commit staged";
pub(crate) const PUSH: &str = "push";

pub(crate) fn sync_step(index: usize, total: usize, label: &str) -> String {
    format!(
        "Smart Sync {}/{} · {label}",
        super::number(index),
        super::number(total)
    )
}

pub(crate) fn delete_branch(name: &str) -> String {
    format!("delete branch {name}")
}

pub(crate) fn reflog(operation: &str, selector: &str) -> String {
    format!("{operation} · {selector}")
}

pub(crate) fn result(state: &str, step: &str) -> String {
    format!("{state} · {step}")
}

pub(crate) fn details(time: jiff::Timestamp, duration_ms: u128, branch: Option<&str>) -> String {
    let branch = branch.unwrap_or("Unknown branch");
    format!(
        "{} · {} ms · {branch}",
        super::utc_date_time(time),
        super::group_digits(&duration_ms.to_string())
    )
}

#[test]
fn event_counts_do_not_change_branch_names() {
    assert_eq!(sync_step(1, 1234, PUSH), "Smart Sync 1/1,234 · push");
    let time = jiff::Timestamp::UNIX_EPOCH;
    assert_eq!(
        details(time, 1234, Some("fix/東京-1234")),
        "1970-01-01 00:00:00 UTC · 1,234 ms · fix/東京-1234"
    );
    assert!(details(time, 0, None).ends_with("0 ms · Unknown branch"));
}
