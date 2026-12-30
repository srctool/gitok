pub(crate) const TITLE: &str = "Ignore…";
pub(crate) const TEAM: &str = "Team · .gitignore";
pub(crate) const LOCAL: &str = "Local · .git/info/exclude";
pub(crate) const FILE: &str = "File";
pub(crate) const FOLDER: &str = "Folder";
pub(crate) const EXTENSION: &str = "Extension";
pub(crate) const REVIEW: &str = "Selected file and matching untracked paths. Nested rules may override the pattern. Other tracked files stay tracked.";
pub(crate) const SHARE: &str = "Stage and commit .gitignore separately to share the rule.";
pub(crate) const KEEP: &str = "The file stays on disk. The local rule is not shared.";
pub(crate) const UNSTAGE: &str = "The selected new file will leave staging and stay on disk.";
pub(crate) const DELETE: &str = "The file stays on disk. The next commit records its deletion from the shared repository, even with a local rule. Earlier commits keep its contents.";
pub(crate) const CONFIRM: &str = "Add ignore rule";
pub(crate) const CONFIRM_UNSTAGE: &str = "Unstage & Ignore";
pub(crate) const CONFIRM_DELETE: &str = "Ignore & Stop Tracking";
pub(crate) const PROGRESS: &str = "Updating ignore rules";
pub(crate) const DONE: &str = "Ignore rule added. The file is still on disk.";
pub(crate) fn existing(rule: &str) -> String {
    format!("Current rule · {rule}")
}
