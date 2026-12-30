pub(crate) const TITLE: &str = "Repository profiles";
pub(crate) const NAME: &str = "Profile name, e.g. Work, Personal or Client";
pub(crate) const HELP: &str = "A profile checks the Git author and committer in this repository across workspaces. Saving changes Gitok warnings only. Git configuration and commit authors stay unchanged.";
pub(crate) const INVALID: &str = "Choose an available repository and a valid profile name.";
pub(crate) const DUPLICATE: &str =
    "This profile already exists. Choose it from the list or use a different name.";
pub(crate) const IN_USE: &str = "Remove this profile from all repositories before deleting it.";
pub(crate) const CHANGED: &str =
    "The repository, identity or profile changed. Reopen the panel and review again.";
pub(crate) const CREATE: &str = "Use current identity";
pub(crate) const ASSIGN: &str = "Use profile";
pub(crate) const REMOVE: &str = "Use workspace default";
pub(crate) const FORGET: &str = "Delete unused profile";
pub(crate) const CHANGE: &str = "Change";
pub(crate) const CANCEL: &str = "Back";
pub(crate) const SAVE: &str = "Save changes";
pub(crate) const UNAVAILABLE: &str = "Identity unavailable";
pub(crate) const DEFAULT: &str = "Workspace default";
pub(crate) const REVIEW: &str = "Review profile change";
pub(crate) const SAVED: &str = "Repository profiles saved.";
pub(crate) const NO_CHECK: &str = "No expected identity";
pub(crate) const MATCH: &str = "The current Git identity matches.";
pub(crate) const MISMATCH: &str = "Gitok will warn about an identity mismatch.";
pub(crate) fn active(value: &str) -> String {
    format!("Active Git identity · {value}")
}
pub(crate) fn expected(name: &str, value: &str) -> String {
    format!("{name} · {value}")
}
pub(crate) fn change(before: &str, after: &str) -> String {
    format!("Before · {before}\nAfter · {after}")
}
pub(crate) fn delete(name: &str) -> String {
    format!("Delete unused profile “{name}” from Gitok? No repositories use it.")
}
pub(crate) fn label(profile: &str, identity: &str) -> String {
    format!("{profile} · {identity}")
}
