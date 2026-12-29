pub(crate) const MERGE_BASE_HINT: &str = "merge, compared to the branch it went into";
pub(crate) const REMOTE: &str = "remote";
pub(crate) const TAG: &str = "tag";
pub(crate) const DETACHED: &str = "detached";
pub(crate) const BRANCH: &str = "branch";

pub(crate) fn tracking(title: &str, branch: &str, remote: &str, fetched: &str) -> String {
    format!("{title} · {branch} · {remote} · {fetched}")
}

pub(crate) fn lanes(first: usize, last: usize, total: usize) -> String {
    format!(
        "{}-{} / {}",
        super::number(first),
        super::number(last),
        super::number(total)
    )
}

pub(crate) fn checkout(oid: &str) -> String {
    format!("Check out {oid}?")
}

pub(crate) fn date(day: &str, time: &str) -> String {
    format!("{day} {time}")
}

pub(crate) fn comparison(before: &str, after: &str) -> String {
    format!("{before} → {after}")
}

pub(crate) fn filter(action: &str, kind: &str, name: &str) -> String {
    format!("{action} {kind} {name}")
}

pub(crate) fn commit_label(subject: &str, author: &str, time: &str) -> String {
    format!("{subject}, {author}, {time}")
}

pub(crate) fn hidden(count: usize) -> String {
    format!("+{}", super::number(count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_labels_preserve_names_and_direction() {
        assert_eq!(filter("Solo", BRANCH, "fix/東京"), "Solo branch fix/東京");
        assert_eq!(comparison("abc1234", "def5678"), "abc1234 → def5678");
        assert_eq!(lanes(999, 1002, 1200), "999-1,002 / 1,200");
        assert_eq!(hidden(1234), "+1,234");
    }
}
