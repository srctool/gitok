pub(crate) const TITLE: &str = "Branch cleanup";
pub(crate) const MERGED: &str = "Merged";
pub(crate) const GONE: &str = "Upstream missing";
pub(crate) const INACTIVE: &str = "Inactive for 90 days";
pub(crate) const EMPTY: &str = "No cleanup candidates.";
pub(crate) const MORE: &str = "More commits remain outside the base.";
pub(crate) const KEEP: &str = "Keep branch";
pub(crate) const REVIEW: &str = "Review deletion";
pub(crate) const CONFIRM: &str = "Delete local branch";
pub(crate) fn heading(base: &str, fetch: &str) -> String {
    format!("Compared with {base} · {fetch}")
}
pub(crate) fn question(name: &str, base: &str) -> String {
    format!("Delete {name} locally? Its commits are in {base}. Remote branches will stay intact.")
}
pub(crate) fn summary(name: &str, age: &str, tags: &[&str]) -> String {
    format!("{name} · {age} · {}", tags.join(" · "))
}
