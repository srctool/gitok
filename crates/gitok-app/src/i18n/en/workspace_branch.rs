pub(crate) const TITLE: &str = "Workspace branches";
pub(crate) const CREATE: &str = "Create and switch";
pub(crate) const SWITCH: &str = "Switch to existing";
pub(crate) const REVIEW: &str = "Review selected";
pub(crate) const APPLY: &str = "Apply to ready repositories";
pub(crate) const EDIT: &str = "Edit selection";
pub(crate) const RETRY: &str = "Review unfinished";
pub(crate) const READY: &str = "Ready";
pub(crate) const CURRENT: &str = "Already on this branch";
pub(crate) const DONE: &str = "Done";
pub(crate) const RUNNING: &str = "Queued or running…";
pub(crate) const MOVED: &str = "Repository no longer in this workspace.";
pub(crate) fn source(head: &str, count: usize) -> String {
    format!("{head} · local changes {count}")
}

pub(crate) const SETS: &str = "Branch sets";
pub(crate) const TASK: &str = "Task name";
pub(crate) const SAVE: &str = "Save current branches";
pub(crate) const SAVED: &str = "Saved. Select a task to review its branches.";
pub(crate) const REVIEW_SETS: &str =
    "Select a saved task to review. Only Activate switches branches.";
pub(crate) const SELECT: &str = "Select repositories to save their current branches.";
pub(crate) const INVALID: &str =
    "Enter a task name and select repositories with existing local branches.";
pub(crate) const DUPLICATE: &str = "This task name is already in use.";
pub(crate) const ACTIVATE: &str = "Activate";
pub(crate) const PARTIAL: &str = "Activate ready repositories";
pub(crate) const REMOVE: &str = "Remove";
pub(crate) const CONFIRM: &str = "Confirm removal";
pub(crate) const BACK: &str = "Back to branch sets";
pub(crate) const STALE: &str = "The current branch changed. Reopen Workspace branches to refresh.";
