//! Read GitLab through glab, using one authenticated project query per page.
use super::*;
use crate::{Cancel, RemoteEntry};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub struct GitLabProvider {
    host: String,
    path: String,
    cancel: Cancel,
    program: Option<PathBuf>,
}

impl GitLabProvider {
    pub fn new(remote: &RemoteEntry, cancel: Cancel) -> Option<Self> {
        let Repository::GitLab { host, path } = remote.hosting_repository()? else {
            return None;
        };
        Some(Self {
            host,
            path,
            cancel,
            program: None,
        })
    }

    pub fn with_program(mut self, path: Option<&Path>) -> Self {
        self.program = path.map(Path::to_owned);
        self
    }

    fn command(&self) -> Result<std::process::Command, Error> {
        if self.cancel.is_requested() {
            return Err(Error::Cancelled);
        }
        let mut cmd = cli::command("glab", self.program.as_deref())?;
        cmd.env("GLAB_PROMPT_DISABLED", "1")
            .env("GLAB_ENABLE_CI_AUTOLOGIN", "false")
            .env("GLAB_CHECK_UPDATE", "false")
            .env_remove("DEBUG")
            .env_remove("GLAB_DEBUG");
        // Unscoped environment tokens override glab's per-host credentials.
        let env_host = std::env::var("GITLAB_HOST").unwrap_or_else(|_| "gitlab.com".into());
        if !env_host.eq_ignore_ascii_case(&self.host) {
            for key in [
                "GITLAB_TOKEN",
                "GITLAB_ACCESS_TOKEN",
                "OAUTH_TOKEN",
                "CI_JOB_TOKEN",
            ] {
                cmd.env_remove(key);
            }
        }
        Ok(cmd)
    }

    fn api(&self, endpoint: &str, body: Option<Value>) -> Result<Vec<u8>, Error> {
        // glab rejects a port in --hostname. Don't silently query port 443
        // when the selected remote requires a nonstandard API endpoint.
        let hostname = if let Some((name, _)) = self.host.split_once(':') {
            let mut config = self.command()?;
            config.args(["config", "get", "api_host", "--host", name]);
            let configured = cli::run(config, &[], &self.cancel).map_err(|e| {
                if e == Error::Unavailable {
                    Error::Authentication
                } else {
                    e
                }
            })?;
            if !String::from_utf8_lossy(&configured)
                .trim()
                .eq_ignore_ascii_case(&self.host)
            {
                return Err(Error::Authentication);
            }
            name
        } else {
            &self.host
        };
        let mut cmd = self.command()?;
        cmd.args(["api", "--hostname", hostname, endpoint]);
        let input = if let Some(request) = body {
            cmd.args(["--method", "POST", "--input", "-"]);
            request.to_string().into_bytes()
        } else {
            cmd.args(["--method", "GET"]);
            vec![]
        };
        cli::run(cmd, &input, &self.cancel)
    }

    fn read(&self, field: &str, after: Option<&str>) -> Result<(String, Value), Error> {
        let query = format!(
            "query($path: ID!, $after: String) {{
            currentUser {{ username }}
            project(fullPath: $path) {{ result: {field} }}
        }}"
        );
        let bytes = self.api(
            "graphql",
            Some(json!({"query":query,
            "variables":{"path":self.path,"after":after}})),
        )?;
        let mut response: Value =
            serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)?;
        if let Some(error) = response["errors"].get(0) {
            return Err(cli::failure(&error.to_string()));
        }
        let data = &mut response["data"];
        if data.get("currentUser").is_some_and(Value::is_null) {
            return Err(Error::Authentication);
        }
        let user = text(&data["currentUser"]["username"])?;
        let result = data["project"]["result"].take();
        if result.is_null() {
            return Err(Error::AccessAs(user));
        }
        Ok((user, result))
    }

    fn thread(&self, kind: &str, number: u64, after: Option<&str>) -> Result<Discussion, Error> {
        let field = format!(
            r#"{kind}(iid:"{number}") {{
            description notes(first:25,after:$after) {{
                pageInfo {{ hasNextPage endCursor }}
                nodes {{ author {{ username }} body system }}
            }}
        }}"#
        );
        let (account, item) = self.read(&field, after)?;
        let comments = Page::from_connection(&item["notes"], account, |v| {
            Ok((
                v["system"].as_bool().unwrap_or(false),
                Comment {
                    author: author(v),
                    body: text(&v["body"])?,
                },
            ))
        })?;
        Ok(Discussion {
            body: item["description"].as_str().unwrap_or_default().into(),
            comments: Page {
                account: comments.account,
                next: comments.next,
                items: comments
                    .items
                    .into_iter()
                    .filter_map(|(system, c)| (!system).then_some(c))
                    .collect(),
            },
        })
    }

    fn viewer(&self) -> Result<String, Error> {
        let bytes = self.api("user", None)?;
        let user: Value = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)?;
        text(&user["username"])
    }
}

fn text(value: &Value) -> Result<String, Error> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or(Error::InvalidResponse)
}

