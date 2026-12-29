pub(crate) const FIELDS: [&str; 4] = [
    "Title",
    "Description",
    "Reviewer usernames, comma-separated",
    "Labels, comma-separated",
];
pub(crate) const DRAFT: &str = "Draft pull request";
pub(crate) const PUBLISH: &str = "Create pull request";
pub(crate) const PREVIEW: &str = "Review diff";
pub(crate) const SAVE: &str = "Save locally";
pub(crate) const SAVED: &str = "Draft saved locally.";
pub(crate) const WAIT: &str = "Checking GitHub…";
pub(crate) const SENDING: &str = "Creating pull request…";
pub(crate) const STALE: &str = "The current repository or branch changed. Reopen the comparison.";
pub(crate) const FAILED: &str = "Draft saved. Check GitHub for an existing PR before trying again.";
pub(crate) const REVIEWERS: &str = "Could not confirm reviewer requests. Check the PR on GitHub.";
pub(crate) const LABELS: &str = "Could not confirm labels. Check the PR on GitHub.";
pub(crate) const CREATED: &str = "Pull request created.";
pub(crate) const DISCLOSURE: &str = "Review saves a local draft and reads the comparison from GitHub. Only Create pull request sends the form.";
pub(crate) fn preview(user: &str, base: &str, head: &str) -> String {
    format!("GitHub account @{user} · {} → {}", &base[..12], &head[..12])
}
pub(crate) fn issues(items: &[String]) -> String {
    format!("Closing references in description · {}", items.join(", "))
}
