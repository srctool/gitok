//! Scan only an explicit input. Never forward scanner output, matched text,
//! fingerprints, descriptions or diagnostics to the UI or command console.
use super::{BETTERLEAKS, available, preview, temporary_directory};
use crate::{Cancel, environment, git, paths::path_from_bytes, process};
use serde::Deserialize;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

const FAILED: &str =
    "Betterleaks could not verify the entire input. Check Git Tools and try again.";
const CANCELLED: &str = "Secret scan cancelled.";
const LIMIT: usize = 4 * 1024 * 1024;
const LARGE: &str =
    "The staged text exceeds the 4 MiB scan limit. Stage fewer files and try again.";

#[derive(Debug)]
pub struct Finding {
    pub path: PathBuf,
    pub line: usize,
    pub kind: &'static str,
}

#[derive(Default, Debug)]
pub struct Scan {
    pub files: usize,
    pub skipped: usize,
    pub findings: Vec<Finding>,
}

#[derive(Deserialize)]
struct Report {
    schema_version: String,
    findings: Vec<Hit>,
    scan: Metadata,
}

#[derive(Deserialize)]
struct Metadata {
    state: String,
    source: Source,
    bytes_scanned: usize,
    num_findings: usize,
}

#[derive(Deserialize)]
struct Source {
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct Hit {
    rule_id: String,
    location: Location,
}

#[derive(Deserialize)]
struct Location {
    start_line: usize,
}

impl Hit {
    // Do not render free-form strings from a scanner, even on a redacted report.
    fn kind(&self) -> &'static str {
        let rule = self.rule_id.as_str();
        if rule.contains("password") {
            "Password"
        } else if rule.contains("private-key") {
            "Private key"
        } else if rule.starts_with("github-") {
            "GitHub credential"
        } else if rule.starts_with("gitlab-") {
            "GitLab credential"
        } else if rule.starts_with("aws-") {
            "AWS credential"
        } else if rule.contains("token") || rule.contains("jwt") {
            "Token"
        } else if rule.contains("key") {
            "API key"
        } else {
            "Potential secret"
        }
    }
}

fn decode(bytes: &[u8], exit: Option<i32>, text: &str) -> Result<Vec<Hit>, &'static str> {
    let report: Report = serde_json::from_slice(bytes).map_err(|_| FAILED)?;
    let scan = report.scan;
    let lines = text.lines().count();
    if report.schema_version != "1"
        || scan.state != "complete"
        || scan.source.kind != "stdin"
        || scan.bytes_scanned != text.len()
        || scan.num_findings != report.findings.len()
        || exit != Some(if report.findings.is_empty() { 0 } else { 23 })
        || report
            .findings
            .iter()
            .any(|hit| hit.rule_id.is_empty() || !(1..=lines).contains(&hit.location.start_line))
    {
        return Err(FAILED);
    }
    Ok(report.findings)
}

fn scan(
    repo: &Path,
    approved: &Path,
    text: &str,
    cancel: &Cancel,
) -> Result<Vec<Hit>, &'static str> {
    if cancel.is_requested() {
        return Err(CANCELLED);
    }
    if available(BETTERLEAKS, repo).as_deref() != Some(approved) {
        return Err("Betterleaks is missing or moved. Check its installation in Git Tools.");
    }
    if text.is_empty() {
        return Ok(vec![]);
    }
    let dir = temporary_directory().map_err(|_| FAILED)?;
    // No inherited provider/config variables, repository rules, allow markers or network validation.
    let mut cmd = preview::command(approved, dir.path(), &[]);
    cmd.args([
        "stdin",
        "--redact=100",
        "--no-allow-signatures",
        "--no-color",
        "--no-banner",
        "--silent",
        "--validate=false",
        "--analyze=false",
        "--output=-",
        "--exit-code=23",
        "--log-level=error",
    ]);
    environment::detach(&mut cmd);
    environment::own_group(&mut cmd);
    let result = process::run(
        cmd,
        text.as_bytes(),
        Some(cancel),
        Some(Duration::from_secs(45)),
    )
    .map_err(|_| FAILED)?;
    if cancel.is_requested() {
        return Err(CANCELLED);
    }
    if result.timed_out || !result.output.stderr.is_empty() {
        return Err(FAILED);
    }
    decode(&result.output.stdout, result.output.status.code(), text)
}

