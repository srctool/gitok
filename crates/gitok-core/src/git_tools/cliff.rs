//! Run with a fixed configuration outside the checkout. Repository templates
//! and remote integrations are never needed to group reviewed commits.
use crate::{environment, process};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
    time::Duration,
};

const CONFIG: &str = r#"
[changelog]
body = ""
[git]
conventional_commits = true
filter_unconventional = false
filter_commits = false
commit_parsers = [
    { message = "^feat[(!:]", group = "Features" },
    { message = "^fix[(!:]", group = "Fixes" },
    { message = "^docs[(!:]", group = "Documentation" },
    { message = ".*", group = "Other changes" },
]
"#;
const FAILED: &str =
    "Could not draft with git-cliff. Check the installation and the reviewed tag range.";
const MISMATCH: &str =
    "The git-cliff result did not match the reviewed commits. Review the range again.";

#[derive(Deserialize)]
struct Section {
    commits: Vec<Change>,
}
#[derive(Deserialize)]
struct Change {
    id: String,
    message: String,
    group: String,
    scope: Option<String>,
    // Plain commit messages have no breaking field.
    #[serde(default)]
    breaking: bool,
}

fn markdown(data: &[u8], commits: &[String]) -> Result<String, &'static str> {
    let sections: Vec<Section> = serde_json::from_slice(data).map_err(|_| FAILED)?;
    let mut expected: HashSet<_> = commits.iter().map(String::as_str).collect();
    let mut groups = BTreeMap::<String, String>::new();
    for change in sections.into_iter().flat_map(|section| section.commits) {
        if !expected.remove(change.id.as_str()) {
            return Err(MISMATCH);
        }
        let list = groups.entry(change.group).or_default();
        list.push_str("- ");
        if change.breaking {
            list.push_str("**Breaking** ");
        }
        if let Some(scope) = change.scope {
            list.push_str(&format!("**{scope}**: "));
        }
        let subject = change.message.lines().next().unwrap_or_default();
        list.push_str(&format!("{subject} ({})\n", &change.id[..7]));
    }
    if !expected.is_empty() {
        return Err(MISMATCH);
    }
    Ok(groups
        .into_iter()
        .map(|(heading, list)| format!("### {heading}\n\n{list}"))
        .collect::<Vec<_>>()
        .join("\n"))
}

pub(crate) fn generate(
    repo: &Path,
    approved: &Path,
    range: &str,
    commits: &[String],
) -> Result<String, &'static str> {
    if super::available(super::CLIFF, repo).as_deref() != Some(approved) {
        return Err("git-cliff is missing or moved. Check its installation in Git Tools.");
    }
    if commits.is_empty() {
        return Err("There are no changes in the selected range.");
    }
    let dir = tempfile::tempdir().map_err(|_| FAILED)?;
    let config = dir.path().join("draft.toml");
    std::fs::write(&config, CONFIG).map_err(|_| FAILED)?;
    let mut cmd = environment::program_command(approved);
    cmd.current_dir(dir.path()).env_clear();
    for key in ["PATH", "SystemRoot", "TEMP", "TMP", "TMPDIR"] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.env("HOME", dir.path())
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_LAZY_FETCH", "1")
        .args(["--offline", "--no-exec", "--context", "--config"])
        .arg(config)
        .args(["--tag-pattern", "^$", "--repository"])
        .arg(repo)
        .args(["--", range]);
    environment::detach(&mut cmd);
    environment::own_group(&mut cmd);
    let run = process::run(cmd, &[], None, Some(Duration::from_secs(30))).map_err(|_| FAILED)?;
    if run.timed_out || !run.output.status.success() {
        return Err(FAILED);
    }
    markdown(&run.output.stdout, commits)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_exact_reviewed_ids_once_and_keeps_breaking_scope() {
        let commit = r#"{"message":"add field\nbody","id":"abc1234","group":"Features","scope":"api","breaking":true}"#;
        let render = |items: &str| {
            markdown(
                format!(r#"[{{"commits":[{items}]}}]"#).as_bytes(),
                &["abc1234".into()],
            )
        };
        assert_eq!(
            render(commit).unwrap(),
            "### Features\n\n- **Breaking** **api**: add field (abc1234)\n"
        );
        let plain = r#"{"message":"Edit feature","id":"abc1234","group":"Other changes"}"#;
        assert_eq!(
            render(plain).unwrap(),
            "### Other changes\n\n- Edit feature (abc1234)\n"
        );
        assert_eq!(render(""), Err(MISMATCH));
        assert_eq!(render(&format!("{commit},{commit}")), Err(MISMATCH));
        assert_eq!(render(&commit.replace("abc1234", "ff01010")), Err(MISMATCH));
        assert_eq!(render("invalid"), Err(FAILED));
    }
}
