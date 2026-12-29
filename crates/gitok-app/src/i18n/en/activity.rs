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
