//! Teks antarmuka bahasa Inggris. Pisahkan ID, argumen Git dan data tersimpan.
use jiff::Timestamp;

pub(crate) mod activity;
pub(crate) mod agents;
pub(crate) mod archive;
pub(crate) mod bisect;
pub(crate) mod bundle;
pub(crate) mod changes;
pub(crate) mod cleanup;
pub(crate) mod console;
pub(crate) mod controls;
pub(crate) mod dependency_graph;
pub(crate) mod discard;
pub(crate) mod git_tools;
pub(crate) mod guided;
pub(crate) mod health;
pub(crate) mod history;
pub(crate) mod hosting;
pub(crate) mod ignore;
pub(crate) mod jobs;
pub(crate) mod lfs;
pub(crate) mod local_history;
pub(crate) mod navigation;
pub(crate) mod operations;
pub(crate) mod patch;
pub(crate) mod platform;
pub(crate) mod preferences;
pub(crate) mod profiles;
pub(crate) mod progress;
pub(crate) mod protection;
pub(crate) mod range_diff;
pub(crate) mod release;
pub(crate) mod remotes;
pub(crate) mod replay;
pub(crate) mod repositories;
pub(crate) mod review;
pub(crate) mod rules;
pub(crate) mod sessions;
pub(crate) mod settings;
pub(crate) mod snapshots;
pub(crate) mod success;
pub(crate) mod workflows;
pub(crate) mod workspace;
pub(crate) mod workspace_branch;
pub(crate) mod workspace_pulls;
pub(crate) mod workspace_release;
pub(crate) mod workspace_search;

pub(crate) fn number(count: usize) -> String {
    group_digits(&count.to_string())
}

fn group_digits(digits: &str) -> String {
    let mut result = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(digit);
    }
    result
}

pub(crate) enum Count {
    Change,
    Commit,
    ChangedFile,
    ChangedPath,
    Conflict,
    File,
    Line,
    Remote,
    Repository,
    Revision,
    Stash,
    TypeChange,
    Worktree,
    InConflict,
    Staged,
    Unstaged,
}

impl Count {
    pub(crate) fn label(self, count: usize) -> String {
        let (one, other) = match self {
            Self::Change => ("change", "changes"),
            Self::Commit => ("commit", "commits"),
            Self::ChangedFile => ("file changed", "files changed"),
            Self::ChangedPath => ("changed path", "changed paths"),
            Self::Conflict => ("conflict", "conflicts"),
            Self::File => ("file", "files"),
            Self::Line => ("line", "lines"),
            Self::Remote => ("remote", "remotes"),
            Self::Repository => ("repository", "repositories"),
            Self::Revision => ("revision", "revisions"),
            Self::Stash => ("stash", "stashes"),
            Self::TypeChange => ("type change", "type changes"),
            Self::Worktree => ("worktree", "worktrees"),
            Self::InConflict => ("in conflict", "in conflict"),
            Self::Staged => ("staged", "staged"),
            Self::Unstaged => ("not staged", "not staged"),
        };
        let label = if count == 1 { one } else { other };
        format!("{} {label}", number(count))
    }

    pub(crate) fn latest(self, count: usize, has_more: bool) -> String {
        let label = self.label(count);
        if has_more {
            format!("Latest {label}")
        } else {
            label
        }
    }
}

pub(crate) fn branch_summary(local: usize, remote: usize) -> String {
    let local = number(local);
    match remote {
        0 => format!("{local} local"),
        _ => format!("{local} local, {} only on the remote", number(remote)),
    }
}

pub(crate) fn group_title(index: usize, files: usize) -> String {
    format!("Group {} · {}", number(index), Count::File.label(files))
}

pub(crate) fn commit_groups(count: usize) -> String {
    if count == 1 {
        "Commit 1 group".into()
    } else {
        format!("Commit {} groups", number(count))
    }
}

pub(crate) fn progress(label: &str, seconds: Option<u64>) -> String {
    match seconds {
        None => format!("{label}..."),
        Some(s) => format!("{label}... {}:{:02}", s / 60, s % 60),
    }
}

pub(crate) fn utc_date_time(time: Timestamp) -> String {
    time.strftime("%Y-%m-%d %H:%M:%S UTC").to_string()
}

pub(crate) fn utc_time(time: Timestamp) -> String {
    time.strftime("%H:%M:%S UTC").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_use_english_grouping_and_agreement() {
        for (count, label) in [
            (0, "0 repositories"),
            (1, "1 repository"),
            (2, "2 repositories"),
            (999, "999 repositories"),
            (1000, "1,000 repositories"),
            (1_234_567, "1,234,567 repositories"),
        ] {
            assert_eq!(Count::Repository.label(count), label);
        }
        assert_eq!(Count::Stash.label(2), "2 stashes");
        assert_eq!(Count::Commit.latest(1, true), "Latest 1 commit");
        assert_eq!(Count::Revision.latest(2, false), "2 revisions");
        assert_eq!(branch_summary(1, 0), "1 local");
        assert_eq!(branch_summary(1200, 3), "1,200 local, 3 only on the remote");
        assert_eq!(group_title(2, 1), "Group 2 · 1 file");
        assert_eq!(commit_groups(0), "Commit 0 groups");
    }

    #[test]
    fn utc_crosses_midnight_and_elapsed_time_keeps_total_minutes() {
        let time = "2024-03-01T00:05:09+07:00".parse().unwrap();
        assert_eq!(utc_date_time(time), "2024-02-29 17:05:09 UTC");
        assert_eq!(utc_time(time), "17:05:09 UTC");
        assert_eq!(progress("Fetching", None), "Fetching...");
        assert_eq!(progress("Fetching", Some(3601)), "Fetching... 60:01");
    }
}

pub(crate) mod dashboard;
pub(crate) mod pull_composer;
pub(crate) mod signature;
pub(crate) mod sparse;
pub(crate) mod stack;
