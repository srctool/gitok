//! gh menangani autentikasi. Jangan teruskan stderr, token, atau isi
//! respons yang gagal ke pesan kesalahan pengguna.
mod actions;
mod workspace;
pub use actions::{ActionJob, ActionRun, FailedStep};
pub use workspace::{PullGroup, WorkspacePull};
mod composer;
use super::*;
use crate::{Cancel, RemoteEntry, environment, process};
pub use composer::{PublishedPull, PullDraft, PullPreview};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};

#[cfg(test)]
type Fixture = fn(&str, Option<Value>) -> Result<Vec<u8>, Error>;

pub struct GitHubProvider {
    #[cfg(test)]
    fixture: Option<Fixture>,
    program: Option<std::path::PathBuf>,
    owner: String,
    name: String,
    cancel: Cancel,
}

const VERSION: &str = "X-GitHub-Api-Version: 2026-03-10";

fn failure(message: &str) -> Error {
    let text = message.to_ascii_lowercase();
    if ["rate limit", "rate_limit", "429"]
        .iter()
        .any(|v| text.contains(v))
    {
        Error::RateLimit
    } else if [
        "auth login",
        "authentication",
        "401",
        "bad credentials",
        "gh_token",
    ]
    .iter()
    .any(|v| text.contains(v))
    {
        Error::Authentication
    } else if [
        "403",
        "404",
        "forbidden",
        "not_found",
        "could not resolve to a repository",
        "not accessible",
    ]
    .iter()
    .any(|v| text.contains(v))
    {
        Error::Access
    } else if [
        "timeout",
        "error connecting",
        "no such host",
        "connection refused",
        "network is unreachable",
        "dial tcp",
    ]
    .iter()
    .any(|v| text.contains(v))
    {
        Error::Offline
    } else {
        Error::Unavailable
    }
}

impl GitHubProvider {
    pub fn new(remote: &RemoteEntry, cancel: Cancel) -> Option<Self> {
        let slug = remote.github_repository()?;
        let (owner, name) = slug.split_once('/')?;
        Some(Self {
            #[cfg(test)]
            fixture: None,
            program: None,
            owner: owner.into(),
            name: name.into(),
            cancel,
        })
    }

    pub fn with_program(mut self, path: Option<&std::path::Path>) -> Self {
        self.program = path.map(std::path::Path::to_owned);
        self
    }

    fn identify(&self, error: Error) -> Error {
        if error == Error::Access
            && let Ok(account) = self.viewer()
        {
            return Error::AccessAs(account);
        }
        error
    }

    fn api(&self, path: &str, body: Option<Value>) -> Result<Vec<u8>, Error> {
        self.request(path, body, "Accept: application/vnd.github.diff")
    }

