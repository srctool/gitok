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

#[cfg(test)]
mod tests {
    use super::*;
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
