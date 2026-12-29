pub(crate) const TITLE: &str = "GitHub Actions";
pub(crate) const BRANCH: &str = "Branch (optional)";
pub(crate) const COMMIT: &str = "Full commit hash (optional)";
pub(crate) const JOBS: &str = "Jobs";
pub(crate) const LOG: &str = "Job log";
pub(crate) const EMPTY: &str = "No matching workflow runs.";
pub(crate) const NO_JOBS: &str = "No jobs reported for this attempt.";
pub(crate) const APPLY: &str = "Load runs";
pub(crate) const INVALID: &str = "Enter the full commit hash or leave the field empty.";
pub(crate) const HEAD: &str = "Current commit";
pub(crate) fn summary(run: &gitok_core::hosting::ActionRun) -> String {
    format!(
        "{} · {} · {} · {} · attempt {} · {}",
        run.name,
        run.status.replace('_', " "),
        run.branch,
        &run.sha[..12],
        run.attempt,
        run.created
    )
}
pub(crate) fn step(name: &str) -> String {
    format!("Failed step · {name}")
}
pub(crate) fn page(n: u32) -> String {
    format!("Page {n}")
}
