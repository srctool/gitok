//! Reads and writes are separate. Recheck both revisions and the viewer before
//! sending the approved text. Never replay a POST when a later operation fails.
use super::*;
use crate::PullRequestLink;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct PullDraft {
    pub title: String,
    pub body: String,
    pub reviewers: String,
    pub labels: String,
    pub draft: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Revision {
    account: String,
    base: String,
    head: String,
}

#[derive(Clone, Debug)]
pub struct PullPreview {
    provider_base: String,
    source: String,
    branch: String,
    destination: String,
    revision: Revision,
    patch: String,
    draft: PullDraft,
}

#[derive(Clone, Debug)]
pub struct PublishedPull {
    pub url: String,
    pub reviewers_failed: bool,
    pub labels_failed: bool,
}

fn items(s: &str) -> Vec<&str> {
    let mut result = Vec::new();
    for value in s.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if !result
            .iter()
            .any(|item: &&str| item.eq_ignore_ascii_case(value))
        {
            result.push(value);
        }
    }
    result
}

impl PullDraft {
    pub fn closing_references(&self) -> Vec<String> {
        static CLOSING: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(r"(?i)\b(?:close[sd]?|fix(?:es|ed)?|resolve[sd]?)[:\s]+((?:[\w.-]+/[\w.-]+)?#\d+)\b").unwrap()
        });
        let mut refs = Vec::new();
        for capture in CLOSING.captures_iter(&self.body) {
            if !refs
                .iter()
                .any(|v: &String| v.eq_ignore_ascii_case(&capture[1]))
            {
                refs.push(capture[1].to_owned());
            }
        }
        refs
    }
}

impl PullPreview {
    pub fn patch(&self) -> &str {
        &self.patch
    }
    pub fn account(&self) -> &str {
        &self.revision.account
    }
    pub fn draft(&self) -> &PullDraft {
        &self.draft
    }
    pub fn base_oid(&self) -> &str {
        &self.revision.base
    }
    pub fn head_oid(&self) -> &str {
        &self.revision.head
    }
}

impl GitHubProvider {
    pub fn for_pull(link: &PullRequestLink, program: Option<&Path>) -> Result<Self, Error> {
        let (base, _) = link.to.split_once(':').ok_or(Error::InvalidResponse)?;
        let remote = RemoteEntry {
            name: "base".into(),
            fetch: format!("https://github.com/{base}.git"),
            push: None,
        };
        Self::new(&remote, Cancel::default())
            .map(|p| p.with_program(program))
            .ok_or(Error::SourceChanged)
    }

