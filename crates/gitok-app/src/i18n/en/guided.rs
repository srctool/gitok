pub(crate) const TITLE: &str = "Guided message";
pub(crate) const TYPE: &str = "Type";
pub(crate) const BREAKING: &str = "Breaking change (!)";
pub(crate) const FIELDS: [&str; 6] = [
    "Scope (optional)",
    "Summary (required)",
    "Body (optional)",
    "Breaking change description (adds !)",
    "Footer (optional)",
    "Title limit for this repository",
];
pub(crate) const APPLY: &str = "Use message";
pub(crate) const CHANGED: &str = "The draft or repository changed. Reopen the guide.";
pub(crate) const REQUIRED: &str = "Enter a summary.";
pub(crate) const SINGLE: &str =
    "Use a single line for the summary and scope. Omit parentheses around the scope.";
pub(crate) const LIMIT: &str = "Enter a positive whole number for the title limit.";
pub(crate) fn preview(count: usize, limit: usize) -> String {
    format!("Preview · {count}/{limit} title characters")
}
