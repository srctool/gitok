//! Exercise the CLI boundary without reading real credentials or making network requests.
#![cfg(unix)]
use gitok_core::{
    Cancel, RemoteEntry,
    hosting::{Error, GitLabProvider, HostingProvider},
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

fn provider(path: &Path, url: &str) -> GitLabProvider {
    GitLabProvider::new(
        &RemoteEntry {
            name: "upstream".into(),
            fetch: url.into(),
            push: Some("git@github.com:author/app.git".into()),
        },
        Cancel::default(),
    )
    .unwrap()
    .with_program(Some(path))
}

fn executable(path: &Path, script: &str) {
    fs::write(path, format!("#!/bin/sh\nset -eu\n{script}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn custom_host_reads_distinct_issue_and_mr_threads_and_raw_diff() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("glab test");
    executable(
        &path,
        r#"
test "$1 $2 $3" = "api --hostname code.example.org"
case "$4" in
    user) echo '{"username":"dev"}'; exit ;;
    projects/group%2Fsub%2Fapp/merge_requests/7/raw_diffs)
        test "$5 $6" = "--method GET"
        echo '+change'; exit ;;
    graphql) test "$5 $6 $7 $8" = "--method POST --input -" ;;
    *) exit 1 ;;
esac
body=$(cat)
case "$body" in *'"path":"group/sub/app"'*) ;; *) exit 1 ;; esac
case "$body" in
    *issues*state:opened*) result='{"pageInfo":{"hasNextPage":true,"endCursor":"next"},"nodes":[{"iid":"7","title":"Issue","updatedAt":"today","labels":{"nodes":[{"title":"bug"}]},"assignees":{"nodes":[{"username":"dev"}]}}]}' ;;
    *issues*state:closed*'"after":"next"'*) result='{"pageInfo":{"hasNextPage":false},"nodes":[]}' ;;
    *mergeRequests*) result='{"pageInfo":{"hasNextPage":false},"nodes":[{"iid":"7","title":"MR","sourceBranch":"topic","targetBranch":"main","draft":true,"author":{"username":"writer"},"headPipeline":{"status":"RUNNING"},"reviewers":{"nodes":[{"username":"dev","mergeRequestInteraction":{"reviewState":"UNREVIEWED"}},{"username":"other","mergeRequestInteraction":{"reviewState":"REQUESTED_CHANGES"}}]}}]}' ;;
    *'mergeRequest(iid:'*) result='{"description":"MR thread","notes":{"pageInfo":{"hasNextPage":false},"nodes":[]}}' ;;
    *'issue(iid:'*) result='{"description":"Issue thread","notes":{"pageInfo":{"hasNextPage":true,"endCursor":"comments"},"nodes":[{"system":true,"body":"system"},{"body":"hello","author":{"username":"dev"}}]}}' ;;
    *) exit 1 ;;
esac
printf '{"data":{"currentUser":{"username":"dev"},"project":{"result":%s}}}' "$result"
"#,
    );
    let api = provider(&path, "ssh://git@code.example.org:2222/group/sub/app.git");
    assert_eq!(api.capabilities().changes, "Merge Requests");
    assert!(!api.capabilities().merge_queue);
    assert_eq!(api.queue(None, None).unwrap_err(), Error::Unavailable);
    let issues = api.issues(false, None).unwrap();
    assert_eq!(issues.items[0].number, 7);
    assert_eq!(issues.items[0].assignees, ["dev"]);
    assert_eq!(issues.items[0].labels, ["bug"]);
    assert!(
        api.issues(true, issues.next.as_deref())
            .unwrap()
            .items
            .is_empty()
    );
    let mr = api.changes(None).unwrap().items.remove(0);
    assert_eq!(mr.number, 7);
    assert_eq!(mr.checks.as_deref(), Some("RUNNING"));
    assert_eq!(mr.review.as_deref(), Some("CHANGES_REQUESTED"));
    assert_eq!(mr.requested, ["dev"]);
    assert!(mr.draft);
    let issue = api.discussion(7, None).unwrap();
    assert_eq!(issue.body, "Issue thread");
    assert_eq!(issue.comments.next.as_deref(), Some("comments"));
    assert_eq!(issue.comments.items.len(), 1);
    assert_eq!(issue.comments.items[0].body, "hello");
    assert_eq!(api.change_discussion(7, None).unwrap().body, "MR thread");
    assert_eq!(api.diff(7).unwrap().patch, "+change\n");
}

#[test]
fn custom_port_requires_matching_glab_configuration() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("glab");
    let api = provider(&path, "https://lab.example.org:8443/g/app");
    executable(&path, "echo lab.example.org:9443");
    assert_eq!(api.issues(false, None).unwrap_err(), Error::Authentication);
    executable(
        &path,
        r#"
if test "$*" = "config get api_host --host lab.example.org"; then echo lab.example.org:8443; exit; fi
test "$1 $2 $3 $4" = "api --hostname lab.example.org graphql"
cat >/dev/null
echo '{"data":{"currentUser":{"username":"me"},"project":{"result":{"pageInfo":{"hasNextPage":false},"nodes":[]}}}}'
"#,
    );
    assert_eq!(api.issues(false, None).unwrap().account, "me");
}

#[test]
fn gitlab_com_does_not_leak_failed_responses_or_mix_accounts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("glab");
    let api = provider(&path, "git@gitlab.com:g/app.git");
    assert_eq!(api.issues(false, None).unwrap_err(), Error::MissingCli);
    executable(
        &path,
        r#"
test "$3" = "gitlab.com"
cat >/dev/null
echo '{"errors":[{"message":"HTTP 401 secret"}],"data":{"currentUser":{"username":"me"}}}'
"#,
    );
    assert_eq!(api.issues(false, None).unwrap_err(), Error::Authentication);
    executable(
        &path,
        r#"
case "$4" in
    user) if test -f "$0.switched"; then echo '{"username":"new"}'; else echo '{"username":"me"}'; fi ;;
    *) touch "$0.switched"; echo '+secret' ;;
esac
"#,
    );
    assert!(matches!(api.diff(7), Err(Error::AccountChanged)));
}
