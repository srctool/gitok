pub(crate) const TITLE: &str = "Tag & release";
pub(crate) const NAME: &str = "New or existing tag";
pub(crate) const BASE: &str = "Previous tag (optional)";
pub(crate) const REVIEW: &str = "Review tag";
pub(crate) const HELP: &str = "Choose a previous tag to exclude its history. Leave it blank for the entire history through this commit, up to 500 commits.";
pub(crate) const CREATE: &str = "Create local tag";
pub(crate) const NOTE: &str = "Edit, save or copy the draft before closing. It is separate from the tag and is never sent to the remote.";
pub(crate) const GENERATE: &str = "Draft with git-cliff";
pub(crate) const PREVIEW: &str = "Preview from git-cliff";
pub(crate) const APPLY: &str = "Replace draft";
pub(crate) const KEEP: &str = "Keep my draft";
pub(crate) const SAVE: &str = "Save as…";
pub(crate) const SAVED: &str = "Draft saved.";
pub(crate) const EXISTS: &str = "This file already exists. Choose a new name.";
pub(crate) const COPY: &str = "Copy draft";
pub(crate) const COPIED: &str = "Draft copied.";
pub(crate) const EXISTING: &str =
    "This tag already points to this commit. Choose a destination to review publication.";
pub(crate) const NONE: &str = "No remote configured.";
pub(crate) const CHOOSE: &str = "Review push";
pub(crate) const PUBLISH: &str = "Publish tag";
pub(crate) const WARNING: &str = "This sends the selected tag and its reachable history. It may trigger remote workflows and create a release.";
pub(crate) const BACK: &str = "Back";
pub(crate) const MOVED: &str = "The selected repository or commit changed. Reopen the review.";
pub(crate) const CREATING: &str = "Creating local tag";
pub(crate) const PUBLISHING: &str = "Publishing tag";
pub(crate) fn created(name: &str) -> String {
    format!("Created {name} locally. Review the same tag to publish it.")
}
pub(crate) fn published(name: &str) -> String {
    format!("Published tag {name}.")
}
pub(crate) fn range(plan: &gitok_core::release::Release) -> String {
    format!(
        "{} → {} · {}",
        plan.previous().unwrap_or("Beginning"),
        plan.name(),
        plan.commit().subject
    )
}