fn iid(v: &Value) -> Result<u64, Error> {
    v["iid"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .filter(|n| *n > 0)
        .ok_or(Error::InvalidResponse)
}

fn author(v: &Value) -> String {
    v["author"]["username"]
        .as_str()
        .unwrap_or("Deleted user")
        .into()
}

fn issue(v: &Value) -> Result<Issue, Error> {
    let names = |key: &str, field: &str| {
        v[key]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|n| n[field].as_str().map(str::to_owned))
            .collect()
    };
    Ok(Issue {
        number: iid(v)?,
        title: text(&v["title"])?,
        updated: text(&v["updatedAt"])?,
        labels: names("labels", "title"),
        assignees: names("assignees", "username"),
    })
}

fn change(v: &Value) -> Result<ChangeRequest, Error> {
    let mut requested = vec![];
    let mut changes = false;
    for reviewer in v["reviewers"]["nodes"].as_array().into_iter().flatten() {
        match reviewer["mergeRequestInteraction"]["reviewState"].as_str() {
            Some("REQUESTED_CHANGES") => changes = true,
            Some("UNREVIEWED" | "REVIEW_STARTED") => requested.push(text(&reviewer["username"])?),
            _ => {}
        }
    }
    // GitLab can report approved=true when no approvals are required.
    let review = if changes {
        Some("CHANGES_REQUESTED")
    } else if v["approved"] == true
        && v["approvedBy"]["nodes"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
    {
        Some("APPROVED")
    } else if !requested.is_empty() {
        Some("REVIEW_REQUIRED")
    } else {
        None
    };
    Ok(ChangeRequest {
        number: iid(v)?,
        title: text(&v["title"])?,
        author: author(v),
        source: text(&v["sourceBranch"])?,
        target: text(&v["targetBranch"])?,
        head_repository: v["sourceProject"]["fullPath"].as_str().map(str::to_owned),
        head_oid: v["diffHeadSha"].as_str().map(str::to_owned),
        draft: v["draft"].as_bool().ok_or(Error::InvalidResponse)?,
        review: review.map(str::to_owned),
        requested,
        checks: v["headPipeline"]["status"].as_str().map(str::to_owned),
    })
}

impl HostingProvider for GitLabProvider {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            changes: "Merge Requests",
            merge_queue: false,
        }
    }

    fn issues(&self, closed: bool, after: Option<&str>) -> Result<Page<Issue>, Error> {
        let state = if closed { "closed" } else { "opened" };
        let field = format!(
            "issues(first:25,after:$after,state:{state},sort:UPDATED_DESC) {{
            pageInfo {{ hasNextPage endCursor }}
            nodes {{ iid title updatedAt labels(first:100) {{ nodes {{ title }} }}
                assignees(first:100) {{ nodes {{ username }} }} }}
        }}"
        );
        let (account, result) = self.read(&field, after)?;
        Page::from_connection(&result, account, issue)
    }

    fn changes(&self, after: Option<&str>) -> Result<Page<ChangeRequest>, Error> {
        let field = "mergeRequests(first:25,after:$after,state:opened,sort:UPDATED_DESC) {
            pageInfo { hasNextPage endCursor }
            nodes { iid title author { username } sourceBranch targetBranch sourceProject { fullPath }
                diffHeadSha draft approved approvedBy(first:1) { nodes { username } }
                reviewers(first:100) { nodes { username mergeRequestInteraction { reviewState } } }
                headPipeline { status } }
        }";
        let (account, result) = self.read(field, after)?;
        Page::from_connection(&result, account, change)
    }

    fn discussion(&self, number: u64, after: Option<&str>) -> Result<Discussion, Error> {
        self.thread("issue", number, after)
    }

    fn change_discussion(&self, number: u64, after: Option<&str>) -> Result<Discussion, Error> {
        self.thread("mergeRequest", number, after)
    }

    fn diff(&self, number: u64) -> Result<ChangeDiff, Error> {
        let account = self.viewer()?;
        let path = self.path.replace('/', "%2F");
        let bytes = self.api(
            &format!("projects/{path}/merge_requests/{number}/raw_diffs"),
            None,
        )?;
        if self.viewer()? != account {
            return Err(Error::AccountChanged);
        }
        Ok(ChangeDiff {
            account,
            patch: String::from_utf8_lossy(&bytes).into_owned(),
        })
    }

    fn queue(&self, _: Option<&str>, _: Option<&str>) -> Result<Page<QueueEntry>, Error> {
        Err(Error::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_and_pipeline_are_independent() {
        let mut v = json!({
            "iid":"4", "title":"Example", "draft":false, "sourceBranch":"topic",
            "targetBranch":"main", "approved":true,"approvedBy":{"nodes":[]},
            "headPipeline":{"status":"SUCCESS"}
        });
        let mr = change(&v).unwrap();
        assert_eq!(mr.review, None);
        assert_eq!(mr.checks.as_deref(), Some("SUCCESS"));
        v["reviewers"] = json!({"nodes":[{"username":"ada","mergeRequestInteraction":{"reviewState":"UNREVIEWED"}}]});
        assert_eq!(
            change(&v).unwrap().review.as_deref(),
            Some("REVIEW_REQUIRED")
        );
        v["approvedBy"] = json!({"nodes":[{"username":"ada"}]});
        v["reviewers"]["nodes"][0]["mergeRequestInteraction"]["reviewState"] = json!("APPROVED");
        v["headPipeline"] = Value::Null;
        let mr = change(&v).unwrap();
        assert_eq!(mr.review.as_deref(), Some("APPROVED"));
        assert!(mr.requested.is_empty());
        assert_eq!(mr.checks, None);
    }
}