    fn request(&self, path: &str, body: Option<Value>, accept: &str) -> Result<Vec<u8>, Error> {
        if self.cancel.is_requested() {
            return Err(Error::Cancelled);
        }
        #[cfg(test)]
        if let Some(reply) = self.fixture {
            return reply(path, body);
        }
        let program = match &self.program {
            Some(path) if path.is_absolute() => path.clone(),
            Some(_) => return Err(Error::LaunchFailed),
            None => environment::find_program("gh").ok_or(Error::MissingCli)?,
        };
        let mut cmd = environment::program_command(program);
        cmd.args(["api", "--hostname", "github.com", path])
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_PAGER", "cat")
            .env_remove("GH_DEBUG")
            .env_remove("GH_FORCE_TTY")
            .env("NO_COLOR", "1")
            .stdin(Stdio::null());
        let input = if let Some(body) = body {
            cmd.args(["--input", "-", "--method", "POST"]);
            body.to_string().into_bytes()
        } else {
            cmd.args(["--method", "GET", "-H", VERSION, "-H", accept]);
            vec![]
        };
        environment::own_group(&mut cmd);
        let result = process::run(
            cmd,
            &input,
            Some(&self.cancel),
            Some(Duration::from_secs(30)),
        )
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Error::MissingCli,
            std::io::ErrorKind::PermissionDenied => Error::PermissionDenied,
            _ => Error::LaunchFailed,
        })?;
        if self.cancel.is_requested() {
            return Err(Error::Cancelled);
        }
        if result.timed_out {
            return Err(Error::Offline);
        }
        if !result.output.status.success() {
            return Err(failure(&String::from_utf8_lossy(&result.output.stderr)));
        }
        Ok(result.output.stdout)
    }

    /// Look up a single public login. Prefer the GitHub no-reply address
    /// so adding a trailer never publishes the person's contact address.
    pub fn coauthor(&self, term: &str) -> Result<Page<(String, String)>, Error> {
        let login = term.trim().strip_prefix('@').ok_or(Error::Unavailable)?;
        if login.is_empty()
            || login.len() > 39
            || !login
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            return Err(Error::Unavailable);
        }
        let bytes=self.api("graphql",Some(json!({
            "query":"query($login:String!){viewer{login} user(login:$login){login name databaseId}}",
            "variables":{"login":login}
        })))?;
        let response: Value = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)?;
        if let Some(error) = response["errors"].get(0) {
            return Err(failure(&error.to_string()));
        }
        let data = &response["data"];
        let user = &data["user"];
        let canonical = string(&user["login"])?;
        if !login.eq_ignore_ascii_case(&canonical) {
            return Err(Error::InvalidResponse);
        }
        let id = user["databaseId"]
            .as_u64()
            .filter(|id| *id > 0)
            .ok_or(Error::Unavailable)?;
        let name = user["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| {
                !s.is_empty() && !s.contains(['<', '>']) && !s.chars().any(char::is_control)
            })
            .unwrap_or(&canonical);
        Ok(Page {
            items: vec![(
                name.to_owned(),
                format!("{id}+{canonical}@users.noreply.github.com"),
            )],
            next: None,
            account: string(&data["viewer"]["login"])?,
        })
    }

    /// Exact issue/PR number or a title in the selected repository. The caller
    /// supplies only the dedicated search field, never the commit draft.
    pub fn references(&self, term: &str) -> Result<Page<super::Reference>, Error> {
        let term = term.trim().trim_start_matches('#').trim();
        let fields = "__typename ... on Issue {number title repository{nameWithOwner}} ... on PullRequest {number title repository{nameWithOwner}}";
        let slug = format!("{}/{}", self.owner, self.name);
        let (query, variables, exact) = if !term.is_empty()
            && term.bytes().all(|b| b.is_ascii_digit())
        {
            let n = term
                .parse::<i32>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or(Error::Unavailable)?;
            (
                format!(
                    "query($owner:String!,$name:String!,$number:Int!){{viewer{{login}} repository(owner:$owner,name:$name){{issueOrPullRequest(number:$number){{{fields}}}}}}}"
                ),
                json!({"owner":self.owner,"name":self.name,"number":n}),
                true,
            )
        } else {
            let words = term
                .split(|c: char| !c.is_alphanumeric() && !matches!(c, '-' | '_'))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            if words.chars().count() > 120 || (!term.is_empty() && words.is_empty()) {
                return Err(Error::Unavailable);
            }
            let search = if words.is_empty() {
                format!("repo:{slug} sort:updated-desc")
            } else {
                format!("repo:{slug} in:title \"{words}\"")
            };
            (
                format!(
                    "query($q:String!){{viewer{{login}} search(type:ISSUE,query:$q,first:10){{nodes{{{fields}}}}}}}"
                ),
                json!({"q":search}),
                false,
            )
        };
        let bytes = self.api(
            "graphql",
            Some(json!({"query":query,"variables":variables})),
        )?;
        let data: Value = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)?;
        if let Some(error) = data["errors"].get(0) {
            return Err(failure(&error.to_string()));
        }
        let data = &data["data"];
        let account = string(&data["viewer"]["login"])?;
        let nodes = if exact {
            if !data["repository"].is_object() {
                return Err(Error::Access);
            }
            std::slice::from_ref(&data["repository"]["issueOrPullRequest"])
        } else {
            data["search"]["nodes"]
                .as_array()
                .ok_or(Error::InvalidResponse)?
                .as_slice()
        };
        let mut items = Vec::new();
        for node in nodes.iter().filter(|n| !n.is_null()) {
            let pull_request = match node["__typename"].as_str() {
                Some("Issue") => false,
                Some("PullRequest") => true,
                _ => continue,
            };
            if !string(&node["repository"]["nameWithOwner"])?.eq_ignore_ascii_case(&slug) {
                return Err(Error::SourceChanged);
            }
            items.push(super::Reference {
                number: number(node)?,
                title: string(&node["title"])?,
                pull_request,
            });
        }
        Ok(Page {
            items,
            next: None,
            account,
        })
    }

    fn viewer(&self) -> Result<String, Error> {
        let bytes = self.api(
            "graphql",
            Some(json!({"query":"query { viewer { login } }"})),
        )?;
        let data: Value = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)?;
        string(&data["data"]["viewer"]["login"])
    }

    fn pull_page(&self, after: Option<&str>, workspace: bool) -> Result<Response, Error> {
        let fields = "pullRequests(first:25,after:$after,states:[OPEN],orderBy:{field:UPDATED_AT,direction:DESC}){
            pageInfo{hasNextPage endCursor} nodes{number title author{login} headRefName headRefOid headRepository{nameWithOwner} baseRefName isDraft reviewDecision
            reviewRequests(first:100){nodes{requestedReviewer{... on User{login}}}}
            commits(last:1){nodes{commit{statusCheckRollup{state}}}}}
        }";
        let fields = if workspace {
            fields.replace("number title", "number title body")
        } else {
            fields.to_owned()
        };
        self.read(&fields, after, "", Value::Null)
    }

    fn read(
        &self,
        fields: &str,
        after: Option<&str>,
        args: &str,
        extra: Value,
    ) -> Result<Response, Error> {
        let query = format!(
            "query($owner:String!,$name:String!,$after:String{args}){{ viewer{{login}} repository(owner:$owner,name:$name){{{fields}}} }}"
        );
        let mut variables = json!({"owner":self.owner,"name":self.name,"after":after});
        if let Some(extra) = extra.as_object() {
            for (key, value) in extra {
                variables[key] = value.clone();
            }
        }
        let bytes = self
            .api(
                "graphql",
                Some(json!({"query":query,"variables":variables})),
            )
            .map_err(|e| self.identify(e))?;
        Response::parse(&bytes).map_err(|e| self.identify(e))
    }
}

