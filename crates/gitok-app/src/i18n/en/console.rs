pub(crate) const TITLE: &str = "Git Activity Console";
pub(crate) const HELP: &str = "This window keeps up to 200 actions for 24 hours. Git arguments and read results are omitted. Diagnostic exports exclude console text.";
pub(crate) const EMPTY: &str = "No actions recorded for this repository.";
pub(crate) const RUNNING: &str = "Running";
pub(crate) const ACTIVITY: &str = "View in Activity";
pub(crate) const INVALID: &str = "The repository changed. Reopen the console.";
pub(crate) const FAILURE: &str = "The operation failed. Check Activity for its status.";
pub(crate) fn header(name: &str, state: &str, when: jiff::Timestamp, ms: u128) -> String {
    format!(
        "{}  ·  {name}  ·  {state}  ·  {} ms",
        super::utc_date_time(when),
        super::group_digits(&ms.to_string())
    )
}

pub(crate) const SEARCH: &str = "Search actions, Git commands or output";
pub(crate) const NO_MATCH: &str = "No matching actions. Clear the search to show all actions.";
pub(crate) const CLEAR: &str = "Clear";
