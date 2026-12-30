//! Keep only grouping keys from the PR body. A bare reference is scoped to
//! the base repository, never the fork or another workspace member.
use super::*;
use regex::Regex;
use std::{collections::BTreeSet, sync::LazyLock};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PullGroup {
    Task(String),
    Issue(String),
    Repository(String),
}

#[derive(Clone, Debug)]
pub struct WorkspacePull {
    pub pr: ChangeRequest,
    pub groups: BTreeSet<PullGroup>,
    pub dependencies: BTreeSet<String>,
}

impl GitHubProvider {
    pub fn workspace_pulls(&self, after: Option<&str>) -> Result<Page<WorkspacePull>, Error> {
        let response = self.pull_page(after, true)?;
        let slug = format!("{}/{}", self.owner, self.name);
        response.page(&response.repo["pullRequests"], |v| {
            let pr = change(v)?;
            let (groups, dependencies) = links(
                &slug,
                &pr.title,
                v["body"].as_str().ok_or(Error::InvalidResponse)?,
            );
            Ok(WorkspacePull {
                pr,
                groups,
                dependencies,
            })
        })
    }
}

fn links(repo: &str, title: &str, body: &str) -> (BTreeSet<PullGroup>, BTreeSet<String>) {
    static REF: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)(?:^|[\s(\[,;:])(?:https://github\.com/([a-z0-9-]+/[\w.-]+)/(issues|pull)/|(?:([a-z0-9-]+/[\w.-]+))?#)([0-9]+)\b"
    ).unwrap()
    });
    let mut groups = BTreeSet::new();
    let mut dependencies = BTreeSet::new();
    let mut code = false;
    for line in std::iter::once(title).chain(body.lines()).map(str::trim) {
        if line.starts_with("~~~") || line.starts_with("```") {
            code = !code;
            continue;
        }
        if code || line.starts_with('>') {
            continue;
        }
        let line = line.trim_start_matches("- ");
        let mut dependency = false;
        if let Some((key, value)) = line.split_once(':') {
            let value = value.trim();
            if key.eq_ignore_ascii_case("task")
                && !value.is_empty()
                && value.len() <= 128
                && !REF.is_match(value)
            {
                groups.insert(PullGroup::Task(value.to_owned()));
                continue;
            }
            dependency =
                key.eq_ignore_ascii_case("depends on") || key.eq_ignore_ascii_case("depends-on");
        }
        for m in REF.captures_iter(line) {
            let Ok(n) = m[4].parse::<u64>() else { continue };
            if n == 0 {
                continue;
            }
            let slug = m.get(1).or_else(|| m.get(3)).map_or(repo, |s| s.as_str());
            let key = format!("{}#{n}", slug.to_ascii_lowercase());
            if dependency {
                dependencies.insert(key);
            } else if !m
                .get(2)
                .is_some_and(|s| s.as_str().eq_ignore_ascii_case("pull"))
            {
                groups.insert(PullGroup::Issue(key));
            }
        }
    }
    if groups.is_empty() {
        groups.insert(PullGroup::Repository(repo.to_ascii_lowercase()));
    }
    (groups, dependencies)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_reference_is_local_but_a_qualified_reference_connects_repositories() {
        let a = links("Team/API", "Fix #42", "").0;
        let b = links("team/ui", "Fix #42", "").0;
        assert!(a.is_disjoint(&b));
        assert_eq!(a, links("team/api", "Issue", "Task: #42").0);
        assert_eq!(
            a,
            links(
                "team/ui",
                "Refs Team/api#42",
                "Fixes https://github.com/team/api/issues/42"
            )
            .0
        );
        assert_eq!(a.len(), 1);
    }

    #[test]
    fn dependencies_are_not_issues_and_quoted_examples_are_ignored() {
        let (groups, deps) = links(
            "team/app",
            "Update",
            "Task: rollout\nDepends on: #7, dev/sdk#9 https://github.com/team/ui/pull/10\n> #42\n~~~\n#43\n~~~\nhttps://example.org/team/api/issues/3",
        );
        assert_eq!(groups, BTreeSet::from([PullGroup::Task("rollout".into())]));
        assert_eq!(
            deps,
            BTreeSet::from(["team/app#7".into(), "dev/sdk#9".into(), "team/ui#10".into()])
        );
        assert_eq!(
            links(
                "team/app",
                "Simple change",
                "See https://github.com/team/app/pull/1"
            )
            .0,
            BTreeSet::from([PullGroup::Repository("team/app".into())])
        );
    }
}
