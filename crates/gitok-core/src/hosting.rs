//! Pembacaan layanan hosting. Satu provider terikat pada satu repo.
//! Panggil dari thread latar, satu halaman per permintaan.
mod cli;
mod github;
mod gitlab;
mod repository;
pub use github::{
    ActionJob, ActionRun, FailedStep, GitHubProvider, PublishedPull, PullDraft, PullGroup,
    PullPreview, WorkspacePull,
};
pub use gitlab::GitLabProvider;
pub use repository::Repository;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    MissingCli,
    PermissionDenied,
    LaunchFailed,
    AccountChanged,
    SourceChanged,
    AccessAs(String),
    Authentication,
    Access,
    RateLimit,
    Offline,
    Unavailable,
    InvalidResponse,
    Cancelled,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::MissingCli => "GitHub CLI not found. Install gh or choose its location.",
            Self::PermissionDenied=>"GitHub CLI cannot run. Check the executable permissions.",
            Self::LaunchFailed=>"GitHub CLI could not start. Check the selected executable.",
            Self::AccountChanged=>"GitHub account changed. Refresh to reload.",
            Self::SourceChanged=>"Repository changed. Reopen the source in Remotes.",
            Self::AccessAs(account)=>return write!(f,"@{account} cannot read this repository. Verify the source and repository permissions."),
            Self::Authentication => {
                "Sign in to GitHub CLI in a terminal, then check again."
            }
            Self::Access => {
                "Repository not found or access denied. Check the selected source and account."
            }
            Self::RateLimit => "GitHub API rate limit reached. Try again later.",
            Self::Offline => "Cannot reach GitHub. Check your connection and refresh.",
            Self::Unavailable => "This data is unavailable for the selected repository or branch.",
            Self::InvalidResponse => "Unexpected response from GitHub. Refresh to try again.",
            Self::Cancelled => "Loading cancelled.",
        })
    }
}
impl std::error::Error for Error {}

#[derive(Debug)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next: Option<String>,
    pub account: String,
}

impl<T> Page<T> {
    fn from_connection(
        v: &serde_json::Value,
        account: String,
        parse: impl Fn(&serde_json::Value) -> Result<T, Error>,
    ) -> Result<Self, Error> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Info {
            has_next_page: bool,
            end_cursor: Option<String>,
        }
        let info: Info =
            serde_json::from_value(v["pageInfo"].clone()).map_err(|_| Error::InvalidResponse)?;
        let next = if info.has_next_page {
            Some(
                info.end_cursor
                    .filter(|s| !s.is_empty())
                    .ok_or(Error::InvalidResponse)?,
            )
        } else {
            None
        };
        let items = v["nodes"]
            .as_array()
            .ok_or(Error::InvalidResponse)?
            .iter()
            .map(parse)
            .collect::<Result<_, _>>()?;
        Ok(Page {
            items,
            account,
            next,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
    pub updated: String,
}

#[derive(Clone, Debug)]
pub struct ChangeRequest {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub source: String,
    pub head_repository: Option<String>,
    pub head_oid: Option<String>,
    pub target: String,
    pub draft: bool,
    pub review: Option<String>,
    pub checks: Option<String>,
    pub requested: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Reference {
    pub number: u64,
    pub title: String,
    pub pull_request: bool,
}

#[derive(Clone, Debug)]
pub struct QueueEntry {
    pub number: u64,
    pub title: String,
    pub branch: String,
    pub position: Option<u64>,
    pub state: String,
}

#[derive(Clone, Debug)]
pub struct Comment {
    pub author: String,
    pub body: String,
}

pub struct ChangeDiff {
    pub account: String,
    pub patch: String,
}

pub struct Discussion {
    pub body: String,
    pub comments: Page<Comment>,
}

pub struct Capabilities {
    pub changes: &'static str,
    pub merge_queue: bool,
}

pub trait HostingProvider: Send + Sync {
    fn capabilities(&self) -> Capabilities;
    fn issues(&self, closed: bool, after: Option<&str>) -> Result<Page<Issue>, Error>;
    fn discussion(&self, number: u64, after: Option<&str>) -> Result<Discussion, Error>;
    /// GitLab assigns issue and merge request numbers independently.
    fn change_discussion(&self, number: u64, after: Option<&str>) -> Result<Discussion, Error> {
        self.discussion(number, after)
    }
    fn changes(&self, after: Option<&str>) -> Result<Page<ChangeRequest>, Error>;
    fn diff(&self, number: u64) -> Result<ChangeDiff, Error>;
    fn queue(&self, branch: Option<&str>, after: Option<&str>) -> Result<Page<QueueEntry>, Error>;
}
