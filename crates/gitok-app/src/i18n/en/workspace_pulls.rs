use gitok_core::hosting::{ChangeRequest, PullGroup};
pub(crate) const TITLE: &str = "Workspace pull requests";
pub(crate) const HELP: &str = "Open PRs from the GitHub sources chosen in Remotes. Add Task: or Depends on: on a separate line in the description.";
pub(crate) const NONE: &str = "No open pull requests to display.";
pub(crate) const MORE: &str = "Load more";
pub(crate) const REFRESH: &str = "Refresh";
pub(crate) const COMPOSE: &str = "Compose PR";
pub(crate) const NEED_PUSH: &str =
    "Compose is available after a confirmed push to this GitHub source.";
pub(crate) const REVIEW: &str = "Details & worktree";
pub(crate) const CI: &str = "Actions";
pub(crate) const CHANGED: &str = "The workspace or GitHub source changed. Reopen this panel.";
pub(crate) fn missing(n: usize) -> String {
    format!("{n} repositories without a GitHub source. Choose a source in Remotes.")
}
pub(crate) fn heading(group: &PullGroup) -> String {
    match group {
        PullGroup::Task(task) => format!("Task · {task}"),
        PullGroup::Issue(issue) => format!("Issue · {issue}"),
        PullGroup::Repository(repo) => format!("{repo} · No linked issue or task"),
    }
}
pub(crate) fn status(slug: &str, count: usize, account: &str) -> String {
    format!("{slug} · {count} loaded · @{account}")
}
pub(crate) fn title(slug: &str, p: &ChangeRequest) -> String {
    format!("{slug}#{}  {}", p.number, p.title)
}
pub(crate) fn facts(p: &ChangeRequest) -> String {
    let review = if p.draft {
        "Draft"
    } else {
        p.review.as_deref().unwrap_or("Unknown")
    };
    let ci = p.checks.as_deref().unwrap_or("Unknown");
    format!(
        "{} → {}  ·  Review {review}  ·  CI {ci}",
        p.source, p.target
    )
}
pub(crate) fn dependencies(links: Vec<String>) -> String {
    if links.is_empty() {
        "No known dependencies".into()
    } else {
        format!("Depends on {}", links.join(", "))
    }
}
