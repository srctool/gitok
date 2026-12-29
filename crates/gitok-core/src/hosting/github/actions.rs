use super::*;

#[derive(Clone, Debug)]
pub struct ActionRun {
    pub id: u64,
    pub attempt: u64,
    pub name: String,
    pub branch: String,
    pub sha: String,
    pub created: String,
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct ActionJob {
    pub name: String,
    pub status: String,
    pub url: String,
    pub failures: Vec<FailedStep>,
}
#[derive(Clone, Debug)]
pub struct FailedStep {
    pub name: String,
    pub url: String,
}

fn id(value: &Value) -> Result<u64, Error> {
    value
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or(Error::InvalidResponse)
}
fn status(v: &Value) -> Result<String, Error> {
    let state = string(&v["status"])?;
    if state == "completed" {
        string(&v["conclusion"])
    } else {
        Ok(state)
    }
}
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"._-~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

impl GitHubProvider {
    fn actions_page<T>(
        &self,
        endpoint: &str,
        filter: &str,
        field: &str,
        page: u32,
        parse: impl Fn(&Value) -> Result<T, Error>,
    ) -> Result<Page<T>, Error> {
        let account = self.viewer()?;
        let path = format!(
            "repos/{}/{}/actions/{endpoint}?per_page=30&page={page}{filter}",
            self.owner, self.name
        );
        let bytes = self.request(&path, None, "Accept: application/vnd.github+json")?;
        let result: Value = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)?;
        if self.viewer()? != account {
            return Err(Error::AccountChanged);
        }
        let rows = result[field].as_array().ok_or(Error::InvalidResponse)?;
        let total = result["total_count"]
            .as_u64()
            .ok_or(Error::InvalidResponse)?;
        let next = (!rows.is_empty() && u64::from(page) * 30 < total)
            .then(|| page.saturating_add(1).to_string());
        Ok(Page {
            items: rows.iter().map(parse).collect::<Result<_, _>>()?,
            account,
            next,
        })
    }

    pub fn action_runs(
        &self,
        branch: &str,
        sha: &str,
        page: u32,
    ) -> Result<Page<ActionRun>, Error> {
        let mut filter = String::new();
        if !branch.is_empty() {
            filter.push_str(&format!("&branch={}", encode(branch)));
        }
        if !sha.is_empty() {
            if !matches!(sha.len(), 40 | 64) || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(Error::Unavailable);
            }
            filter.push_str(&format!("&head_sha={sha}"));
        }
        self.actions_page("runs", &filter, "workflow_runs", page, |v| {
            let sha = string(&v["head_sha"])?;
            if !matches!(sha.len(), 40 | 64) || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(Error::InvalidResponse);
            }
            Ok(ActionRun {
                id: id(&v["id"])?,
                attempt: id(&v["run_attempt"])?,
                name: string(&v["name"]).or_else(|_| string(&v["path"]))?,
                branch: v["head_branch"].as_str().unwrap_or_default().to_owned(),
                sha,
                created: string(&v["created_at"])?,
                status: status(v)?,
            })
        })
    }

    pub fn action_jobs(&self, run: &ActionRun, page: u32) -> Result<Page<ActionJob>, Error> {
        self.actions_page(
            &format!("runs/{}/attempts/{}/jobs", run.id, run.attempt),
            "",
            "jobs",
            page,
            |v| {
                let url = format!(
                    "https://github.com/{}/{}/actions/runs/{}/job/{}",
                    self.owner,
                    self.name,
                    run.id,
                    id(&v["id"])?
                );
                let mut failures = Vec::new();
                for step in v["steps"].as_array().into_iter().flatten() {
                    if matches!(step["conclusion"].as_str(), Some("failure" | "timed_out")) {
                        failures.push(FailedStep {
                            name: string(&step["name"])?,
                            url: format!("{url}#step:{}:1", id(&step["number"])?),
                        });
                    }
                }
                Ok(ActionJob {
                    name: string(&v["name"])?,
                    status: status(v)?,
                    url,
                    failures,
                })
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dashboard_pins_attempt_and_builds_log_urls_locally() {
        let mut provider = GitHubProvider::new(
            &RemoteEntry {
                name: "origin".into(),
                fetch: "https://github.com/team/app.git".into(),
                push: None,
            },
            Cancel::default(),
        )
        .unwrap();
        provider.fixture = Some(|path, _| {
            let value = if path == "graphql" {
                json!({"data":{"viewer":{"login":"me"}}})
            } else if path.contains("/runs?") {
                assert!(
                    path.ends_with(&format!("&branch=fix%2Fx%26y&head_sha={}", "a".repeat(40)))
                );
                json!({"total_count":32,"workflow_runs":[{"id":9,"run_attempt":2,"name":"CI","head_branch":"fix/x&y","head_sha":"a".repeat(40),"created_at":"today","status":"completed","conclusion":"failure"}]})
            } else {
                assert!(path.contains("/runs/9/attempts/2/jobs?"));
                json!({"total_count":1,"jobs":[{"id":7,"name":"Build","status":"completed","conclusion":"failure","html_url":"https://example.invalid","steps":[{"name":"Test","number":4,"conclusion":"failure"}]}]})
            };
            Ok(value.to_string().into_bytes())
        });
        let runs = provider.action_runs("fix/x&y", &"a".repeat(40), 1).unwrap();
        assert_eq!(runs.next.as_deref(), Some("2"));
        let jobs = provider.action_jobs(&runs.items[0], 1).unwrap();
        assert_eq!(
            jobs.items[0].failures[0].url,
            "https://github.com/team/app/actions/runs/9/job/7#step:4:1"
        );
        assert!(provider.action_runs("", "abc", 1).is_err());
        assert_eq!(
            status(&json!({"status":"in_progress","conclusion":null})).unwrap(),
            "in_progress"
        );
        assert_eq!(
            status(&json!({"status":"completed","conclusion":"cancelled"})).unwrap(),
            "cancelled"
        );
    }
}
