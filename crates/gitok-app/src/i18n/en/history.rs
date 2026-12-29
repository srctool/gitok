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

pub(crate) fn comparison(before: impl std::fmt::Display, after: impl std::fmt::Display) -> String {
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

pub(crate) fn committed_at(oid: &str) -> String {
    format!("Committed version at {oid}")
}

pub(crate) fn file_revision(
    hash: &str,
    author: &str,
    day: &str,
    subject: &str,
    change: &str,
) -> String {
    format!("{hash} · {author} · {day} · {subject}\n{change}")
}

pub(crate) fn byline(day: &str, author: &str) -> String {
    format!("{day} · {author}")
}

pub(crate) fn blame(oid: &str, author: &str, line: usize, text: &str) -> String {
    format!("{oid} · {author} · Line {}\n{text}", super::number(line))
}

pub(crate) fn revision_title(hash: &str, branch: &str, subject: &str) -> String {
    format!("{hash} · {branch} · {subject}")
}

pub(crate) fn undo(parents: &[String]) -> String {
    let target = match parents {
        [] => super::workspace::EMPTY_BRANCH_WARNING.to_owned(),
        [parent] => format!("Move back to {parent:.7}."),
        [parent, ..] => format!(
            "Undo this merge back to its first parent {parent:.7}. A new commit will not recreate the merge."
        ),
    };
    format!(
        "{target} Keep the index and working files intact. The combined changes below will be staged. Unstaged edits stay unstaged."
    )
}

pub(crate) fn section(label: &str, count: usize) -> String {
    format!("{label} · {}", super::number(count))
}

pub(crate) const STAGED_EDITS: &str = "Staged edits to include";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_labels_preserve_source_text_and_authorship() {
        assert_eq!(
            blame("1234567", "Zoë", 1001, "  東京 1001"),
            "1234567 · Zoë · Line 1,001\n  東京 1001"
        );
        assert_eq!(
            file_revision("abc1234", "Zoë", "2026-12-29", "変更", "old → new"),
            "abc1234 · Zoë · 2026-12-29 · 変更\nold → new"
        );
        assert_eq!(
            section(STAGED_EDITS, 2000),
            "Staged edits to include · 2,000"
        );
    }

    #[test]
    fn undo_warns_about_the_root_or_first_merge_parent() {
        let parents = ["abc123456".to_owned(), "def789012".to_owned()];
        assert!(undo(&[]).starts_with("This branch will have no commits."));
        assert!(undo(&parents[..1]).starts_with("Move back to abc1234."));
        let merge = undo(&parents);
        assert!(merge.contains("first parent abc1234. A new commit will not recreate the merge."));
        assert!(!merge.contains("def7890"));
        assert!(merge.ends_with("Unstaged edits stay unstaged."));
    }

    #[test]
    fn graph_labels_preserve_names_and_direction() {
        assert_eq!(filter("Solo", BRANCH, "fix/東京"), "Solo branch fix/東京");
        assert_eq!(comparison("abc1234", "def5678"), "abc1234 → def5678");
        assert_eq!(lanes(999, 1002, 1200), "999-1,002 / 1,200");
        assert_eq!(hidden(1234), "+1,234");
    }
}
