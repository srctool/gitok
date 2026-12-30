pub(crate) const TITLE: &str = "Protected branches";
pub(crate) const WARNING: &str = "Protected branch";
pub(crate) const HELP: &str = "Enter an exact branch name or a prefix ending in *. Gitok warns before commit and push. Local rules also protect against cleanup and stack updates.";
pub(crate) const LOCAL: &str = "Rules use gitok.protectedBranch in Git config. Only local entries can be removed here. GitHub settings stay unchanged.";
pub(crate) const PATTERN: &str = "main or release/*";
pub(crate) const ADD: &str = "Protect locally";
pub(crate) const REMOVE: &str = "Remove local rule";
pub(crate) const CONTINUE: &str = "Continue anyway";
pub(crate) const ALTERNATIVE: &str =
    "Or switch to a new branch with your draft and changes. Review the operation again there.";
pub(crate) const CREATE: &str = "Create and switch";
pub(crate) const UPDATING: &str = "Updating branch protection";
pub(crate) const UPDATED: &str = "Local branch protection updated.";
pub(crate) const STALE: &str = "The repository or its rules changed. Review the operation again.";
pub(crate) fn rule(branch: &str) -> String {
    format!("Local Git rule protects {branch}.")
}
pub(crate) fn github(target: &str) -> String {
    format!(
        "GitHub previously rejected a push to {target} under a repository rule. Check the current rules before retrying."
    )
}
pub(crate) fn server(target: &str) -> String {
    format!("The server previously rejected a push to {target} under a branch rule.")
}