struct Response {
    repo: Value,
    account: String,
}
impl Response {
    fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let mut data: Value = serde_json::from_slice(bytes).map_err(|_| Error::InvalidResponse)?;
        if let Some(error) = data["errors"].get(0) {
            return Err(failure(&error.to_string()));
        }
        let account = string(&data["data"]["viewer"]["login"])?;
        let repo = data["data"]["repository"].take();
        if !repo.is_object() {
            return Err(Error::Access);
        }
        Ok(Self { repo, account })
    }

    fn page<T>(
        &self,
        connection: &Value,
        parse: impl Fn(&Value) -> Result<T, Error>,
    ) -> Result<Page<T>, Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Info {
            has_next_page: bool,
            end_cursor: Option<String>,
        }
        let info: Info = serde_json::from_value(connection["pageInfo"].clone())
            .map_err(|_| Error::InvalidResponse)?;
        let next = if info.has_next_page {
            Some(
                info.end_cursor
                    .filter(|s| !s.is_empty())
                    .ok_or(Error::InvalidResponse)?,
            )
        } else {
            None
        };
        let nodes = connection["nodes"]
            .as_array()
            .ok_or(Error::InvalidResponse)?;
        let items = nodes.iter().map(parse).collect::<Result<_, _>>()?;
        Ok(Page {
            items,
            next,
            account: self.account.clone(),
        })
    }
}

