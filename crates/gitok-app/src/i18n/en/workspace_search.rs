pub(crate) const TITLE: &str = "Search workspace history";
pub(crate) const QUERY: &str = "Message, #issue, -Stext or -Gpattern";
pub(crate) const HELP: &str = "Choose repositories, then search. Use author:, path:, branch:, since: or until: to narrow your results.";
pub(crate) const SEARCH: &str = "Search";
pub(crate) const ALL: &str = "All";
pub(crate) const NONE: &str = "None";
pub(crate) const EMPTY: &str = "No matching commits";
pub(crate) const OPEN: &str = "Open";
pub(crate) const MOVED: &str = "The workspace or repository changed. Reopen the search.";
pub(crate) const UNAVAILABLE: &str = "Repository unavailable";
pub(crate) fn more(limit: usize) -> String {
    format!("Showing the first {limit} matches. Narrow the search for more.")
}
pub(crate) fn progress(n: usize, total: usize) -> String {
    format!("{n} of {total} repositories checked")
}
pub(crate) fn summary(c: &gitok_core::Commit) -> String {
    format!(
        "{}  {} {}  ·  {}  ·  {}",
        c.short_oid(),
        c.day,
        c.time,
        c.author,
        c.subject
    )
}

pub(crate) const TIMELINE: &str = "Workspace commit timeline";
pub(crate) const PERIOD: &str = "Newest commits first, up to 30 per repository. Both dates are optional and include the entire local day.";
pub(crate) const SINCE: &str = "From YYYY-MM-DD";
pub(crate) const UNTIL: &str = "Through YYYY-MM-DD";
pub(crate) const RANGE_ERROR: &str =
    "Use YYYY-MM-DD and choose an end date on or after the start date.";
pub(crate) const APPLY: &str = "Apply filters";
