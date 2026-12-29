pub(crate) const REVIEW: &str = "Review branch stack";
pub(crate) const MORE: &str = "Load all open pull requests before reviewing dependencies.";
pub(crate) const HINT: &str = "Local branches, base first. Rebase switches to the named branch and rewrites its commits. No push. If a conflict occurs, resolve it and use Continue or Abort in History. Reopen this review after each step.";
pub(crate) const CURRENT: &str = "Up to date";
pub(crate) const DONE: &str = "Rebased one local branch. Reopen the stack to review the next step.";
pub(crate) const PUSH: &str = "Review push for current branch";
pub(crate) fn layer(row: &gitok_core::StackLayer) -> String {
    format!(
        "#{} · {} → {} · {}",
        row.number,
        row.branch,
        row.base,
        if row.affected {
            format!("{} commits to replay", row.commits.len())
        } else {
            CURRENT.into()
        }
    )
}
pub(crate) fn confirm(row: &gitok_core::StackLayer) -> String {
    format!("Rebase {} onto {}", row.branch, row.base)
}
