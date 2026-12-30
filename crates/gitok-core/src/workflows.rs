//! Explicit offline check of the committed workflow blobs in the outgoing range.
//! actionlint reads stdin from a temporary directory. Do not run repository
//! scripts or its optional shellcheck and pyflakes subprocesses.
use crate::{Change, ChangeKind, Comparison, FileContent, PushTarget, RepoStatus, git, git_tools};
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize, Debug)]
pub struct Finding {
    pub line: usize,
    pub column: usize,
    pub message: String,
    pub kind: String,
}

pub struct Checked {
    pub change: Change,
    pub findings: Vec<Finding>,
}

pub struct Report {
    pub range: Comparison,
    pub files: Vec<Checked>,
}

fn parse(output: &std::process::Output) -> Result<Vec<Finding>, String> {
    let invalid = "actionlint did not return a complete report. Check its version in Git Tools.";
    let mut issues: Vec<Finding> = serde_json::from_slice(&output.stdout).map_err(|_| invalid)?;
    if !(output.status.success() && issues.is_empty()
        || output.status.code() == Some(1) && !issues.is_empty())
    {
        return Err(invalid.into());
    }
    for issue in &mut issues {
        issue.message = git::redact_diagnostic(&issue.message);
    }
    Ok(issues)
}

fn is_workflow(change: &Change) -> bool {
    !change.is_submodule
        && change.kind != ChangeKind::Deleted
        && change.path.parent() == Some(Path::new(".github/workflows"))
        && matches!(
            change.path.extension().and_then(|x| x.to_str()),
            Some("yml" | "yaml")
        )
}

fn range(repo: &Path, target: &PushTarget) -> Result<Comparison, String> {
    let stale = "The push preview changed. Reopen outgoing commits.";
    let now = RepoStatus::read_at_root(repo).map_err(|e| e.to_string())?;
    if now.branch.push_target().as_ref() != Some(target) {
        return Err(stale.into());
    }
    let pair = target.compare_last_fetch(repo).map_err(|e| e.to_string())?;
    let tip = &pair.after().oid;
    // Incoming-only files are outside the outgoing review even on divergent branches.
    let base =
        git::read(repo, ["merge-base", &pair.before().oid, tip]).map_err(|e| e.to_string())?;
    Comparison::read(repo, String::from_utf8_lossy(&base).trim(), tip).map_err(|e| e.to_string())
}

pub fn check(repo: &Path, target: &PushTarget, approved: &Path) -> Result<Report, String> {
    git::offline(|| {
        let range_before = range(repo, target)?;
        if git_tools::available(git_tools::ACTIONLINT, repo).as_deref() != Some(approved) {
            return Err(
                "actionlint is missing or moved. Check the installation in Git Tools.".into(),
            );
        }
        let changes = range_before.changes(repo).map_err(|e| e.to_string())?;
        let mut files = vec![];
        for change in changes.into_iter().filter(is_workflow) {
            let name = change
                .path
                .to_str()
                .ok_or("The workflow path is not valid UTF-8.")?;
            let [_, FileContent::Bytes(bytes)] = range_before.versions(repo, &change) else {
                return Err(format!("Cannot load the committed workflow {name}."));
            };
            let result = git_tools::run(
                approved,
                &[
                    "-no-color",
                    "-shellcheck=",
                    "-pyflakes=",
                    "-format",
                    "{{json .}}",
                    "-stdin-filename",
                    name,
                    "-",
                ],
                &bytes,
                15,
            )?;
            files.push(Checked {
                change,
                findings: parse(&result)?,
            });
        }
        if range(repo, target)? != range_before {
            return Err("The outgoing range changed. Run the check again.".into());
        }
        Ok(Report {
            range: range_before,
            files,
        })
    })
}
