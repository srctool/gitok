pub(crate) const TITLE: &str = "Submodule dependency graph";
pub(crate) const HELP: &str = "Each link compares the parent index with the local submodule HEAD. Preview sync reviews the full tree without publishing changes.";
pub(crate) const SAME: &str = "In sync";
pub(crate) const DIFFERENT: &str = "Different";
pub(crate) const MISSING: &str = "Not initialized";
pub(crate) const FAILED: &str = "Unavailable";
pub(crate) const UNBORN: &str = "No local commit";
pub(crate) const SYNC: &str = "Preview sync";
pub(crate) const COMPARE: &str = "Compare";
pub(crate) const EMPTY: &str = "No submodules";
pub(crate) const MOVED: &str = "The workspace changed. Reopen the graph.";
pub(crate) fn pointers(recorded: &str, head: Option<&str>) -> String {
    fn short(id: &str) -> &str {
        id.get(..12).unwrap_or(id)
    }
    format!(
        "Parent {}  →  HEAD {}",
        short(recorded),
        head.map(short).unwrap_or("—")
    )
}
pub(crate) fn distance(ahead: u32, behind: u32) -> String {
    format!("{ahead} ahead · {behind} behind")
}
