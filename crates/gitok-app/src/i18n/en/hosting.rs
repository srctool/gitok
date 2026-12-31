use super::{group_digits, number, operations};

const UNKNOWN: &str = "unknown";

pub(crate) const MERGE_REQUESTS: &str = "Merge Requests";
pub(crate) const OPEN_ON_GITLAB: &str = "Open on GitLab";
pub(crate) const CHOOSE_GLAB: &str = "Choose glab…";
pub(crate) const CHOOSE_GLAB_EXECUTABLE: &str = "Choose GitLab CLI executable";

pub(crate) fn gitlab_error(error: &gitok_core::hosting::Error) -> String {
    use gitok_core::hosting::Error;
    match error {
        Error::MissingCli => "GitLab CLI not found. Install glab or choose its location.",
        Error::LaunchFailed | Error::PermissionDenied => {
            "Cannot start glab. Check the executable and permissions."
        }
        Error::Authentication => "Sign in to GitLab CLI in a terminal, then check again.",
        Error::AccountChanged => "GitLab account changed. Refresh to reload.",
        Error::RateLimit => "GitLab API rate limit reached. Try again later.",
        Error::Offline => "Cannot reach GitLab. Check your connection and refresh.",
        Error::InvalidResponse => "Unexpected response from GitLab. Refresh to try again.",
        _ => return error.to_string(),
    }
    .into()
}

pub(crate) fn title(source: &gitok_core::hosting::Repository) -> String {
    if source.is_gitlab() {
        format!("GitLab · {}/{}", source.host(), source.path())
    } else {
        format!("GitHub · {}", source.path())
    }
}

pub(crate) fn merge_request(id: u64, title: &str) -> String {
    format!("!{id} {title}")
}

pub(crate) fn item(id: u64, title: &str) -> String {
    format!("#{id} {title}")
}

pub(crate) fn account(name: &str) -> String {
    format!("@{name}")
}

pub(crate) fn issue(labels: &[String], assignees: &[String], updated: &str) -> String {
    let names = assignees
        .iter()
        .map(|name| account(name))
        .collect::<Vec<_>>()
        .join(", ");
    [labels.join(", "), names, updated.to_owned()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

pub(crate) fn pull_request(
    author: &str,
    source: &str,
    target: &str,
    draft: bool,
    review: Option<&str>,
    checks: Option<&str>,
) -> String {
    let prefix = if draft { operations::DRAFT } else { "" };
    let decision = review.unwrap_or(operations::NO_DECISION);
    let ci = checks.unwrap_or(UNKNOWN);
    format!("@{author} · {source} → {target} · {prefix}{decision} · CI {ci}")
}

pub(crate) fn queue(branch: &str, position: Option<u64>, state: &str) -> String {
    let position = position
        .map(|n| group_digits(&n.to_string()))
        .unwrap_or_else(|| UNKNOWN.into());
    format!("{branch} · position {position} · {state}")
}

pub(crate) fn loaded(login: &str, count: usize, updated: &str) -> String {
    format!("@{login} · {} loaded · Updated {updated}", number(count))
}

pub(crate) const ISSUE_BRANCH: &str = "Create branch from issue";
pub(crate) const TARGET_REPO: &str = "Destination repository";
pub(crate) const BASE_BRANCH: &str = "Start from";
pub(crate) const BRANCH_NAME: &str = "New branch name";
pub(crate) const CREATE_LOCAL: &str = "Create and switch locally";
pub(crate) const BASE_UNAVAILABLE: &str =
    "No branch available. Check the repository or select another destination.";
pub(crate) fn branch_link(slug: &str, n: u64) -> String {
    let reference = gitok_core::hosting::Repository::issue_reference(slug, n);
    format!("Suggested commit footer · Refs: {reference}")
}

pub(crate) const REVIEW_WORKTREE: &str = "Review in worktree";
pub(crate) const OPEN_WORKTREE: &str = "Create and open worktree";
pub(crate) const NO_REVISION: &str = "The source repository or revision is unavailable.";
pub(crate) fn worktree_source(repo: &str, branch: &str, oid: &str) -> String {
    format!("{repo} · {branch}\n{oid}")
}
pub(crate) fn worktree_target(branch: &str, path: &std::path::Path) -> String {
    format!("Local branch {branch}\n{}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_stay_verbatim_while_counts_are_grouped() {
        assert_eq!(item(1234, "東京 1234"), "#1234 東京 1234");
        assert_eq!(
            loaded("user1234", 1234, "16:00"),
            "@user1234 · 1,234 loaded · Updated 16:00"
        );
        assert_eq!(
            queue("fix/1234", Some(1234), "READY"),
            "fix/1234 · position 1,234 · READY"
        );
        assert_eq!(
            queue("main", None, "WAITING"),
            "main · position unknown · WAITING"
        );
    }

    #[test]
    fn optional_fields_keep_the_review_direction_and_omit_empty_separators() {
        assert_eq!(issue(&[], &["ana".into(), "sam".into()], ""), "@ana, @sam");
        assert_eq!(issue(&[], &[], "today"), "today");
        assert_eq!(
            pull_request("ana", "fix/東京", "main", true, None, None),
            "@ana · fix/東京 → main · Draft · No decision · CI unknown"
        );
        assert_eq!(
            pull_request(
                "sam",
                "main",
                "release",
                false,
                Some("APPROVED"),
                Some("SUCCESS")
            ),
            "@sam · main → release · APPROVED · CI SUCCESS"
        );
    }
}
