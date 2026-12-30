pub(crate) const TITLE: &str = "Workspace release manager";
pub(crate) const HELP: &str = "Enter a version tag and optional previous tag for each repository. Leave the version blank to skip it. Review checks HEAD, staging and nested submodule pointers.";
pub(crate) const REVIEW: &str = "Review plan";
pub(crate) const AGAIN: &str = "Edit plan";
pub(crate) const VERSION: &str = "Version tag";
pub(crate) const BASE: &str = "Previous tag";
pub(crate) const PUBLISHED: &str = "Published in this window";
pub(crate) const CREATED: &str = "Created locally. Review the plan again before publishing.";
pub(crate) const EXISTS: &str = "Already tagged locally";
pub(crate) const NEW: &str = "Ready to tag locally";
pub(crate) const EMPTY: &str = "Enter at least one version tag.";
pub(crate) const NOTES: &str = "Copy changelog";
pub(crate) const CHANGED: &str = "The workspace changed. Reopen the release manager.";
pub(crate) const RUNNING: &str = "In progress";
pub(crate) fn target(sha: &str, count: usize) -> String {
    format!("HEAD {sha} · {count} submodule pointers verified")
}
pub(crate) fn failure(message: &str) -> String {
    format!("Last attempt failed · {message}")
}
