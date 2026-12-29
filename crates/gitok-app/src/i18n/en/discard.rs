use super::{Count, number, review};
use std::path::Path;

fn part_size(added: usize, removed: usize) -> String {
    match (added, removed) {
        (0, _) => format!("{} removed", Count::Line.label(removed)),
        (_, 0) => format!("{} added", Count::Line.label(added)),
        _ => format!(
            "{} added, {} removed",
            Count::Line.label(added),
            number(removed)
        ),
    }
}

pub(crate) fn part(path: &Path, added: usize, removed: usize) -> String {
    let lines = part_size(added, removed);
    format!(
        "This part of {} ({lines}) will be undone and cannot be brought back.",
        path.display()
    )
}

pub(crate) fn move_title(trash: &str) -> String {
    format!("Move this file to the {trash}?")
}

pub(crate) fn move_file(path: &Path, trash: &str) -> String {
    format!(
        "{} is new, so Git has no earlier version of it. You can still get it back from the {trash}.",
        path.display()
    )
}

pub(crate) fn restore_file(path: &Path, staged: bool) -> String {
    let version = if staged {
        "the staged version"
    } else {
        "the last commit"
    };
    format!(
        "{} goes back to {version}. What you changed since then cannot be brought back.",
        path.display()
    )
}

pub(crate) fn title(count: usize) -> String {
    format!("Discard changes to {}?", Count::File.label(count))
}

pub(crate) fn summary(existing: usize, created: usize, staged: bool, trash: &str) -> String {
    let mut parts = Vec::new();
    if existing > 0 {
        let files = Count::File.label(existing);
        let verb = if existing == 1 { "goes" } else { "go" };
        parts.push(format!("{files} {verb} back to the staged version, or to the last commit if nothing is staged. What you changed since then cannot be brought back."));
    }
    if created > 0 {
        parts.push(match created {
            1 => format!("1 new file moves to the {trash}."),
            _ => format!("{} new files move to the {trash}.", number(created)),
        });
    }
    if staged {
        parts.push(review::STAGED_KEPT.into());
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_size_of_a_part_is_readable() {
        assert_eq!(part_size(1, 0), "1 line added");
        assert_eq!(part_size(0, 2), "2 lines removed");
        assert_eq!(part_size(2, 1), "2 lines added, 1 removed");
    }

    #[test]
    fn groups_large_counts_in_the_confirmation() {
        assert_eq!(part_size(1234, 5678), "1,234 lines added, 5,678 removed");
        assert_eq!(title(1000), "Discard changes to 1,000 files?");
        assert_eq!(
            summary(0, 1000, false, "Trash"),
            "1,000 new files move to the Trash."
        );
    }
}
