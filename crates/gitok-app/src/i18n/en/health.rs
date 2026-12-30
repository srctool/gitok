//! English messages shared by operation notices, Changes and Repository Health.
use gitok_core::{
    Head,
    health::{Diagnosis, Issue, Outcome},
};

pub(crate) const TITLE: &str = "Repository Health";
pub(crate) const REVIEW: &str = "Review";
pub(crate) const CLEAR: &str = "No known issues";
pub(crate) const UNINITIALIZED: &str = "Submodule not initialized";
pub(crate) const CHANGED: &str = "The project changed. Reopen Repository Health.";

pub(crate) fn summary(report: &Diagnosis, receipt: Option<String>) -> String {
    let state = match report.overall() {
        Outcome::NotStarted => "Stopped before execution",
        Outcome::Partial => "Partially completed",
        Outcome::Unknown => "Result unconfirmed",
        Outcome::NotApplied => "Not applied",
        Outcome::Confirmed => "Confirmed",
    };
    let is_push = receipt.is_some();
    let mut line = receipt.unwrap_or_else(|| state.to_owned());
    if let Some(files) = report.files {
        line.push_str(&format!(
            " · {} completed · {} remaining · {} unverified",
            super::number(files.completed),
            super::number(files.remaining),
            super::number(files.unverified)
        ));
    } else if report.completed_steps > 0 {
        line.push_str(&format!(
            " · Completed steps: {}",
            super::number(report.completed_steps)
        ));
    }
    if let Some(blocker) = report.issues.first().filter(|i| {
        matches!(
            i,
            Issue::Ongoing(_) | Issue::Conflicts(_) | Issue::IndexLocked
        )
    }) {
        let conflicts = report
            .issues
            .iter()
            .any(|i| matches!(i, Issue::Conflicts(_)));
        line.push_str(&format!(" · {}", issue(blocker, conflicts)));
    } else if let Some(access) = report.access {
        line.push_str(&format!(" · {}", access.advice()));
    }
    if is_push {
        return line;
    }
    if let Head::Branch(name) = &report.head {
        line.push_str(&format!(" · {name}"));
    }
    if let Some(commit) = &report.commit {
        line.push_str(&format!(" · {commit:.8}"));
    }
    line
}

pub(crate) fn issue(issue: &Issue, conflicts: bool) -> String {
    match issue {
        Issue::Ongoing(op) => op.next_step(conflicts),
        Issue::Conflicts(count) => format!("Unresolved conflicts: {}", super::number(*count)),
        Issue::IndexLocked => {
            "The Git index is locked. Wait for Git to finish, then check again.".into()
        }
        Issue::MissingTrackingRef(name) => format!(
            "Missing local tracking reference for {name}. Check the remote before publishing."
        ),
        Issue::Diverged {
            upstream,
            ahead,
            behind,
        } => format!("Diverged from {upstream} · {ahead} ahead · {behind} behind"),
        Issue::StatusUnavailable(reason) => reason.clone(),
        Issue::HeadChanged => "HEAD changed since the operation was reviewed.".into(),
        Issue::WorktreeChanged => "The original worktree is no longer available.".into(),
    }
}

pub(crate) fn upstream(name: &str, note: &str) -> String {
    format!("{name} · {note}")
}

pub(crate) fn operation(step: &str, summary: &str) -> String {
    format!("{} · {summary}", super::jobs::label(step))
}

pub(crate) fn drift(ahead: u32, behind: u32) -> String {
    format!("Submodule differs from parent · {ahead} ahead · {behind} behind")
}

pub(crate) const ANALYZE: &str = "Analyze repository size";
pub(crate) const CANCEL_SIZE: &str = "Cancel analysis";
pub(crate) const MEASURING: &str = "Analyzing reachable history with git-sizer…";

pub(crate) fn sizes(report: &gitok_core::git_tools::sizer::Report) -> Vec<String> {
    fn bytes(value: u64) -> String {
        let mut size = value as f64;
        for unit in ["B", "KiB", "MiB", "GiB", "TiB"] {
            if size < 1024.0 {
                return if unit == "B" {
                    format!("{value} B")
                } else {
                    format!("{size:.1} {unit}")
                };
            }
            size /= 1024.0;
        }
        format!("{size:.1} PiB")
    }

    let number = |value: u64| super::group_digits(&value.to_string());
    let mut lines = vec![
        format!(
            "Commits {} · History depth {}",
            number(report.unique_commit_count.value),
            number(report.max_history_depth.value)
        ),
        format!(
            "Distinct blobs {} · {} uncompressed",
            number(report.unique_blob_count.value),
            bytes(report.unique_blob_size.value)
        ),
    ];
    for (label, metric, value) in [
        (
            "Largest blob",
            &report.max_blob_size,
            bytes(report.max_blob_size.value),
        ),
        (
            "Largest checkout",
            &report.max_checkout_blob_size,
            bytes(report.max_checkout_blob_size.value),
        ),
        (
            "Most entries in a directory",
            &report.max_tree_entries,
            number(report.max_tree_entries.value),
        ),
    ] {
        lines.push(format!("{label} · {value}"));
        if let Some(path) = metric.location.as_ref().filter(|s| !s.is_empty()) {
            lines.push(path.clone());
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use gitok_core::health::{AccessProblem, FileProgress};

    fn report() -> Diagnosis {
        Diagnosis {
            repo: "project".into(),
            head: Head::Branch("main".into()),
            commit: None,
            upstream: None,
            push: None,
            receipt: None,
            outcome: Outcome::Unknown,
            completed_steps: 0,
            files: None,
            issues: Vec::new(),
            access: None,
            detail: None,
        }
    }

    #[test]
    fn partial_write_preserves_unverified_files_and_prioritizes_conflicts() {
        let report = Diagnosis {
            outcome: Outcome::Partial,
            files: Some(FileProgress {
                completed: 1,
                remaining: 2,
                unverified: 3,
            }),
            issues: vec![
                Issue::Conflicts(2),
                Issue::MissingTrackingRef("origin/main".into()),
            ],
            ..report()
        };
        let message = summary(&report, None);
        assert!(message.contains("1 completed · 2 remaining · 3 unverified"));
        assert!(message.contains("Unresolved conflicts: 2"));
        assert!(!message.contains("origin/main"));
    }

    #[test]
    fn access_guidance_keeps_the_reviewed_destination_and_completed_steps() {
        let report = Diagnosis {
            access: Some(AccessProblem::BranchRule),
            completed_steps: 2,
            ..report()
        };
        let message = summary(&report, Some("Push not confirmed · fork/review".into()));
        assert!(message.contains("fork/review"));
        assert!(message.contains("Completed steps: 2"));
        assert!(message.contains(AccessProblem::BranchRule.advice()));
    }
}