    fn pull_revision(
        &self,
        source: &str,
        branch: &str,
        destination: &str,
    ) -> Result<Revision, Error> {
        let (owner, name) = source.split_once('/').ok_or(Error::SourceChanged)?;
        let query = "query($owner:String!,$name:String!,$fromOwner:String!,$fromName:String!,$base:String!,$head:String!){viewer{login} base:repository(owner:$owner,name:$name){nameWithOwner ref(qualifiedName:$base){target{oid}}} head:repository(owner:$fromOwner,name:$fromName){nameWithOwner ref(qualifiedName:$head){target{oid}}}}";
        let variables = json!({"owner":self.owner,"name":self.name,"fromOwner":owner,"fromName":name,"base":format!("refs/heads/{destination}"),"head":format!("refs/heads/{branch}")});
        let bytes = self.api(
            "graphql",
            Some(json!({"query":query,"variables":variables})),
        )?;
        let root: Value = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)?;
        if let Some(e) = root["errors"].get(0) {
            return Err(failure(&e.to_string()));
        }
        let data = &root["data"];
        let oid = |key: &str, slug: &str| -> Result<String, Error> {
            let repo = &data[key];
            if !string(&repo["nameWithOwner"])?.eq_ignore_ascii_case(slug) {
                return Err(Error::SourceChanged);
            }
            let id = string(&repo["ref"]["target"]["oid"])?;
            if !matches!(id.len(), 40 | 64) || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
                return Err(Error::InvalidResponse);
            }
            Ok(id)
        };
        Ok(Revision {
            account: string(&data["viewer"]["login"])?,
            base: oid("base", &format!("{}/{}", self.owner, self.name))?,
            head: oid("head", source)?,
        })
    }

    pub fn preview_pull(
        &self,
        link: &PullRequestLink,
        expected: &str,
        draft: PullDraft,
    ) -> Result<PullPreview, Error> {
        let (base, destination) = link.to.split_once(':').ok_or(Error::SourceChanged)?;
        let (source, branch) = link.from.split_once(':').ok_or(Error::SourceChanged)?;
        if !base.eq_ignore_ascii_case(&format!("{}/{}", self.owner, self.name))
            || draft.title.trim().is_empty()
        {
            return Err(Error::SourceChanged);
        }
        let revision = self.pull_revision(source, branch, destination)?;
        if revision.head != expected || revision.base == revision.head {
            return Err(Error::SourceChanged);
        }
        let path = format!("repos/{base}/compare/{}...{}", revision.base, revision.head);
        let bytes = self.api(&path, None)?;
        if bytes.is_empty() || bytes.len() > 2_000_000 || !bytes.starts_with(b"diff --git ") {
            return Err(Error::Unavailable);
        }
        Ok(PullPreview {
            provider_base: base.into(),
            source: source.into(),
            branch: branch.into(),
            destination: destination.into(),
            revision,
            patch: String::from_utf8_lossy(&bytes).into_owned(),
            draft,
        })
    }

    pub fn publish_pull(&self, preview: &PullPreview) -> Result<PublishedPull, Error> {
        let base = &preview.provider_base;
        if !base.eq_ignore_ascii_case(&format!("{}/{}", self.owner, self.name)) {
            return Err(Error::SourceChanged);
        }
        let now = self.pull_revision(&preview.source, &preview.branch, &preview.destination)?;
        if now.account != preview.revision.account {
            return Err(Error::AccountChanged);
        }
        if now != preview.revision {
            return Err(Error::SourceChanged);
        }
        let (owner, project) = preview.source.split_once('/').ok_or(Error::SourceChanged)?;
        let draft = &preview.draft;
        let mut body = json!({"title":draft.title,"body":draft.body,"base":preview.destination,"head":preview.branch,"draft":draft.draft,"maintainer_can_modify":false});
        if !base.eq_ignore_ascii_case(&preview.source) {
            body["head"] = json!(format!("{owner}:{}", preview.branch));
            body["head_repo"] = json!(project);
        }
        let result = self.api(&format!("repos/{base}/pulls"), Some(body))?;
        let response: Value =
            serde_json::from_slice(&result).map_err(|_| Error::InvalidResponse)?;
        let n = number(&response)?;
        let url = format!("https://github.com/{base}/pull/{n}");
        if n == 0 || !string(&response["html_url"])?.eq_ignore_ascii_case(&url) {
            return Err(Error::InvalidResponse);
        }
        let reviewers = items(&draft.reviewers);
        let labels = items(&draft.labels);
        let reviewers_failed = !reviewers.is_empty()
            && self
                .api(
                    &format!("repos/{base}/pulls/{n}/requested_reviewers"),
                    Some(json!({"reviewers":reviewers})),
                )
                .is_err();
        let labels_failed = !labels.is_empty()
            && self
                .api(
                    &format!("repos/{base}/issues/{n}/labels"),
                    Some(json!({"labels":labels})),
                )
                .is_err();
        Ok(PublishedPull {
            url,
            reviewers_failed,
            labels_failed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link() -> PullRequestLink {
        PullRequestLink {
            from: "ada/app:topic".into(),
            to: "team/app:main".into(),
            url: "https://github.com/team/app/compare/main...ada:topic".into(),
        }
    }
    fn draft() -> PullDraft {
        PullDraft {
            title: "Reviewed title".into(),
            body: "Fixes #1, closes org/other#2. Resolves #1".into(),
            reviewers: "sam, Sam".into(),
            labels: "bug, needs review".into(),
            draft: true,
        }
    }
    fn revision(user: &str, base: &str) -> Vec<u8> {
        json!({"data":{"viewer":{"login":user},"base":{"nameWithOwner":"team/app","ref":{"target":{"oid":base.repeat(40)}}},"head":{"nameWithOwner":"ada/app","ref":{"target":{"oid":"b".repeat(40)}}}}}).to_string().into_bytes()
    }
    fn preview() -> PullPreview {
        let mut provider = GitHubProvider::for_pull(&link(), None).unwrap();
        provider.fixture = Some(|path, body| {
            if path == "graphql" {
                let request = body.unwrap();
                assert_eq!(request["variables"]["head"], "refs/heads/topic");
                assert!(!request.to_string().contains("Reviewed title"));
                return Ok(revision("me", "a"));
            }
            assert!(body.is_none());
            assert_eq!(
                path,
                format!(
                    "repos/team/app/compare/{}...{}",
                    "a".repeat(40),
                    "b".repeat(40)
                )
            );
            Ok(b"diff --git a/file b/file".to_vec())
        });
        provider
            .preview_pull(&link(), &"b".repeat(40), draft())
            .unwrap()
    }
    #[test]
    fn a_pull_preview_only_reads_and_rejects_changed_accounts_or_commits() {
        let preview = preview();
        assert_eq!(preview.draft().closing_references(), ["#1", "org/other#2"]);
        let mut provider = GitHubProvider::for_pull(&link(), None).unwrap();
        provider.fixture = Some(|path, _| {
            assert_eq!(path, "graphql");
            Ok(revision("other", "a"))
        });
        assert!(matches!(
            provider.publish_pull(&preview),
            Err(Error::AccountChanged)
        ));
        provider.fixture = Some(|path, _| {
            assert_eq!(path, "graphql");
            Ok(revision("me", "c"))
        });
        assert!(matches!(
            provider.publish_pull(&preview),
            Err(Error::SourceChanged)
        ));
    }
    #[test]
    fn a_created_pull_is_never_retried_after_partial_failure() {
        let mut provider = GitHubProvider::for_pull(&link(), None).unwrap();
        provider.fixture = Some(|path, body| {
            let body = body.unwrap();
            match path {
                "graphql" => Ok(revision("me", "a")),
                "repos/team/app/pulls" => {
                    assert_eq!(body["head"], "ada:topic");
                    assert_eq!(body["draft"], true);
                    assert_eq!(body["body"], draft().body);
                    assert_eq!(body["base"], "main");
                    Ok(br#"{"number":5,"html_url":"https://github.com/team/app/pull/5"}"#.to_vec())
                }
                "repos/team/app/pulls/5/requested_reviewers" => {
                    assert_eq!(body["reviewers"], json!(["sam"]));
                    Err(Error::Access)
                }
                "repos/team/app/issues/5/labels" => {
                    assert_eq!(body["labels"], json!(["bug", "needs review"]));
                    Ok(vec![])
                }
                _ => panic!("unexpected call"),
            }
        });
        let result = provider.publish_pull(&preview()).unwrap();
        assert!(result.reviewers_failed && !result.labels_failed);
        assert_eq!(result.url, "https://github.com/team/app/pull/5");
    }
}
