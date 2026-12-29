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
