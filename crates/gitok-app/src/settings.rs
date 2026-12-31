//! Pilihan pengguna, disimpan di `settings.json` dan berlaku antar-sesi.

use crate::i18n::settings as messages;
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use gitok_core::{Agent, PullStrategy, git_tools::deployment::Destination};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::platform::programs::Kind;

mod format;
mod profiles;
mod templates;
pub(crate) use profiles::Profiles;
pub(crate) use templates::{CommitFormat, CommitTemplates, TemplateId};

const FILE: &str = "settings.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DeploymentState {
    Completed,
    Blocked,
    Unconfirmed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DeploymentRecord {
    pub revision: String,
    pub timestamp: String,
    pub state: DeploymentState,
}

pub(crate) type BranchSet = BTreeMap<PathBuf, String>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct CommitTemplate {
    pub format: CommitFormat,
    pub types: String,
    pub scopes: String,
    pub aliases: String,
    pub prefix: String,
    pub branch_pattern: String,
    pub custom: bool,
    pub multiple: bool,
}

impl Default for CommitTemplate {
    fn default() -> Self {
        Self {
            format: CommitFormat::Conventional,
            types: "feat, fix, docs, style, refactor, perf, test, build, ci, chore, revert".into(),
            scopes: String::new(),
            aliases: String::new(),
            prefix: "#".into(),
            branch_pattern: String::new(),
            custom: true,
            multiple: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DiffTool {
    Meld,
    KDiff3,
    VsCode,
    Custom(PathBuf),
}

/// Pilihan jeda Auto Fetch, dalam menit.
pub(crate) const AUTO_FETCH: [u64; 3] = [5, 15, 60];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Scheme {
    #[default]
    System,
    Light,
    Dark,
    Paper,
    Midnight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum FontSize {
    Small,
    #[default]
    Default,
    Large,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Appearance {
    pub(crate) theme: Scheme,
    pub(crate) font: FontSize,
}

#[derive(Clone, Copy)]
pub(crate) enum Panel {
    Sidebar,
    Files,
}

impl Panel {
    pub(crate) fn limits(self) -> (f32, f32) {
        match self {
            Self::Sidebar => (158., 380.),
            Self::Files => (160., 600.),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct MessageStyle {
    pub indonesian: bool,
    pub conventional: bool,
    pub instructions: String,
    programs: std::collections::BTreeMap<String, PathBuf>,
}

impl MessageStyle {
    pub fn program(&self, agent: Agent) -> Option<PathBuf> {
        self.programs
            .get(agent.id())
            .filter(|p| p.is_absolute())
            .cloned()
    }

    pub fn set_program(&mut self, agent: Agent, path: &str) -> Result<(), String> {
        if path.is_empty() {
            self.programs.remove(agent.id());
        } else {
            let path = Path::new(path);
            if !path.is_absolute() || !path.is_file() {
                return Err(messages::AGENT_PATH.into());
            }
            self.programs.insert(agent.id().into(), path.to_owned());
        }
        Ok(())
    }

    pub fn prompt(&self, changes: &str) -> String {
        let language = if self.indonesian {
            "Indonesian"
        } else {
            "English"
        };
        let style = if self.conventional {
            "Follow Conventional Commits."
        } else {
            "Use a plain subject."
        };
        format!(
            "Write in {language}. {style}\n{}\n\n{changes}",
            self.instructions.trim()
        )
    }

    pub fn local(&self, changes: &[gitok_core::Change], default: String) -> String {
        let mut message = if self.indonesian {
            if let [file] = changes {
                let verb = match file.kind {
                    gitok_core::ChangeKind::Added => "Tambah",
                    gitok_core::ChangeKind::Deleted => "Hapus",
                    gitok_core::ChangeKind::Renamed => "Ganti nama menjadi",
                    _ => "Perbarui",
                };
                format!("{verb} {}", file.path.display())
            } else {
                format!("Perbarui {} file", changes.len())
            }
        } else {
            default
        };
        if self.indonesian {
            message = message.replace(['\r', '\n'], " ");
        }
        if self.conventional {
            let kind = if changes.iter().all(|c| {
                c.path
                    .extension()
                    .is_some_and(|ext| ext == "md" || ext == "rst" || ext == "adoc")
            }) {
                "docs"
            } else if changes
                .iter()
                .all(|c| c.path.iter().any(|p| p == "tests" || p == "test"))
            {
                "test"
            } else {
                "chore"
            };
            format!("{kind}: {message}")
        } else {
            message
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Content {
    profiles: Profiles,
    git_tools: BTreeMap<PathBuf, BTreeMap<String, PathBuf>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    deployment_profiles: BTreeMap<PathBuf, Vec<Destination>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    deployment_results: BTreeMap<PathBuf, BTreeMap<String, DeploymentRecord>>,
    branch_sets: BTreeMap<String, BTreeMap<String, BranchSet>>,
    schema_version: u64,
    expected_identities: std::collections::BTreeMap<String, String>,
    github_cli: Option<PathBuf>,
    gitlab_cli: Option<PathBuf>,
    templates: std::collections::BTreeMap<PathBuf, CommitTemplates>,
    title_limits: std::collections::BTreeMap<PathBuf, usize>,
    issue_links:
        std::collections::BTreeMap<PathBuf, std::collections::BTreeMap<String, (String, u64)>>,
    #[serde(alias = "github_sources")]
    hosting_sources: std::collections::BTreeMap<PathBuf, (String, String)>,
    appearance: Appearance,
    sidebar_width: Option<f32>,
    files_width: Option<f32>,
    split_diff: bool,
    diff_theme: Scheme,
    reviews: Vec<Review>,
    changelists: Vec<Changelists>,
    pull_drafts: std::collections::BTreeMap<String, gitok_core::hosting::PullDraft>,
    /// [`Agent::id`]; `None` berarti tanpa AI.
    agent: Option<String>,
    messages: MessageStyle,
    /// Bila tidak, preferensi sistem yang berlaku.
    reduce_motion: bool,
    /// Dalam menit; `None` berarti dimatikan.
    auto_fetch: Option<u64>,
    /// Jangan buka proyek terakhir saat Gitok dijalankan.
    starts_empty: bool,
    /// Pengenal programnya. `None` berarti yang pertama ditemukan.
    terminal: Option<String>,
    editor: Option<String>,
    diff_tool: Option<DiffTool>,
    /// [`Pull`] sebagai teks; nilai lain berarti [`Pull::Git`].
    pull: Option<String>,
    /// Program git pilihan pengguna; `None` berarti yang pertama di PATH.
    git: Option<String>,
    /// Milik versi Gitok lain. Disimpan kembali apa adanya.
    #[serde(flatten)]
    others: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Changelists {
    pub repo: PathBuf,
    pub branch: String,
    pub lists: std::collections::BTreeMap<String, std::collections::BTreeSet<PathBuf>>,
}

impl Settings {
    pub(crate) fn pull_draft(&self, url: &str) -> gitok_core::hosting::PullDraft {
        self.content
            .pull_drafts
            .get(url)
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn save_pull_draft(
        &mut self,
        url: &str,
        draft: Option<gitok_core::hosting::PullDraft>,
    ) -> Result<(), String> {
        if self.content.pull_drafts.get(url) == draft.as_ref() {
            return Ok(());
        }
        let mut next = self.content.clone();
        if let Some(draft) = draft {
            next.pull_drafts.insert(url.into(), draft);
        } else {
            next.pull_drafts.remove(url);
        }
        self.save(next)
    }

    pub(crate) fn changelists(&self, repo: &Path, branch: &str) -> Changelists {
        self.content
            .changelists
            .iter()
            .find(|c| c.repo == repo && c.branch == branch)
            .cloned()
            .unwrap_or_else(|| Changelists {
                repo: repo.to_owned(),
                branch: branch.to_owned(),
                lists: Default::default(),
            })
    }

    pub(crate) fn save_changelists(&mut self, lists: Changelists) -> Result<(), String> {
        let mut next = self.content.clone();
        next.changelists
            .retain(|c| c.repo != lists.repo || c.branch != lists.branch);
        if !lists.lists.is_empty() {
            next.changelists.push(lists);
        }
        self.save(next)
    }
}

/// Penanda lokal tanpa isi patch. Urutan dari paling lama ditandai.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Review {
    pub repo: PathBuf,
    pub path: PathBuf,
    pub source: String,
    pub base: String,
    pub target: String,
    pub stamp: String,
    pub line: usize,
    pub original: bool,
}

impl Review {
    fn same_file(&self, other: &Self) -> bool {
        self.repo == other.repo && self.path == other.path && self.source == other.source
    }
    fn same_scope(&self, other: &Self) -> bool {
        self.same_file(other) && self.base == other.base && self.target == other.target
    }
}

pub(crate) enum ReviewState<'a> {
    Reviewed(&'a Review),
    Changed,
    DifferentScope,
    New,
}

impl Settings {
    pub(crate) fn review(&self, key: &Review) -> ReviewState<'_> {
        let mut state = ReviewState::New;
        for mark in self
            .content
            .reviews
            .iter()
            .rev()
            .filter(|mark| mark.same_file(key))
        {
            if mark.same_scope(key) {
                return if mark.stamp == key.stamp {
                    ReviewState::Reviewed(mark)
                } else {
                    ReviewState::Changed
                };
            }
            state = ReviewState::DifferentScope;
        }
        state
    }

    pub(crate) fn toggle_review(&mut self, key: Review) -> Result<(), String> {
        let mut content = self.content.clone();
        content.reviews.retain(|mark| !mark.same_scope(&key));
        if !matches!(self.review(&key), ReviewState::Reviewed(_)) {
            content.reviews.push(key);
            let excess = content.reviews.len().saturating_sub(1000);
            content.reviews.drain(..excess);
        }
        self.save(content)
    }
}

/// Cara pull menggabungkan commit remote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pull {
    /// Ikuti pengaturan git di repo itu.
    Git,
    Merge,
    Rebase,
    FastForward,
}

impl Pull {
    pub(crate) fn strategy(self) -> Option<PullStrategy> {
        match self {
            Self::Git => None,
            Self::Merge => Some(PullStrategy::Merge),
            Self::Rebase => Some(PullStrategy::Rebase),
            Self::FastForward => Some(PullStrategy::FastForward),
        }
    }
}

pub(crate) struct Settings {
    /// `None` bila tidak ada tempat untuk menyimpannya.
    folder: Option<PathBuf>,
    content: Content,
}

impl Settings {
    pub(crate) fn load(folder: Option<PathBuf>) -> (Self, Option<String>) {
        let (content, problem) = folder.as_deref().map(format::load).unwrap_or_default();
        (Self { folder, content }, problem)
    }

    pub(crate) fn destinations(&self, repo: &Path) -> &[Destination] {
        self.content
            .deployment_profiles
            .get(repo)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub(crate) fn deployment_result(
        &self,
        repo: &Path,
        dest: &Destination,
    ) -> Option<&DeploymentRecord> {
        self.content
            .deployment_results
            .get(repo)?
            .get(&dest.endpoint().ok()?)
    }

    pub(crate) fn record_deployment(
        &mut self,
        repo: &Path,
        dest: &Destination,
        revision: &str,
        state: DeploymentState,
    ) -> Result<(), String> {
        if !self.destinations(repo).contains(dest)
            || revision.len() != 40
            || !revision.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(crate::i18n::git_tools::DEPLOY_STALE.into());
        }
        let record = DeploymentRecord {
            revision: revision.to_owned(),
            timestamp: format!("{:.0}", jiff::Timestamp::now()),
            state,
        };
        let mut next = self.content.clone();
        next.deployment_results
            .entry(repo.to_owned())
            .or_default()
            .insert(dest.endpoint().map_err(|e| e.to_string())?, record);
        self.save(next)
    }

    pub(crate) fn save_destinations(
        &mut self,
        repo: &Path,
        expected: &[Destination],
        profiles: Vec<Destination>,
    ) -> Result<(), String> {
        use crate::i18n::git_tools as text;
        if !repo.is_absolute() || self.destinations(repo) != expected {
            return Err(text::STALE_PROFILES.into());
        }
        let mut names = std::collections::HashSet::new();
        if !profiles
            .iter()
            .all(|p| names.insert(p.name().to_lowercase()))
        {
            return Err(text::DUPLICATE_PROFILE.into());
        }
        let mut next = self.content.clone();
        if let Some(records) = next.deployment_results.get_mut(repo) {
            records.retain(|endpoint, _| {
                profiles
                    .iter()
                    .any(|dest| dest.endpoint().as_ref().ok() == Some(endpoint))
            });
            if records.is_empty() {
                next.deployment_results.remove(repo);
            }
        }
        if profiles.is_empty() {
            next.deployment_profiles.remove(repo);
        } else {
            next.deployment_profiles.insert(repo.into(), profiles);
        }
        self.save(next)
    }

    pub(crate) fn tool(&self, repo: &Path, name: &str) -> Option<&Path> {
        self.content
            .git_tools
            .get(repo)?
            .get(name)
            .map(PathBuf::as_path)
    }
    pub(crate) fn set_tool(
        &mut self,
        repo: &Path,
        name: &str,
        path: Option<&Path>,
    ) -> Result<(), String> {
        if !repo.is_absolute()
            || path.is_some_and(|p| !p.is_absolute())
            || !gitok_core::git_tools::KNOWN.contains(&name)
        {
            return Err(crate::i18n::git_tools::INVALID.into());
        }
        let mut next = self.content.clone();
        if let Some(path) = path {
            next.git_tools
                .entry(repo.into())
                .or_default()
                .insert(name.into(), path.into());
        } else if let Some(tools) = next.git_tools.get_mut(repo) {
            tools.remove(name);
            if tools.is_empty() {
                next.git_tools.remove(repo);
            }
        }
        self.save(next)
    }
    pub(crate) fn gitlab_cli(&self) -> Option<&Path> {
        self.content.gitlab_cli.as_deref()
    }
    pub(crate) fn set_gitlab_cli(&mut self, gitlab_cli: Option<PathBuf>) -> Result<(), String> {
        self.save(Content {
            gitlab_cli,
            ..self.content.clone()
        })
    }
    pub(crate) fn github_cli(&self) -> Option<&Path> {
        self.content.github_cli.as_deref()
    }
    pub(crate) fn set_github_cli(&mut self, github_cli: Option<PathBuf>) -> Result<(), String> {
        self.save(Content {
            github_cli,
            ..self.content.clone()
        })
    }
    pub(crate) fn branch_sets(&self, scope: &str) -> Option<&BTreeMap<String, BranchSet>> {
        self.content.branch_sets.get(scope)
    }

    pub(crate) fn save_branch_set(
        &mut self,
        scope: &str,
        name: &str,
        branches: BranchSet,
    ) -> Result<(), String> {
        use crate::i18n::workspace_branch as text;
        let name = name.trim();
        if name.is_empty()
            || name.chars().any(char::is_control)
            || branches.is_empty()
            || branches
                .iter()
                .any(|(path, branch)| !path.is_absolute() || branch.is_empty())
        {
            return Err(text::INVALID.into());
        }
        let mut next = self.content.clone();
        let sets = next.branch_sets.entry(scope.to_owned()).or_default();
        if sets.contains_key(name) {
            return Err(text::DUPLICATE.into());
        }
        sets.insert(name.to_owned(), branches);
        self.save(next)
    }

    pub(crate) fn remove_branch_set(&mut self, scope: &str, name: &str) -> Result<(), String> {
        let mut next = self.content.clone();
        if let Some(sets) = next.branch_sets.get_mut(scope) {
            sets.remove(name);
            if sets.is_empty() {
                next.branch_sets.remove(scope);
            }
        }
        self.save(next)
    }

    pub(crate) fn expected_identity(&self, scope: &str) -> Option<&str> {
        self.content
            .expected_identities
            .get(scope)
            .map(String::as_str)
    }

    pub(crate) fn set_expected_identity(
        &mut self,
        scope: String,
        identity: Option<String>,
    ) -> Result<(), String> {
        let mut next = self.content.clone();
        match identity {
            Some(value) => {
                next.expected_identities.insert(scope, value);
            }
            None => {
                next.expected_identities.remove(&scope);
            }
        }
        self.save(next)
    }

    pub(crate) fn title_limit(&self, repo: &Path) -> usize {
        self.content
            .title_limits
            .get(repo)
            .copied()
            .filter(|n| *n > 0)
            .unwrap_or(72)
    }

    pub(crate) fn commit_templates(&self, repo: &Path) -> CommitTemplates {
        self.content
            .templates
            .get(repo)
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn auto_template(&self, repo: &Path) -> Option<&CommitTemplate> {
        self.content
            .templates
            .get(repo)
            .filter(|templates| templates.use_for_auto_commit)
            .map(CommitTemplates::current)
    }

    pub(crate) fn save_guide(
        &mut self,
        repo: &Path,
        limit: usize,
        templates: &CommitTemplates,
    ) -> Result<(), String> {
        if self.title_limit(repo) == limit && self.commit_templates(repo) == *templates {
            return Ok(());
        }
        let mut next = self.content.clone();
        next.title_limits.insert(repo.to_owned(), limit);
        if templates == &CommitTemplates::default() {
            next.templates.remove(repo);
        } else {
            next.templates.insert(repo.to_owned(), templates.clone());
        }
        self.save(next)
    }

    pub(crate) fn linked_issue(&self, repo: &Path, branch: &str) -> Option<String> {
        let (slug, number) = self.content.issue_links.get(repo)?.get(branch)?;
        Some(gitok_core::hosting::Repository::issue_reference(
            slug, *number,
        ))
    }

    pub(crate) fn link_issue(
        &mut self,
        repo: &Path,
        branch: &str,
        slug: &str,
        number: u64,
    ) -> Result<(), String> {
        let mut next = self.content.clone();
        next.issue_links
            .entry(repo.to_owned())
            .or_default()
            .insert(branch.to_owned(), (slug.to_owned(), number));
        self.save(next)
    }
    pub(crate) fn move_issue_link(
        &mut self,
        repo: &Path,
        branch: &str,
        to: Option<&str>,
    ) -> Result<(), String> {
        let mut next = self.content.clone();
        let Some(map) = next.issue_links.get_mut(repo) else {
            return Ok(());
        };
        let Some(link) = map.remove(branch) else {
            return Ok(());
        };
        if let Some(to) = to {
            map.insert(to.to_owned(), link);
        }
        self.save(next)
    }

    pub(crate) fn github_source(&self, path: &Path) -> Option<&(String, String)> {
        self.hosting_source(path)
            .filter(|(_, key)| !key.starts_with("https://"))
    }

    pub(crate) fn hosting_source(&self, path: &Path) -> Option<&(String, String)> {
        self.content.hosting_sources.get(path)
    }

    pub(crate) fn set_hosting_source(
        &mut self,
        path: &Path,
        remote: &gitok_core::RemoteEntry,
    ) -> Result<(), String> {
        let source = remote
            .hosting_repository()
            .ok_or(messages::CHOOSE_HOSTING_SOURCE)?;
        let mut next = self.content.clone();
        next.hosting_sources
            .insert(path.to_owned(), (remote.name.clone(), source.key()));
        self.save(next)
    }

    pub(crate) fn appearance(&self) -> Appearance {
        self.content.appearance
    }

    pub(crate) fn set_appearance(&mut self, appearance: Appearance) -> Result<(), String> {
        self.save(Content {
            appearance,
            ..self.content.clone()
        })
    }

    pub(crate) fn diff_theme(&self) -> Scheme {
        self.content.diff_theme
    }

    pub(crate) fn set_diff_theme(&mut self, diff_theme: Scheme) -> Result<(), String> {
        self.save(Content {
            diff_theme,
            ..self.content.clone()
        })
    }

    pub(crate) fn split_diff(&self) -> bool {
        self.content.split_diff
    }

    pub(crate) fn set_split_diff(&mut self, split_diff: bool) -> Result<(), String> {
        self.save(Content {
            split_diff,
            ..self.content.clone()
        })
    }

    pub(crate) fn width(&self, panel: Panel) -> f32 {
        let width = match panel {
            Panel::Sidebar => self.content.sidebar_width.unwrap_or(210.),
            Panel::Files => self.content.files_width.unwrap_or(250.),
        };
        let (min, max) = panel.limits();
        width.clamp(min, max)
    }

    pub(crate) fn set_width(&mut self, panel: Panel, width: f32) -> Result<(), String> {
        let mut content = self.content.clone();
        match panel {
            Panel::Sidebar => content.sidebar_width = Some(width),
            Panel::Files => content.files_width = Some(width),
        }
        self.save(content)
    }

    /// Yang menulis pesan untuk Auto Commit; `None` berarti tanpa AI. Agent
    /// yang tidak dikenal versi ini juga dianggap tanpa AI.
    pub(crate) fn messages(&self) -> &MessageStyle {
        &self.content.messages
    }
    pub(crate) fn set_messages(&mut self, messages: MessageStyle) -> Result<(), String> {
        self.save(Content {
            messages,
            ..self.content.clone()
        })
    }

    pub(crate) fn agent(&self) -> Option<Agent> {
        let id = self.content.agent.as_deref()?;
        Agent::ALL.into_iter().find(|agent| agent.id() == id)
    }

    pub(crate) fn set_agent(&mut self, agent: Option<Agent>) -> Result<(), String> {
        self.save(Content {
            agent: agent.map(|agent| agent.id().into()),
            ..self.content.clone()
        })
    }

    /// Selalu kurangi gerak, apa pun preferensi sistem.
    pub(crate) fn reduces_motion(&self) -> bool {
        self.content.reduce_motion
    }

    pub(crate) fn set_reduce_motion(&mut self, reduce_motion: bool) -> Result<(), String> {
        self.save(Content {
            reduce_motion,
            ..self.content.clone()
        })
    }

    /// Jeda di antara dua Auto Fetch; `None` bila dimatikan. Jeda yang tidak
    /// dikenal versi ini juga dianggap dimatikan.
    pub(crate) fn auto_fetch(&self) -> Option<Duration> {
        let minutes = self.content.auto_fetch?;
        let is_known = AUTO_FETCH.contains(&minutes);
        is_known.then(|| Duration::from_secs(minutes * 60))
    }

    /// `minutes` adalah salah satu dari [`AUTO_FETCH`].
    pub(crate) fn set_auto_fetch(&mut self, minutes: Option<u64>) -> Result<(), String> {
        self.save(Content {
            auto_fetch: minutes,
            ..self.content.clone()
        })
    }

    /// Buka proyek terakhir saat Gitok dijalankan tanpa menyebut folder.
    pub(crate) fn reopens_last(&self) -> bool {
        !self.content.starts_empty
    }

    pub(crate) fn set_reopen_last(&mut self, reopens_last: bool) -> Result<(), String> {
        self.save(Content {
            starts_empty: !reopens_last,
            ..self.content.clone()
        })
    }

    pub(crate) fn diff_tool(&self) -> Option<&DiffTool> {
        self.content.diff_tool.as_ref()
    }

    pub(crate) fn set_diff_tool(&mut self, tool: Option<DiffTool>) -> Result<(), String> {
        self.save(Content {
            diff_tool: tool,
            ..self.content.clone()
        })
    }

    /// Pengenal terminal atau editor pilihan pengguna.
    pub(crate) fn program(&self, kind: Kind) -> Option<&str> {
        match kind {
            Kind::Terminal => self.content.terminal.as_deref(),
            Kind::Editor => self.content.editor.as_deref(),
        }
    }

    pub(crate) fn set_program(&mut self, kind: Kind, id: &str) -> Result<(), String> {
        let mut content = self.content.clone();
        match kind {
            Kind::Terminal => content.terminal = Some(id.to_owned()),
            Kind::Editor => content.editor = Some(id.to_owned()),
        }
        self.save(content)
    }

    /// Cara pull menggabungkan commit remote.
    pub(crate) fn pull(&self) -> Pull {
        match self.content.pull.as_deref() {
            Some("merge") => Pull::Merge,
            Some("rebase") => Pull::Rebase,
            Some("fastforward") => Pull::FastForward,
            _ => Pull::Git,
        }
    }

    pub(crate) fn set_pull(&mut self, pull: Pull) -> Result<(), String> {
        let pull = match pull {
            Pull::Git => None,
            Pull::Merge => Some("merge"),
            Pull::Rebase => Some("rebase"),
            Pull::FastForward => Some("fastforward"),
        };
        self.save(Content {
            pull: pull.map(str::to_owned),
            ..self.content.clone()
        })
    }

    /// Program git pilihan pengguna; `None` berarti `git` di PATH.
    pub(crate) fn git_program(&self) -> Option<PathBuf> {
        self.content
            .git
            .as_deref()
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    }

    pub(crate) fn set_git_program(&mut self, program: Option<&Path>) -> Result<(), String> {
        let git = program
            .map(|path| {
                path.to_str()
                    .filter(|_| path.is_absolute())
                    .map(str::to_owned)
                    .ok_or(messages::GIT_PATH)
            })
            .transpose()?;
        self.save(Content {
            git,
            ..self.content.clone()
        })
    }

    /// Yang gagal disimpan tidak berlaku, supaya tidak berubah lagi sendiri
    /// saat Gitok dibuka kembali.
    fn save(&mut self, mut content: Content) -> Result<(), String> {
        let saved = match &self.folder {
            Some(folder) => format::save(folder, &mut content),
            None => Err(io::Error::other(messages::UNKNOWN_FOLDER)),
        };
        saved.map_err(messages::save_choice)?;
        self.content = content;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::*;

    fn load(folder: &Path) -> (Settings, Option<String>) {
        Settings::load(Some(folder.to_owned()))
    }

    #[test]
    fn deployment_results_are_local_to_the_exact_destination_and_contain_no_command_output() {
        use gitok_core::git_tools::deployment::Transport;
        let folder = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let root = repo.path();
        let a = Destination::new("Stage", Transport::Sftp, "example.org", None, "/stage").unwrap();
        let b = Destination::new("Live", Transport::Sftp, "example.org", None, "/live").unwrap();
        let profiles = vec![a.clone(), b.clone()];
        let mut prefs = load(folder.path()).0;
        prefs
            .save_destinations(root, &[], profiles.clone())
            .unwrap();
        let id = "a".repeat(40);
        assert!(
            prefs
                .record_deployment(root, &a, "bad input", DeploymentState::Blocked)
                .is_err()
        );
        prefs
            .record_deployment(root, &a, &id, DeploymentState::Unconfirmed)
            .unwrap();
        let mut reopened = load(folder.path()).0;
        let record = reopened.deployment_result(root, &a).unwrap();
        assert_eq!(record.state, DeploymentState::Unconfirmed);
        assert_eq!(record.revision, id);
        assert_eq!(
            serde_json::to_value(record)
                .unwrap()
                .as_object()
                .unwrap()
                .len(),
            3
        );
        assert!(reopened.deployment_result(root, &b).is_none());
        assert!(
            reopened
                .deployment_result(&root.join("other"), &a)
                .is_none()
        );
        reopened
            .save_destinations(root, &profiles, vec![b])
            .unwrap();
        assert!(load(folder.path()).0.deployment_result(root, &a).is_none());
    }

    #[test]
    fn deployment_profiles_stay_local_and_do_not_activate_the_tool() {
        use gitok_core::git_tools::deployment::{Destination, Transport};
        let folder = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let root = repo.path();
        let child = root.join("submodule");
        let profiles = vec![
            Destination::new(
                "Staging",
                Transport::Sftp,
                "test.example.org",
                None,
                "/preview",
            )
            .unwrap(),
            Destination::new(
                "Production",
                Transport::Ftps,
                "live.example.org",
                None,
                "/site",
            )
            .unwrap(),
        ];
        let mut prefs = load(folder.path()).0;
        let duplicates = vec![profiles[0].clone(), profiles[0].clone()];
        assert!(prefs.save_destinations(root, &[], duplicates).is_err());
        prefs
            .save_destinations(root, &[], profiles.clone())
            .unwrap();
        assert!(prefs.save_destinations(root, &[], vec![]).is_err());
        let reopened = load(folder.path()).0;
        assert_eq!(
            reopened.content.deployment_profiles.get(root),
            Some(&profiles)
        );
        assert!(!reopened.content.deployment_profiles.contains_key(&child));
        assert_eq!(reopened.tool(root, "git-ftp"), None);
        prefs.save_destinations(root, &profiles, vec![]).unwrap();
        assert!(load(folder.path()).0.destinations(root).is_empty());
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    }

    #[test]
    fn tool_activation_is_local_and_independent_of_repository_files() {
        let folder = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let child = repo.path().join("submodule");
        let name = gitok_core::git_tools::ACTIONLINT;
        let program = folder.path().join("actionlint");
        fs::write(repo.path().join("settings.json"), b"team settings").unwrap();
        let mut prefs = load(folder.path()).0;
        assert_eq!(prefs.tool(repo.path(), name), None);
        prefs.set_tool(repo.path(), name, Some(&program)).unwrap();
        assert_eq!(prefs.tool(&child, name), None);
        prefs.set_tool(&child, name, Some(&program)).unwrap();
        fs::write(repo.path().join("gitok.jsonc"), b"{").unwrap();
        assert!(gitok_core::git_tools::recommendations(repo.path()).is_err());
        let mut reopened = load(folder.path()).0;
        assert_eq!(reopened.tool(repo.path(), name), Some(program.as_path()));
        reopened.set_tool(repo.path(), name, None).unwrap();
        let reopened = load(folder.path()).0;
        assert_eq!(reopened.tool(repo.path(), name), None);
        assert_eq!(reopened.tool(&child, name), Some(program.as_path()));
        assert_eq!(
            fs::read(repo.path().join("settings.json")).unwrap(),
            b"team settings"
        );
        assert!(!repo.path().join(".gitignore").exists());
    }

    #[test]
    fn pull_drafts_survive_reopening_and_are_scoped_to_the_comparison() {
        let folder = tempfile::TempDir::new().unwrap();
        let load = || Settings::load(Some(folder.path().to_owned())).0;
        let draft = gitok_core::hosting::PullDraft {
            title: "Unsent".into(),
            draft: true,
            ..Default::default()
        };
        load()
            .save_pull_draft("base...one", Some(draft.clone()))
            .unwrap();
        assert_eq!(load().pull_draft("base...one"), draft);
        assert_eq!(load().pull_draft("base...two"), Default::default());
        load().save_pull_draft("base...one", None).unwrap();
        assert_eq!(load().pull_draft("base...one"), Default::default());
    }

    #[test]
    fn branch_sets_are_scoped_and_never_overwrite_a_saved_task() {
        let folder = tempfile::TempDir::new().unwrap();
        let read = || load(folder.path()).0;
        let a = folder.path().join("frontend");
        let b = folder.path().join("backend");
        let branches = BranchSet::from([(a.clone(), "feat/login".into()), (b, "main".into())]);
        let mut settings = read();
        for name in ["", "   ", "a\nb"] {
            assert!(
                settings
                    .save_branch_set("work", name, branches.clone())
                    .is_err()
            );
        }
        assert!(
            settings
                .save_branch_set("work", "Login", BranchSet::new())
                .is_err()
        );
        settings
            .save_branch_set("work", " Login ", branches.clone())
            .unwrap();
        assert!(
            settings
                .save_branch_set("work", "Login", BranchSet::from([(a, "other".into())]))
                .is_err()
        );
        assert_eq!(read().branch_sets("work").unwrap()["Login"], branches);
        assert!(read().branch_sets("home").is_none());
        settings
            .save_branch_set("home", "Login", branches.clone())
            .unwrap();
        settings.remove_branch_set("work", "Login").unwrap();
        assert!(read().branch_sets("work").is_none());
        assert_eq!(read().branch_sets("home").unwrap()["Login"], branches);
    }

    #[test]
    fn expected_identities_are_scoped_and_can_be_cleared() {
        let temp = tempfile::tempdir().unwrap();
        let read = || load(temp.path()).0;
        let mut settings = read();
        let scope = "workspace:Work";
        settings
            .set_expected_identity(scope.into(), Some("Dev <test@example.invalid>".into()))
            .unwrap();
        assert_eq!(
            read().expected_identity(scope),
            Some("Dev <test@example.invalid>")
        );
        assert_eq!(read().expected_identity("workspace:Personal"), None);
        assert_eq!(read().expected_identity("project:Work"), None);
        settings.set_expected_identity(scope.into(), None).unwrap();
        assert_eq!(read().expected_identity(scope), None);
    }

    #[test]
    fn linked_issues_preserve_their_server_across_restarts() {
        let temp = tempfile::tempdir().unwrap();
        let load = || Settings::load(Some(temp.path().into())).0;
        let path = Path::new("work");
        let mut settings = load();
        settings.link_issue(path, "one", "org/app", 42).unwrap();
        settings
            .link_issue(path, "two", "https://git.example.org/org/app", 42)
            .unwrap();
        assert_eq!(
            load().linked_issue(path, "one").as_deref(),
            Some("org/app#42")
        );
        assert_eq!(
            load().linked_issue(path, "two").as_deref(),
            Some("https://git.example.org/org/app/-/issues/42")
        );
    }

    #[test]
    fn github_sources_from_previous_settings_remain_usable() {
        let content: Content =
            serde_json::from_str(r#"{"github_sources":{"work":["upstream","org/app"]}}"#).unwrap();
        assert_eq!(
            content.hosting_sources[Path::new("work")],
            ("upstream".into(), "org/app".into())
        );
    }

    #[test]
    fn hosting_source_is_local_to_one_repo_and_does_not_store_credentials() {
        let temp = tempfile::tempdir().unwrap();
        let load = || Settings::load(Some(temp.path().into())).0;
        let mut settings = load();
        let path = Path::new("work");
        let remote = |name: &str, url: &str| gitok_core::RemoteEntry {
            name: name.into(),
            fetch: url.into(),
            push: None,
        };
        settings
            .set_hosting_source(
                path,
                &remote("origin", "https://secret@github.com/user/fork.git"),
            )
            .unwrap();
        assert_eq!(load().github_source(path).unwrap().1, "user/fork");
        assert!(
            !std::fs::read_to_string(temp.path().join(FILE))
                .unwrap()
                .contains("secret")
        );
        settings
            .set_hosting_source(path, &remote("upstream", "git@github.com:org/app.git"))
            .unwrap();
        assert_eq!(load().github_source(path).unwrap().1, "org/app");
        assert!(load().github_source(Path::new("personal")).is_none());
        settings
            .set_hosting_source(
                path,
                &remote("upstream", "https://secret@git.example.org/org/app.git"),
            )
            .unwrap();
        assert!(load().github_source(path).is_none());
        assert_eq!(
            load().hosting_source(path).unwrap().1,
            "https://git.example.org/org/app"
        );
        assert!(
            !std::fs::read_to_string(temp.path().join(FILE))
                .unwrap()
                .contains("secret")
        );
    }

    #[test]
    fn review_scope_position_and_independent_file_changes_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let (mut settings, _) = load(dir.path());
        let key = |i| Review {
            repo: "repo".into(),
            path: format!("{i}.rs").into(),
            source: "changes".into(),
            base: "initial".into(),
            target: String::new(),
            stamp: "before".into(),
            line: 45,
            original: false,
        };
        for i in 0..20 {
            settings.toggle_review(key(i)).unwrap();
        }
        let (mut settings, error) = load(dir.path());
        assert!(error.is_none());
        for i in 0..20 {
            let mut file = key(i);
            if i == 7 {
                file.stamp = "edited".into();
                assert!(matches!(settings.review(&file), ReviewState::Changed));
                settings.toggle_review(file.clone()).unwrap();
            }
            assert!(matches!(settings.review(&file),ReviewState::Reviewed(mark) if mark.line==45));
        }
        let mut another = key(3);
        another.base = "another".into();
        assert!(matches!(
            settings.review(&another),
            ReviewState::DifferentScope
        ));
        settings.toggle_review(another.clone()).unwrap();
        settings.toggle_review(another).unwrap();
        assert!(matches!(settings.review(&key(3)), ReviewState::Reviewed(_)));
    }

    #[test]
    fn agent_paths_are_separate_and_instructions_precede_the_diff() {
        let temp = tempfile::TempDir::new().unwrap();
        let path = std::env::current_exe().unwrap();
        let mut style = MessageStyle {
            conventional: true,
            indonesian: true,
            instructions: "Keep the scope".into(),
            ..Default::default()
        };
        assert!(style.set_program(Agent::Claude, "relative").is_err());
        style
            .set_program(Agent::Claude, path.to_str().unwrap())
            .unwrap();
        load(temp.path()).0.set_messages(style.clone()).unwrap();
        let saved = load(temp.path()).0;
        assert_eq!(saved.messages(), &style);
        assert_eq!(style.program(Agent::Claude), Some(path));
        assert_eq!(style.program(Agent::Hermes), None);
        let prompt = style.prompt("diff");
        assert!(
            prompt.contains("Indonesian")
                && prompt.contains("Conventional Commits")
                && prompt.ends_with("Keep the scope\n\ndiff")
        );
        style.set_program(Agent::Claude, "").unwrap();
        assert!(style.program(Agent::Claude).is_none());
    }

    #[test]
    fn appearance_and_panel_widths_survive_restart_and_respect_limits() {
        let temp = tempfile::TempDir::new().unwrap();
        let (mut settings, _) = load(temp.path());
        assert_eq!(settings.appearance(), Appearance::default());
        assert!(!settings.split_diff());
        assert_eq!(settings.diff_theme(), Scheme::System);
        assert_eq!(settings.width(Panel::Sidebar), 210.);
        assert_eq!(settings.width(Panel::Files), 250.);
        let appearance = Appearance {
            theme: Scheme::Dark,
            font: FontSize::Large,
        };
        settings.set_appearance(appearance).unwrap();
        settings.set_split_diff(true).unwrap();
        settings.set_diff_theme(Scheme::Paper).unwrap();
        settings.set_width(Panel::Sidebar, 254.5).unwrap();
        settings.set_width(Panel::Files, 314.).unwrap();
        let (mut saved, problem) = load(temp.path());
        assert_eq!(problem, None);
        assert_eq!(saved.appearance(), appearance);
        assert!(saved.split_diff());
        assert_eq!(saved.diff_theme(), Scheme::Paper);
        assert_eq!(saved.width(Panel::Sidebar), 254.5);
        assert_eq!(saved.width(Panel::Files), 314.);
        saved.set_width(Panel::Sidebar, -1.).unwrap();
        saved.set_width(Panel::Files, 12345.).unwrap();
        let (saved, _) = load(temp.path());
        assert_eq!(saved.width(Panel::Sidebar), 158.);
        assert_eq!(saved.width(Panel::Files), 600.);
    }

    #[test]
    fn the_choice_is_still_there_next_time() {
        let temp = tempfile::TempDir::new().unwrap();
        let folder = temp.path().join("not created yet");
        let (mut settings, problem) = load(&folder);
        assert_eq!((settings.agent(), problem), (None, None));
        for agent in Agent::ALL.map(Some).into_iter().chain([None]) {
            settings.set_agent(agent).unwrap();
            assert_eq!(settings.agent(), agent);
            assert_eq!(load(&folder).0.agent(), agent);
        }
        settings.set_agent(Some(Agent::Claude)).unwrap();
        for reduce in [true, false] {
            settings.set_reduce_motion(reduce).unwrap();
            let saved = load(&folder).0;
            assert_eq!(saved.reduces_motion(), reduce);
            assert_eq!(
                saved.agent(),
                Some(Agent::Claude),
                "should remain unchanged"
            );
        }
        assert!(settings.reopens_last(), "default");
        for reopens_last in [false, true] {
            settings.set_reopen_last(reopens_last).unwrap();
            assert_eq!(load(&folder).0.reopens_last(), reopens_last);
        }
        assert_eq!(settings.diff_tool(), None);
        for tool in [
            Some(DiffTool::VsCode),
            Some(DiffTool::Custom(folder.join("my tool"))),
            None,
        ] {
            settings.set_diff_tool(tool.clone()).unwrap();
            assert_eq!(load(&folder).0.diff_tool(), tool.as_ref());
        }
        for (kind, id) in [(Kind::Terminal, "kitty"), (Kind::Editor, "zed")] {
            assert_eq!(settings.program(kind), None);
            settings.set_program(kind, id).unwrap();
        }
        let saved = load(&folder).0;
        assert_eq!(saved.program(Kind::Terminal), Some("kitty"));
        assert_eq!(saved.program(Kind::Editor), Some("zed"));
        assert_eq!(
            settings.auto_fetch(),
            None,
            "must not turn on automatically"
        );
        for minutes in AUTO_FETCH.map(Some).into_iter().chain([None]) {
            settings.set_auto_fetch(minutes).unwrap();
            let expected = minutes.map(|minutes| Duration::from_secs(minutes * 60));
            assert_eq!(load(&folder).0.auto_fetch(), expected);
        }
        assert_eq!(settings.pull(), Pull::Git, "default");
        for pull in [Pull::Merge, Pull::Rebase, Pull::FastForward, Pull::Git] {
            settings.set_pull(pull).unwrap();
            assert_eq!(load(&folder).0.pull(), pull);
        }
        let custom = folder.join("git bin").join("git");
        settings.set_git_program(Some(&custom)).unwrap();
        assert!(settings.set_git_program(Some(Path::new("./git"))).is_err());
        assert_eq!(load(&folder).0.git_program(), Some(custom));
        settings.set_git_program(None).unwrap();
        assert_eq!(load(&folder).0.git_program(), None);
        // Tidak ada file sementara yang tertinggal.
        let mut files = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        files.sort();
        assert_eq!(files, [FILE, "settings.json.bak"]);
    }

    #[test]
    fn unusable_settings_mean_no_ai_and_are_explained() {
        let temp = tempfile::TempDir::new().unwrap();
        let file = temp.path().join(FILE);
        for broken in ["", "{", "3", r#"{"agent": 3}"#] {
            fs::write(&file, broken).unwrap();
            let (settings, problem) = load(temp.path());
            assert_eq!(settings.agent(), None, "{broken}");
            assert!(problem.unwrap().contains("could not be read"), "{broken}");
            assert_eq!(fs::read_to_string(&file).unwrap(), broken);
        }
        fs::write(&file, r#"{"agent": "future"}"#).unwrap();
        let (settings, problem) = load(temp.path());
        assert_eq!((settings.agent(), problem), (None, None));
        // Nol berarti tanpa jeda sama sekali.
        for unknown in [0, 7, u64::MAX] {
            fs::write(&file, format!(r#"{{"auto_fetch": {unknown}}}"#)).unwrap();
            let (settings, problem) = load(temp.path());
            assert_eq!((settings.auto_fetch(), problem), (None, None));
        }
    }

    #[test]
    fn settings_from_another_version_are_kept() {
        let temp = tempfile::TempDir::new().unwrap();
        let file = temp.path().join(FILE);
        fs::write(&file, r#"{"theme": {"name": "dark"}, "agent": "claude"}"#).unwrap();
        load(temp.path()).0.set_agent(Some(Agent::Hermes)).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        let saved: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(saved["theme"]["name"], "dark");
        assert_eq!(saved["agent"], "hermes");
    }

    #[test]
    fn a_choice_that_was_not_saved_does_not_apply() {
        let temp = tempfile::TempDir::new().unwrap();
        let blocked = temp.path().join("file");
        fs::write(&blocked, "").unwrap();
        for folder in [None, Some(blocked.join("inside a file"))] {
            let (mut settings, _) = Settings::load(folder);
            let reason = settings.set_agent(Some(Agent::Claude)).unwrap_err();
            assert!(reason.contains("could not be saved"), "{reason}");
            assert_eq!(settings.agent(), None);
        }
    }
}
