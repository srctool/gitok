pub(crate) const TITLE: &str = "Sparse checkout";
pub(crate) const FULL: &str = "Review full checkout";
pub(crate) const REVIEW: &str = "Review selected folders";
pub(crate) const APPLY: &str = "Apply checkout";
pub(crate) const EXPLAIN: &str = "Keep the selected folders and files directly inside their parent folders. Unselected files stay in Git history.";
pub(crate) const SEARCH: &str = "Filter folders";
pub(crate) const UPDATING: &str = "Updating sparse checkout…";
pub(crate) const DONE: &str = "Checkout updated.";
pub(crate) const STALE: &str = "Repository changed. Reopen Sparse checkout.";
pub(crate) fn summary(plan: &gitok_core::SparsePlan) -> String {
    let mode = if plan.full() {
        "Full checkout"
    } else {
        "Selected folders"
    };
    format!(
        "{mode} · {} files appear (+) · {} files leave this worktree (−)",
        plan.added().len(),
        plan.removed().len()
    )
}
pub(crate) fn count(selected: usize, total: usize) -> String {
    format!("{selected} selected · {total} matching folders")
}
