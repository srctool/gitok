use super::{Count, number};
use std::{fmt::Display, path::Path};

pub(crate) const SUBMODULE: &str = "submodule";

pub(crate) fn read_error(path: &Path, error: impl Display) -> String {
    format!("{} · {error}", path.display())
}

pub(crate) fn regular_file(path: &Path) -> String {
    format!("Choose a regular file instead of {}.", path.display())
}

pub(crate) fn exceeds_limit(path: &Path, mib: usize, lines: usize) -> String {
    format!(
        "{} exceeds the limit of {} MiB or {}.",
        path.display(),
        number(mib),
        Count::Line.label(lines)
    )
}

pub(crate) fn invalid_text(path: &Path) -> String {
    format!("{} is not a UTF-8 text file.", path.display())
}

pub(crate) fn comparison_error(error: impl Display) -> String {
    format!("Could not display the comparison. {error}")
}

pub(crate) fn totals(added: usize, removed: usize) -> String {
    format!("+{}  −{}", number(added), number(removed))
}

pub(crate) fn locked(repo: &str) -> String {
    format!(
        "{repo} · Git index locked. You can review files and edit the draft. Wait for Git to finish before staging or committing."
    )
}

pub(crate) fn check_lock(location: &str) -> String {
    format!("Check whether Git has released {location}")
}

pub(crate) fn commit_target(branch: &str, repo: &str) -> String {
    format!("Commit to {branch} · {repo}")
}

pub(crate) fn describe(path: &Path, kind: &str, original: Option<&Path>) -> String {
    let path = path.display();
    match original {
        Some(original) => format!("{path} · {kind} from {}", original.display()),
        None => format!("{path} · {kind}"),
    }
}

pub(crate) fn with_note(description: &str, note: &str) -> String {
    format!("{description}, {note}")
}

pub(crate) fn display_error(error: impl Display) -> String {
    format!("This change could not be displayed. {error}")
}

pub(crate) fn resolve(path: &Path) -> String {
    format!("Resolve conflict · {}", path.display())
}

pub(crate) fn pointer(direction: &str, ahead: u32, behind: u32) -> String {
    format!(
        "{direction} · {} ahead · {} behind",
        number(ahead as usize),
        number(behind as usize)
    )
}

pub(crate) fn additions(count: usize) -> String {
    format!("+{}", number(count))
}

pub(crate) fn deletions(count: usize) -> String {
    format!("−{}", number(count))
}

pub(crate) fn changelists(repo: &str, branch: &str) -> String {
    format!("Changelists · {repo} · {branch}")
}

pub(crate) fn membership(change: &str, state: &str, owner: &str) -> String {
    format!("{change} · {state} · {owner}")
}

pub(crate) fn list_size(name: &str, count: usize) -> String {
    format!("{name} · {}", Count::File.label(count))
}

pub(crate) fn grouping(repo: &str, list: Option<&str>) -> String {
    match list {
        Some(name) => format!("Review {name} · {repo}"),
        None => format!("Group staged changes · {repo}"),
    }
}

pub(crate) fn group_message(index: usize) -> String {
    format!("Group {} message", number(index))
}

pub(crate) const NO_FINAL_NEWLINE: &str = "  [no final newline]";

pub(crate) fn select_lines(path: &Path) -> String {
    format!("Select lines · {}", path.display())
}

pub(crate) fn source_line(index: usize, line: &str) -> String {
    format!("{index}  {line}")
}

pub(crate) fn line_label(line: &str, target: &str) -> String {
    format!("{line} · {target}")
}

pub(crate) fn line_range(first: usize, last: usize, total: usize) -> String {
    format!("{}–{} of {}", number(first), number(last), number(total))
}

pub(crate) fn launch_diff(program: &Path, error: impl Display) -> String {
    format!(
        "Could not open {}. Check External Diff Tool in Settings. {error}",
        program.display()
    )
}

pub(crate) fn unavailable_tool(path: &Path) -> String {
    format!(
        "{} is unavailable. Choose an executable in Settings → External Diff Tool.",
        path.display()
    )
}

pub(crate) fn missing_tool(name: &str) -> String {
    format!(
        "Could not find {name} on PATH. Install it or choose another External Diff Tool in Settings."
    )
}

pub(crate) fn prepare_diff(error: impl Display) -> String {
    format!("Could not prepare temporary files for comparison. {error}")
}

pub(crate) const BEFORE: &str = "Before";
pub(crate) const AFTER: &str = "After";

pub(crate) fn diff_limit(side: &str) -> String {
    format!("{side} exceeds the 16 MiB external diff limit.")
}

pub(crate) fn unavailable_version(side: &str) -> String {
    format!("The {side} version is unavailable. Refresh the diff and try again.")
}

pub(crate) fn comparison_summary(
    shown: usize,
    total: usize,
    added: usize,
    modified: usize,
    deleted: usize,
    renamed: usize,
    type_changes: usize,
) -> String {
    format!(
        "{} of {} · {} added · {} modified · {} deleted · {} renamed · {}",
        number(shown),
        Count::File.label(total),
        number(added),
        number(modified),
        number(deleted),
        number(renamed),
        Count::TypeChange.label(type_changes)
    )
}

