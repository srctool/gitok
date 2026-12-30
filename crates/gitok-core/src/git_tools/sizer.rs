//! Explicit, read-only measurements of reachable objects. No working tree scan.
use crate::{Cancel, WorktreeGuard, environment, process};
use serde::Deserialize;
use std::{path::Path, process::Stdio, time::Duration};

#[derive(Debug, Deserialize)]
pub struct Metric {
    pub value: u64,
    #[serde(default, rename = "objectDescription")]
    pub location: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub unique_commit_count: Metric,
    pub unique_blob_count: Metric,
    pub unique_blob_size: Metric,
    pub max_blob_size: Metric,
    pub max_checkout_blob_size: Metric,
    pub max_tree_entries: Metric,
    pub max_history_depth: Metric,
}

fn decode(bytes: &[u8]) -> Result<Report, &'static str> {
    let mut report: Report = serde_json::from_slice(bytes)
        .map_err(|_| "Unexpected git-sizer output. Check that it supports JSON version 2.")?;
    for metric in [
        &mut report.max_blob_size,
        &mut report.max_checkout_blob_size,
        &mut report.max_tree_entries,
    ] {
        if let Some(location) = &mut metric.location {
            location.retain(|c| !c.is_control());
            *location = crate::redact_diagnostic(location)
                .chars()
                .take(180)
                .collect();
        }
    }
    Ok(report)
}

pub fn analyze(repo: &Path, approved: &Path, cancel: &Cancel) -> Result<Report, &'static str> {
    const CHANGED: &str = "The repository changed. Reopen Repository Health.";
    const FAILED: &str =
        "Could not analyze the repository. Check git-sizer and the local Git objects.";
    if super::available(super::SIZER, repo).as_deref() != Some(approved) {
        return Err("git-sizer is missing or moved. Check its installation in Git Tools.");
    }
    let guard = WorktreeGuard::capture(repo).ok_or(CHANGED)?;
    if !guard.matches(repo) || cancel.is_requested() {
        return Err(CHANGED);
    }
    let mut cmd = environment::program_command(approved);
    cmd.current_dir(repo)
        .args([
            "--json",
            "--json-version=2",
            "--names=full",
            "--no-progress",
        ])
        .stdin(Stdio::null())
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_PREFIX")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "");
    if let Some(path) = environment::path() {
        cmd.env("PATH", path);
    }
    environment::detach(&mut cmd);
    environment::own_group(&mut cmd);
    let result =
        process::run(cmd, &[], Some(cancel), Some(Duration::from_secs(120))).map_err(|_| FAILED)?;
    if result.timed_out {
        return Err(
            "git-sizer took more than two minutes. Run it in a terminal for this repository.",
        );
    }
    if !result.output.status.success() || cancel.is_requested() {
        return Err(FAILED);
    }
    if !guard.matches(repo) {
        return Err(CHANGED);
    }
    decode(&result.output.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_or_invalid_results_are_not_reported_as_zero() {
        for data in ["{}", "null", "not JSON", r#"{"maxBlobSize":{"value":-1}}"#] {
            assert!(decode(data.as_bytes()).is_err());
        }
    }

    #[test]
    fn locations_are_bounded_and_controls_removed() {
        let path = format!("refs/heads/main:line\n{}", "a".repeat(500));
        let report = serde_json::json!({
            "uniqueCommitCount":{"value":3}, "uniqueBlobCount":{"value":2},
            "uniqueBlobSize":{"value":9000000000u64}, "maxBlobSize":{"value":8000000000u64,"objectDescription":path},
            "maxCheckoutBlobSize":{"value":1}, "maxTreeEntries":{"value":1}, "maxHistoryDepth":{"value":2}
        });
        let parsed = decode(&serde_json::to_vec(&report).unwrap()).unwrap();
        assert_eq!(parsed.unique_blob_size.value, 9000000000);
        let path = parsed.max_blob_size.location.unwrap();
        assert!(!path.contains('\n'));
        assert_eq!(path.len(), 180);
        assert!(parsed.max_tree_entries.location.is_none());
    }
}