/// Inspect the exact prompt that will be written to the agent's stdin.
pub fn check_request(
    repo: &Path,
    approved: &Path,
    request: &str,
    cancel: &Cancel,
) -> Result<(), String> {
    let hits = scan(repo, approved, request, cancel)?;
    if let Some(hit) = hits.first() {
        return Err(format!(
            "Nothing sent to the agent. Betterleaks found {} on request line {} ({} total). Review the changes and instructions.",
            hit.kind(),
            hit.location.start_line,
            hits.len()
        ));
    }
    Ok(())
}

fn staged_entries(repo: &Path) -> Result<Vec<u8>, &'static str> {
    git::read_up_to(
        repo,
        [
            "diff",
            "--cached",
            "--raw",
            "--no-ext-diff",
            "--no-textconv",
            "--no-abbrev",
            "--no-renames",
            "--ignore-submodules=none",
            "--diff-filter=ACMTU",
            "-z",
            "--",
        ],
        LIMIT,
        false,
    )
    .map_err(|_| FAILED)?
    .ok_or(LARGE)
}

/// Pin the staged blob IDs and compare the index again before displaying results.
/// No working-tree files or repository-supplied scanner configuration are read.
pub fn staged(repo: &Path, approved: &Path, cancel: &Cancel) -> Result<Scan, &'static str> {
    git::offline(|| {
        let raw = staged_entries(repo)?;
        let mut input = String::new();
        let mut starts = Vec::new();
        let mut line = 1;
        let mut report = Scan::default();
        let mut entries = raw.split(|b| *b == 0);
        while let Some(header) = entries.next().filter(|h| !h.is_empty()) {
            if cancel.is_requested() {
                return Err(CANCELLED);
            }
            let path = path_from_bytes(entries.next().ok_or(FAILED)?);
            let fields = std::str::from_utf8(header)
                .map_err(|_| FAILED)?
                .split_whitespace()
                .collect::<Vec<_>>();
            let [_, mode, _, oid, status] = fields.as_slice() else {
                return Err(FAILED);
            };
            if *status == "U" {
                return Err("Resolve the conflicts before scanning staged files.");
            }
            if *mode == "160000" {
                report.skipped += 1;
                continue;
            }
            if !matches!(oid.len(), 40 | 64) || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(FAILED);
            }
            let bytes = git::read_up_to(repo, ["cat-file", "blob", oid], LIMIT, false)
                .map_err(|_| FAILED)?
                .ok_or(LARGE)?;
            let Ok(content) = std::str::from_utf8(&bytes) else {
                report.skipped += 1;
                continue;
            };
            if content.contains('\0') {
                report.skipped += 1;
                continue;
            }
            if input.len() + content.len() + 2 > LIMIT {
                return Err(LARGE);
            }
            starts.push((line, path));
            input.push_str(content);
            input.push_str("\n\n");
            line += content.bytes().filter(|b| *b == b'\n').count() + 2;
        }
        report.files = starts.len();
        if report.files > 0 {
            for hit in scan(repo, approved, &input, cancel)? {
                let number = hit.location.start_line;
                let count = starts.partition_point(|(first, _)| *first <= number);
                let (first, path) = &starts[count - 1];
                report.findings.push(Finding {
                    path: path.clone(),
                    line: number - first + 1,
                    kind: hit.kind(),
                });
            }
        }
        if cancel.is_requested() {
            return Err(CANCELLED);
        }
        if staged_entries(repo)? != raw {
            return Err("Staged files changed. Scan again.");
        }
        Ok(report)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_or_incomplete_reports_never_clear_a_request() {
        let clean=br#"{"schema_version":"1","scan":{"state":"complete","source":{"type":"stdin"},"bytes_scanned":4,"num_findings":0},"findings":[]}"#;
        assert!(decode(clean, Some(0), "text").is_ok());
        assert!(decode(clean, Some(0), "longer").is_err());
        assert!(decode(clean, Some(23), "text").is_err());
        assert!(decode(b"private scanner output", Some(0), "text").is_err());
        let mut report: serde_json::Value = serde_json::from_slice(clean).unwrap();
        report["scan"]["state"] = "partial".into();
        assert!(decode(&serde_json::to_vec(&report).unwrap(), Some(0), "text").is_err());
        report["scan"]["state"] = "complete".into();
        report["scan"]["num_findings"] = 1.into();
        assert!(decode(&serde_json::to_vec(&report).unwrap(), Some(23), "text").is_err());
    }
}