fn string(v: &Value) -> Result<String, Error> {
    v.as_str().map(str::to_owned).ok_or(Error::InvalidResponse)
}
fn number(v: &Value) -> Result<u64, Error> {
    v["number"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or(Error::InvalidResponse)
}
fn login(v: &Value) -> String {
    v["author"]["login"]
        .as_str()
        .unwrap_or("Deleted user")
        .into()
}
fn names(v: &Value, path: &str) -> Vec<String> {
    v["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n.pointer(path)?.as_str().map(str::to_owned))
        .collect()
}

fn issue(v: &Value) -> Result<Issue, Error> {
    Ok(Issue {
        number: number(v)?,
        title: string(&v["title"])?,
        updated: string(&v["updatedAt"])?,
        labels: names(&v["labels"], "/name"),
        assignees: names(&v["assignees"], "/login"),
    })
}

fn change(v: &Value) -> Result<ChangeRequest, Error> {
    Ok(ChangeRequest {
        number: number(v)?,
        title: string(&v["title"])?,
        author: login(v),
        source: string(&v["headRefName"])?,
        head_repository: v
            .pointer("/headRepository/nameWithOwner")
            .and_then(Value::as_str)
            .map(str::to_owned),
        head_oid: v["headRefOid"].as_str().map(str::to_owned),
        target: string(&v["baseRefName"])?,
        draft: v["isDraft"].as_bool().ok_or(Error::InvalidResponse)?,
        review: v["reviewDecision"].as_str().map(str::to_owned),
        checks: v
            .pointer("/commits/nodes/0/commit/statusCheckRollup/state")
            .and_then(Value::as_str)
            .map(str::to_owned),
        requested: names(&v["reviewRequests"], "/requestedReviewer/login"),
    })
}

fn queue_entry(v: &Value) -> Result<QueueEntry, Error> {
    let pr = &v["pullRequest"];
    Ok(QueueEntry {
        number: number(pr)?,
        title: string(&pr["title"])?,
        branch: string(&pr["baseRefName"])?,
        position: v["position"].as_u64(),
        state: string(&v["state"])?,
    })
}

impl HostingProvider for GitHubProvider {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            changes: "Pull Requests",
            merge_queue: true,
        }
    }

    fn issues(&self, closed: bool, after: Option<&str>) -> Result<Page<Issue>, Error> {
        // Koneksi issues tidak mencampurkan pull request seperti REST Issues.
        let fields = "issues(first:25,after:$after,states:[$state],orderBy:{field:UPDATED_AT,direction:DESC}){
            pageInfo{hasNextPage endCursor} nodes{number title updatedAt labels(first:100){nodes{name}} assignees(first:100){nodes{login}}}
        }";
        let r = self.read(
            fields,
            after,
            ",$state:IssueState!",
            json!({"state":if closed{"CLOSED"}else{"OPEN"}}),
        )?;
        r.page(&r.repo["issues"], issue)
    }

    fn discussion(&self, number: u64, after: Option<&str>) -> Result<Discussion, Error> {
        let fields = "issueOrPullRequest(number:$number){
            ... on Issue {body comments(first:25,after:$after){pageInfo{hasNextPage endCursor} nodes{author{login} body}}}
            ... on PullRequest {body comments(first:25,after:$after){pageInfo{hasNextPage endCursor} nodes{author{login} body}}}
        }";
        let r = self.read(fields, after, ",$number:Int!", json!({"number":number}))?;
        let item = &r.repo["issueOrPullRequest"];
        Ok(Discussion {
            body: string(&item["body"])?,
            comments: r.page(&item["comments"], |v| {
                Ok(Comment {
                    author: login(v),
                    body: string(&v["body"])?,
                })
            })?,
        })
    }

    fn changes(&self, after: Option<&str>) -> Result<Page<ChangeRequest>, Error> {
        let r = self.pull_page(after, false)?;
        r.page(&r.repo["pullRequests"], change)
    }

    fn diff(&self, number: u64) -> Result<ChangeDiff, Error> {
        // REST diff tidak menyertakan viewer. Pastikan akun gh konsisten
        // sebelum dan sesudah membacanya.
        let account = self.viewer()?;
        let bytes = self
            .api(
                &format!("repos/{}/{}/pulls/{number}", self.owner, self.name),
                None,
            )
            .map_err(|e| self.identify(e))?;
        if self.viewer()? != account {
            return Err(Error::AccountChanged);
        }
        Ok(ChangeDiff {
            account,
            patch: String::from_utf8_lossy(&bytes).into_owned(),
        })
    }

    fn queue(&self, branch: Option<&str>, after: Option<&str>) -> Result<Page<QueueEntry>, Error> {
        let fields = "mergeQueue(branch:$branch){entries(first:25,after:$after){
            pageInfo{hasNextPage endCursor} nodes{position state pullRequest{number title baseRefName}}
        }}";
        let r = self.read(fields, after, ",$branch:String", json!({"branch":branch}))?;
        if r.repo["mergeQueue"].is_null() {
            return Err(Error::Unavailable);
        }
        r.page(&r.repo["mergeQueue"]["entries"], queue_entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(reply: Fixture) -> GitHubProvider {
        let remote = RemoteEntry {
            name: "upstream".into(),
            fetch: "git@github.com:org/project.git".into(),
            push: None,
        };
        let mut provider = GitHubProvider::new(&remote, Cancel::default()).unwrap();
        provider.fixture = Some(reply);
        provider
    }

    #[test]
    fn coauthors_use_verified_logins_and_no_reply_addresses() {
        let provider = fake(|_, body| {
            assert_eq!(body.unwrap()["variables"], json!({"login":"ada"}));
            Ok(json!({"data":{"viewer":{"login":"test"},"user":{"name":"Ada L.","login":"Ada","databaseId":42}}}).to_string().into_bytes())
        });
        let person = provider.coauthor("@ada").unwrap();
        assert_eq!(
            person.items,
            vec![(
                "Ada L.".to_owned(),
                "42+Ada@users.noreply.github.com".to_owned()
            )]
        );
        assert!(provider.coauthor("@ada/other").is_err());
        assert!(provider.coauthor("@ada\nRefs: #1").is_err());
    }

    #[test]
    fn searches_titles_and_numbers_only_in_selected_repository() {
        let provider = fake(|_, req| {
            let req = req.unwrap();
            let vars = &req["variables"];
            let mut item = json!({"__typename":"PullRequest","number":7,"title":"Test","repository":{"nameWithOwner":"Org/Project"}});
            let viewer = json!({"login":"viewer"});
            let data = if vars["number"] == 7 {
                json!({"viewer":viewer,"repository":{"issueOrPullRequest":item}})
            } else {
                let query = vars["q"].as_str().unwrap();
                assert!(query.starts_with("repo:org/project "));
                if query.contains("other") {
                    assert!(!query.contains("repo:other"));
                    item["repository"]["nameWithOwner"] = json!("other/repo");
                }
                item["__typename"] = json!("Issue");
                json!({"viewer":viewer,"search":{"nodes":[item]}})
            };
            Ok(json!({"data":data}).to_string().into_bytes())
        });
        assert!(provider.references("#7").unwrap().items[0].pull_request);
        assert!(!provider.references("#Test").unwrap().items[0].pull_request);
        assert_eq!(
            provider.references("repo:other/repo").unwrap_err(),
            Error::SourceChanged
        );
        assert_eq!(provider.references("#0").unwrap_err(), Error::Unavailable);
    }

    #[test]
    fn authorized_and_denied_repositories_and_empty_queue() {
        let provider = fake(|path, body| {
            assert_eq!(path, "graphql");
            let req = body.unwrap();
            let vars = &req["variables"];
            assert_eq!(vars["name"], "project");
            assert_eq!(vars["owner"], "org");
            let query = req["query"].as_str().unwrap();
            let connection = json!({"nodes":[],"pageInfo":{"hasNextPage":false}});
            let repo = if query.contains("issues(") {
                assert_eq!(vars["state"], "CLOSED");
                assert_eq!(vars["after"], "cursor");
                assert!(!query.contains("pullRequests("));
                json!({"issues":connection})
            } else {
                assert_eq!(vars["branch"], "release/foo");
                json!({"mergeQueue":{"entries":connection}})
            };
            Ok(
                json!({"data":{"viewer":{"login":"viewer"},"repository":repo}})
                    .to_string()
                    .into_bytes(),
            )
        });
        assert_eq!(
            provider.issues(true, Some("cursor")).unwrap().account,
            "viewer"
        );
        assert!(
            provider
                .queue(Some("release/foo"), None)
                .unwrap()
                .items
                .is_empty()
        );
        let denied = fake(|_, _| {
            Ok(br#"{"data":{"viewer":{"login":"viewer"},"repository":null}}"#.to_vec())
        });
        assert_eq!(
            denied.issues(false, None).unwrap_err(),
            Error::AccessAs("viewer".into())
        );
        let unavailable = fake(|_, _| {
            Ok(
                br#"{"data":{"viewer":{"login":"viewer"},"repository":{"mergeQueue":null}}}"#
                    .to_vec(),
            )
        });
        assert_eq!(
            unavailable.queue(None, None).unwrap_err(),
            Error::Unavailable
        );
    }

    #[test]
    fn changing_account_discards_a_rest_diff() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static CHANGED: AtomicBool = AtomicBool::new(false);
        let provider = fake(|path, _| {
            if path == "graphql" {
                let account = if CHANGED.load(Ordering::Relaxed) {
                    "other"
                } else {
                    "first"
                };
                return Ok(json!({"data":{"viewer":{"login":account}}})
                    .to_string()
                    .into_bytes());
            }
            assert_eq!(path, "repos/org/project/pulls/42");
            CHANGED.store(true, Ordering::Relaxed);
            Ok(b"private patch".to_vec())
        });
        assert!(matches!(provider.diff(42), Err(Error::AccountChanged)));
        provider.cancel.request();
        assert_eq!(provider.changes(None).unwrap_err(), Error::Cancelled);
    }

    #[test]
    fn pagination_requires_a_cursor_and_records_the_current_account() {
        let r=Response::parse(br#"{"data":{"viewer":{"login":"person"},"repository":{"issues":{"nodes":[{"number":42,"title":"Title","updatedAt":"now","labels":{"nodes":[{"name":"bug"}]},"assignees":{"nodes":[{"login":"person"}]}}],"pageInfo":{"hasNextPage":true,"endCursor":"next"}}}}}"#).unwrap();
        let page = r.page(&r.repo["issues"], issue).unwrap();
        assert_eq!(page.account, "person");
        assert_eq!(page.next.as_deref(), Some("next"));
        assert_eq!(page.items[0].labels, ["bug"]);
        assert_eq!(page.items[0].assignees, ["person"]);
        assert_eq!(
            r.page(&json!({"nodes":[],"pageInfo":{"hasNextPage":true}}), issue)
                .unwrap_err(),
            Error::InvalidResponse
        );
    }

    #[test]
    fn approval_and_checks_do_not_determine_queue_membership() {
        let item = json!({"number":4,"title":"Fix","isDraft":false,"headRefName":"work","headRepository":{"nameWithOwner":"fork/app"},"headRefOid":"abc","baseRefName":"main","reviewDecision":"APPROVED","commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"PENDING"}}}]},"reviewRequests":{"nodes":[{"requestedReviewer":{"login":"ada"}}]}});
        let pr = change(&item).unwrap();
        assert_eq!(pr.head_repository.as_deref(), Some("fork/app"));
        assert_eq!(pr.head_oid.as_deref(), Some("abc"));
        assert_eq!(pr.review.as_deref(), Some("APPROVED"));
        assert_eq!(pr.checks.as_deref(), Some("PENDING"));
        assert_eq!(pr.requested, ["ada"]);
        let r = Response {
            repo: Value::Null,
            account: "ada".into(),
        };
        let empty = json!({"nodes":[],"pageInfo":{"hasNextPage":false}});
        assert!(r.page(&empty, queue_entry).unwrap().items.is_empty());
        assert!(r.page(&Value::Null, queue_entry).is_err());
        let queued = json!({"pullRequest":item,"position":9,"state":"QUEUED"});
        assert_eq!(queue_entry(&queued).unwrap().position, Some(9));
    }

    #[test]
    fn errors_never_echo_credentials_or_return_partial_data() {
        let result = Response::parse(
            br#"{"errors":[{"type":"FORBIDDEN","message":"secret"}],"data":{"repository":{}}}"#,
        );
        assert!(matches!(result, Err(Error::Access)));
        for (text, expected) in [
            ("gh auth login", Error::Authentication),
            ("HTTP 403 rate limit exceeded", Error::RateLimit),
            ("dial tcp", Error::Offline),
        ] {
            let error = failure(&format!("{text} secret"));
            assert_eq!(error, expected);
            assert!(!error.to_string().contains("secret"));
        }
    }
}
