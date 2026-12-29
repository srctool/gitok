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
pub(crate) const TEMPLATE: &str = "Repository template";
pub(crate) const CZG: &str = "Conventional (czg)";
pub(crate) const GITMOJI: &str = "Gitmoji";
pub(crate) const AUTO_TEMPLATE: &str = "Use for Auto Commit";
pub(crate) const BAD_EMOJI: &str = "Give each Gitmoji type a different emoji.";
pub(crate) const BREAKING_REQUIRED: &str =
    "Describe the breaking change in the footer or clear the ! marker.";
pub(crate) const DESCRIPTION: &str = "Breaking change description (optional)";
pub(crate) const PLAIN_ALIAS: &str = "Aliases, one per line (release = Prepare release)";
pub(crate) const GITMOJI_ALIAS: &str = "Aliases, one per line (release = 📦 Prepare release)";
pub(crate) const COPY_NAME: &str = "Save as a new template (optional)";
pub(crate) const BAD_NAME: &str = "Use a unique template name on one line.";
pub(crate) const REMOVE_TEMPLATE: &str = "Remove template";
pub(crate) const SAVE_HINT: &str = "Use message saves your template changes for this repository.";
pub(crate) const BACK: &str = "Back to message";
pub(crate) const TEMPLATE_FIELDS: [&str; 5] = [
    "Types with optional emoji, separated by commas (feat ✨, fix 🐛)",
    "Scopes, separated by commas",
    "Aliases, one per line (release = chore: prepare release)",
    "Ticket prefix (# or PROJ-)",
    "Branch pattern with one number capture, e.g. ^feat/([0-9]+)-",
];
pub(crate) const CUSTOM: &str = "Allow custom scopes";
pub(crate) const MULTIPLE: &str = "Allow multiple scopes";
pub(crate) const BAD_TYPES: &str =
    "Enter distinct types with letters, digits or hyphens and at most one emoji per type.";
pub(crate) const BAD_SCOPE: &str = "Check the scope list and repository scope rules.";
pub(crate) const BAD_ALIAS: &str =
    "Use distinct names and a complete message after each equals sign.";
pub(crate) const BAD_PATTERN: &str =
    "Enter a ticket prefix and a valid branch pattern with one capture group.";
pub(crate) const PICK_TYPE: &str = "Choose a type from the repository template.";
pub(crate) fn insert(ticket: &str) -> String {
    format!("Add Refs: {ticket}")
}
pub(crate) const SEARCH: &str = "Search GitHub by #number, #title or @username";
pub(crate) const NO_SOURCE: &str =
    "Choose a GitHub source in Remotes or type references in the footer.";
pub(crate) const OFFLINE: &str =
    "Search unavailable. Type a reference such as Refs: owner/repo#123 or PROJ-42 in the footer.";
pub(crate) const LOADING: &str = "Searching GitHub…";
pub(crate) const EMPTY: &str = "No matches found.";
pub(crate) const CLOSING: &str = "Fixes, Closes and Resolves close the issue when the commit reaches the default branch. Refs only links it.";
pub(crate) const ACTIONS: [&str; 4] = ["Refs", "Fixes", "Closes", "Resolves"];
pub(crate) fn result(pr: bool, slug: &str, n: u64, title: &str) -> String {
    let kind = if pr { "PR" } else { "Issue" };
    format!("{kind} · {slug}#{n} · {title}")
}
pub(crate) const KEPT_REFERENCES: &str = "Auto Commit suggested a closing instruction. Your original draft and issue references were kept.";

pub(crate) const ADD_AUTHOR: &str = "Add co-author";
pub(crate) const AUTHOR_NAME: &str = "Co-author name";
pub(crate) const AUTHOR_EMAIL: &str = "Email";
pub(crate) const BAD_AUTHOR: &str = "Enter a name and email without angle brackets or line breaks.";
pub(crate) const DUPLICATE_AUTHOR: &str = "This email is already credited.";
