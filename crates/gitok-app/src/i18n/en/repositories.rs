use super::{Count, number};

pub(crate) fn outgoing(unknown: bool, ahead: u32) -> String {
    match (unknown, ahead) {
        (true, 0) => "?".into(),
        (true, n) => format!("{}+?", number(n as usize)),
        (false, n) => number(n as usize),
    }
}

pub(crate) fn status(changes: usize, behind: u32, outgoing: &str) -> String {
    format!(
        "{} changed · ↓{} ↑{outgoing}",
        number(changes),
        number(behind as usize)
    )
}

pub(crate) fn group(changes: usize, conflicts: usize, behind: u32, outgoing: &str) -> String {
    format!(
        "Group · {} · {} · ↓{} ↑{outgoing}",
        Count::Change.label(changes),
        Count::Conflict.label(conflicts),
        number(behind as usize)
    )
}

pub(crate) fn group_action(name: &str, label: &str, conflicts: usize) -> String {
    format!("{name} {label}, {}", Count::Conflict.label(conflicts))
}

pub(crate) fn unresolved(count: usize) -> String {
    format!(", {} unresolved", number(count))
}
pub(crate) fn tracked(behind: u32, outgoing: &str) -> String {
    format!(", {} to pull, {outgoing} to push", number(behind as usize))
}
pub(crate) const NO_REMOTE: &str = ", no remote";
pub(crate) fn publish(outgoing: &str) -> String {
    format!(", no upstream, {outgoing} to publish")
}
pub(crate) fn open(path: &str, progress: &str) -> String {
    format!("{path} · {progress} Open this repository")
}

pub(crate) fn drift(ahead: u32, behind: u32) -> String {
    let commits = |count: u32, kind: &str| match count {
        1 => format!("1 {kind} commit"),
        _ => format!("{} {kind} commits", number(count as usize)),
    };
    match (ahead, behind) {
        (0, 0) => "different commit".into(),
        (n, 0) => commits(n, "new"),
        (0, n) => commits(n, "missing"),
        (n, m) => format!("{}, {} missing", commits(n, "new"), number(m as usize)),
    }
}

pub(crate) fn current(facts: &str) -> String {
    format!("{facts}  ·  {}", super::workspace::OPEN_NOW)
}

pub(crate) fn open_workspace(name: &str, facts: &str) -> String {
    format!("Open workspace {name}, {facts}")
}

pub(crate) fn open_repository(name: &str, facts: &str) -> String {
    format!("Open {name}, {facts}")
}

pub(crate) fn new_window_error(error: impl std::fmt::Display) -> String {
    format!("Could not open a new window. {error}")
}

pub(crate) fn close_tab(label: &str) -> String {
    format!("Close tab {label}")
}

pub(crate) fn dashboard(total: usize, changed: usize, conflicts: usize, unpushed: usize) -> String {
    format!(
        "{}    ·    {} changed    ·    {} with conflicts    ·    {} unpushed",
        Count::Repository.label(total),
        number(changed),
        number(conflicts),
        number(unpushed)
    )
}

pub(crate) fn dashboard_status(
    changes: usize,
    conflicts: usize,
    behind: u32,
    outgoing: &str,
) -> String {
    format!(
        "{} changed    {}    ↓{} ↑{outgoing}",
        number(changes),
        Count::Conflict.label(conflicts),
        number(behind as usize)
    )
}

pub(crate) fn dashboard_name(name: &str, branch: &str) -> String {
    format!("{name}  ·  {branch}")
}

pub(crate) fn review_batch(action: &str, count: usize) -> String {
    format!("Review {action} ({})", number(count))
}

pub(crate) fn target(name: &str, branch: &str) -> String {
    format!("{name} · {branch}")
}

pub(crate) fn with_path(label: &str, path: impl std::fmt::Display) -> String {
    format!("{label} · {path}")
}

pub(crate) fn section(title: &str, count: usize) -> String {
    format!("{} · {title}", number(count))
}

pub(crate) fn group_filter(name: &str) -> String {
    format!("Group · {name}")
}

pub(crate) fn not_loaded(count: usize) -> String {
    format!("Repositories not loaded: {}", number(count))
}

pub(crate) fn change_label(target: &str, area: &str, description: &str) -> String {
    format!("{target} · {area} · {description}")
}

pub(crate) fn change_detail(area: &str, target: &str, path: &str) -> String {
    format!("{area} · {target} · {path}")
}

pub(crate) fn sidebar_read_error(error: impl std::fmt::Display) -> String {
    format!("Cannot read sidebar settings. {error}")
}

pub(crate) fn sidebar_save_error(error: impl std::fmt::Display) -> String {
    format!("Cannot save sidebar settings. {error}")
}

pub(crate) fn group_description(project: &str) -> String {
    format!("Group {project} and its submodules. Enter an existing name to join that group.")
}

pub(crate) const BLUE: &str = "Blue";
pub(crate) const GREEN: &str = "Green";
pub(crate) const AMBER: &str = "Amber";
pub(crate) const RED: &str = "Red";
pub(crate) const STAR: &str = "Star";
pub(crate) const TAG: &str = "Tag";
pub(crate) const BRANCH: &str = "Branch";
pub(crate) const PACKAGE: &str = "Package";

pub(crate) fn sidebar_label(color: &str, symbol: &str) -> String {
    format!("{color} {symbol}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dashboard_uses_singular_labels_and_preserves_unknown_outgoing_counts() {
        assert_eq!(
            dashboard(1, 1, 0, 0),
            "1 repository    ·    1 changed    ·    0 with conflicts    ·    0 unpushed"
        );
        assert_eq!(
            dashboard_status(1234, 1, 2000, &outgoing(true, 3)),
            "1,234 changed    1 conflict    ↓2,000 ↑3+?"
        );
        assert_eq!(review_batch("Fetch", 1000), "Review Fetch (1,000)");
    }

    #[test]
    fn navigation_keeps_long_names_and_branch_context() {
        let name = "東京/café-{repo}-1000".repeat(40);
        let facts = current("2 repositories");
        assert_eq!(
            open_workspace(&name, &facts),
            format!("Open workspace {name}, 2 repositories  ·  open now")
        );
        assert_eq!(open_repository(&name, "main"), format!("Open {name}, main"));
        assert_eq!(close_tab(&name), format!("Close tab {name}"));
        let repo = target(&name, "fix/東京");
        assert_eq!(
            change_label(&repo, "Staged", "a.rs"),
            format!("{name} · fix/東京 · Staged · a.rs")
        );
        assert_eq!(
            change_detail("Staged", &repo, "src"),
            format!("Staged · {name} · fix/東京 · src")
        );
    }

    #[test]
    fn overview_groups_counts_without_changing_the_title() {
        assert_eq!(section("repo-1234", 1234), "1,234 · repo-1234");
        assert_eq!(not_loaded(1), "Repositories not loaded: 1");
        assert_eq!(not_loaded(1234), "Repositories not loaded: 1,234");
    }

    #[test]
    fn group_counts_and_unknown_pushes() {
        assert_eq!(
            group(1, 1, 1000, &outgoing(true, 2)),
            "Group · 1 change · 1 conflict · ↓1,000 ↑2+?"
        );
        assert_eq!(outgoing(true, 0), "?");
        assert_eq!(
            status(3000, 0, &outgoing(false, 0)),
            "3,000 changed · ↓0 ↑0"
        );
    }
}
