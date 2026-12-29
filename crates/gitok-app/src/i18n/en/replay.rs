use gitok_core::Operation;

pub(crate) fn label(op: Operation) -> &'static str {
    match op {
        Operation::CherryPick => "Cherry-pick",
        Operation::Revert => "Revert",
        Operation::Rebase => "Interactive rebase",
        Operation::Continue => "Continue",
        Operation::Abort => "Abort",
    }
}

pub(crate) const CHERRY_PICK: &str = "cherry-pick";
pub(crate) const REVERT: &str = "revert";
pub(crate) const REBASE: &str = "rebase";

pub(crate) fn action(op: Operation) -> String {
    format!("{}…", label(op))
}

pub(crate) fn unfinished(name: &str) -> String {
    format!(
        "A {name} is in progress. Resolve any conflicts and review staged changes before choosing Continue. Abort can discard your resolutions."
    )
}

pub(crate) const UNBORN: &str = "unborn";

pub(crate) fn history(repo: &str) -> String {
    format!("History · {repo}")
}

pub(crate) fn cherry_pick(branch: &str, tip: &str) -> String {
    format!("Apply this commit to {branch} ({tip}) as a new commit.")
}

pub(crate) fn revert(branch: &str, tip: &str) -> String {
    format!("Create a new commit on {branch} ({tip}) reversing this change.")
}

pub(crate) fn rebase(branch: &str, tip: &str) -> String {
    format!(
        "Rewrite {branch} ({tip}) starting at the selected commit. The proposed order runs from top to bottom."
    )
}

pub(crate) fn continue_operation(name: &str, tip: &str, staged: usize) -> String {
    let files = if staged == 1 {
        "1 staged file".into()
    } else {
        format!("{} staged files", super::number(staged))
    };
    format!("Continue the {name} at {tip} with {files}.")
}

pub(crate) fn abort(name: &str, tip: &str) -> String {
    format!(
        "Abort the {name} at {tip} and restore the previous state. Staged changes and conflict resolutions can be lost."
    )
}

pub(crate) fn drop_commit(subject: &str) -> String {
    format!("Drop {subject}")
}

pub(crate) const ACTIONS: [&str; 5] = ["Pick", "Squash", "Fixup", "Reword", "Edit"];
pub(crate) const AUTOSQUASH: &str = "Autosquash";
pub(crate) const REWORD: &str = "Replacement commit message";
pub(crate) const FIRST: &str = "Squash and Fixup need a preceding commit.";
pub(crate) const REQUIRED: &str = "Enter a replacement message.";
pub(crate) const EDIT_HINT: &str = "Stops here to allow an amend. Continue or abort from Changes.";
pub(crate) const FIXUP_HINT: &str = "Keep only the preceding message.";
pub(crate) const SQUASH_HINT: &str = "Append this message to the preceding one.";
pub(crate) const AUTO_HINT: &str =
    "Pair fixup! and squash! with unique earlier targets and reset the proposed order.";
pub(crate) const NO_CHANGES: &str = "Change an action, move a commit or drop one to continue.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operation_labels_distinguish_preview_from_confirmation() {
        for (op, expected) in [
            (Operation::CherryPick, "Cherry-pick"),
            (Operation::Revert, "Revert"),
            (Operation::Rebase, "Interactive rebase"),
            (Operation::Continue, "Continue"),
            (Operation::Abort, "Abort"),
        ] {
            assert_eq!(label(op), expected);
            assert_eq!(action(op), format!("{expected}…"));
        }
    }

    #[test]
    fn continue_uses_the_staged_file_count() {
        for (size, text) in [
            (0, "0 staged files"),
            (1, "1 staged file"),
            (1234, "1,234 staged files"),
        ] {
            assert_eq!(
                continue_operation("rebase", "abc1234", size),
                format!("Continue the rebase at abc1234 with {text}.")
            );
        }
    }
}