pub(crate) fn match_position(index: usize, count: usize, more: bool) -> String {
    let current = if count == 0 { 0 } else { index + 1 };
    let suffix = if more { "+" } else { "" };
    format!("{} / {}{suffix}", number(current), number(count))
}

pub(crate) fn image_dimensions(label: &str, width: u32, height: u32) -> String {
    format!(
        "{label} · {} × {}",
        number(width as usize),
        number(height as usize)
    )
}

pub(crate) const IN_STASH: &str = "In stash";
pub(crate) const STASH_FILE: &str = "Stash unstaged file";
pub(crate) const STASH_HUNK: &str = "Stash this hunk";
pub(crate) const STASH_LINES: &str = "Stash lines";
pub(crate) const STASH_SELECTION: &str = "Stash selection";
pub(crate) fn stash_summary(path: &Path, count: Option<usize>, new: bool) -> String {
    let what = match count {
        Some(1) => "1 selected line".to_owned(),
        Some(n) => format!("{n} selected lines"),
        None if new => "The new file".to_owned(),
        None => "All unstaged changes".to_owned(),
    };
    let extra = if new {
        " The original file goes to the system trash after the stash is saved."
    } else {
        ""
    };
    format!(
        "{what} in {} will move to a local stash. Other edits stay in the working tree. Staged changes stay staged.{extra}",
        path.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_counts_distinguish_empty_results_and_truncated_searches() {
        assert_eq!(match_position(0, 0, false), "0 / 0");
        assert_eq!(match_position(0, 1, false), "1 / 1");
        assert_eq!(match_position(999, 2000, true), "1,000 / 2,000+");
        assert_eq!(
            image_dimensions(BEFORE, 1920, 1080),
            "Before · 1,920 × 1,080"
        );
        assert_eq!(image_dimensions(AFTER, 7, 5), "After · 7 × 5");
    }

    #[test]
    fn comparison_counts_distinguish_filtered_files_and_type_changes() {
        assert_eq!(
            comparison_summary(0, 1, 0, 0, 0, 0, 0),
            "0 of 1 file · 0 added · 0 modified · 0 deleted · 0 renamed · 0 type changes"
        );
        assert_eq!(
            comparison_summary(1, 1, 0, 0, 0, 0, 1),
            "1 of 1 file · 0 added · 0 modified · 0 deleted · 0 renamed · 1 type change"
        );
        assert_eq!(
            comparison_summary(1010, 2000, 1000, 1, 2, 3, 4),
            "1,010 of 2,000 files · 1,000 added · 1 modified · 2 deleted · 3 renamed · 4 type changes"
        );
    }

    #[test]
    fn line_picker_formats_ranges_but_keeps_source_numbers_and_content() {
        assert_eq!(line_range(981, 1000, 1234), "981–1,000 of 1,234");
        assert_eq!(line_range(1201, 1234, 1234), "1,201–1,234 of 1,234");
        let mut line = source_line(1234, "+\t東京 1000  ");
        line.push_str(NO_FINAL_NEWLINE);
        assert_eq!(
            line_label(&line, "Unstaged"),
            "1234  +\t東京 1000    [no final newline] · Unstaged"
        );
        assert_eq!(source_line(1000, "-  old\r"), "1000  -  old\r");
    }

    #[test]
    fn changelists_preserve_names_and_format_only_display_counts() {
        let name = "東京 (1234)";
        assert_eq!(list_size(name, 0), "東京 (1234) · 0 files");
        assert_eq!(list_size(name, 1), "東京 (1234) · 1 file");
        assert_eq!(list_size(name, 1234), "東京 (1234) · 1,234 files");
        assert_eq!(grouping("café", Some(name)), "Review 東京 (1234) · café");
        assert_eq!(grouping("café", None), "Group staged changes · café");
        assert_eq!(group_message(1234), "Group 1,234 message");
    }

    #[test]
    fn diff_keeps_the_signs_and_pointer_direction() {
        assert_eq!(additions(1234), "+1,234");
        assert_eq!(deletions(5678), "−5,678");
        assert_eq!(
            pointer("Diverged", 1002, 3),
            "Diverged · 1,002 ahead · 3 behind"
        );
        assert_eq!(
            resolve(Path::new("résumé 東京")),
            "Resolve conflict · résumé 東京"
        );
    }

    #[test]
    fn comparison_formats_counts_without_changing_paths() {
        assert_eq!(totals(12345, 0), "+12,345  −0");
        assert_eq!(
            exceeds_limit(Path::new("東京 1000"), 2, 50000),
            "東京 1000 exceeds the limit of 2 MiB or 50,000 lines."
        );
    }

    #[test]
    fn target_and_rename_keep_the_order_of_unicode_arguments() {
        assert_eq!(
            commit_target("feat/東京", "café"),
            "Commit to feat/東京 · café"
        );
        assert_eq!(
            describe(Path::new("新"), "renamed", Some(Path::new("旧"))),
            "新 · renamed from 旧"
        );
    }
}
