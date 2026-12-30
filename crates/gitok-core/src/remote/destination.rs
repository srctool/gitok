//! Resolusi lokal. Jangan menghubungi server atau menyimpan URL mentah di antrean.
use crate::{
    git::{self, GitError},
    redact_diagnostic,
};
use std::{
    hash::{BuildHasher, RandomState},
    path::Path,
    sync::LazyLock,
};

static STATE: LazyLock<RandomState> = LazyLock::new(RandomState::new);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PushConfig {
    fingerprint: u64,
    details: Option<std::sync::Arc<PushDetails>>,
}

// Share both the route and branch rules across workspace snapshots and jobs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PushDetails {
    protection: Vec<String>,
    remembered: bool,
    route: Option<Result<Destination, String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Destination {
    pub(super) remote: String,
    pub(super) branch: String,
    address: String,
    address_id: u64,
    recovery_id: Option<[u8; 32]>,
    github: Option<String>,
    pull_request: Option<PullRequestLink>,
    tracking_ref: Option<String>,
    separate_url: bool,
    pub(super) track: bool,
    manual: bool,
}

impl PushConfig {
    pub(crate) fn read(repo: &Path, branch: &str) -> Result<Self, GitError> {
        Self::read_for(repo, branch, None)
    }

    fn read_for(repo: &Path, branch: &str, manual: Option<(&str, &str)>) -> Result<Self, GitError> {
        let prefix = format!("branch.{branch}.");
        let config = git::read(repo, ["config", "--null", "--list"])?;
        let mut entries = Vec::new();
        for entry in config.split(|&b| b == 0) {
            let key = entry.split(|&b| b == b'\n').next().unwrap_or_default();
            if matches!(
                key,
                b"user.name"
                    | b"user.email"
                    | b"author.name"
                    | b"author.email"
                    | b"committer.name"
                    | b"committer.email"
            ) || key.starts_with(b"remote.")
                || key.starts_with(b"push.")
                || key.starts_with(b"url.")
                || key.strip_prefix(prefix.as_bytes()).is_some_and(|k| {
                    matches!(k, b"remote" | b"merge" | b"pushremote" | b"gitokpushto")
                })
            {
                entries.push((key, entry));
            }
        }
        entries.sort_by_key(|(key, _)| *key);
        let fingerprint = STATE.hash_one(&entries);
        let remembered = entries
            .iter()
            .any(|(k, _)| k.ends_with(b".gitokpushto") && k.starts_with(prefix.as_bytes()));
        let route =
            resolve(repo, branch, &entries, manual).map_err(|message| redact_diagnostic(&message));
        let patterns = crate::cleanup::patterns(&config);
        Ok(Self {
            fingerprint,
            details: Some(
                PushDetails {
                    protection: patterns,
                    remembered,
                    route: Some(route),
                }
                .into(),
            ),
        })
    }

    pub(crate) fn read_protection(&mut self, repo: &Path) -> Result<(), GitError> {
        let patterns = crate::cleanup::protected_patterns(repo)?;
        self.details = (!patterns.is_empty()).then(|| {
            PushDetails {
                protection: patterns,
                ..Default::default()
            }
            .into()
        });
        Ok(())
    }

    pub fn protection_rules(&self) -> &[String] {
        self.details.as_ref().map_or(&[], |d| &d.protection)
    }

    pub fn protects(&self, branch: &str) -> bool {
        crate::cleanup::matches_protection(branch, self.protection_rules())
    }

    pub fn remote_branch(&self) -> Option<&str> {
        Some(&self.destination().ok()?.branch)
    }

    fn route(&self) -> Option<&Result<Destination, String>> {
        self.details.as_ref()?.route.as_ref()
    }

    pub fn remembered(&self) -> bool {
        self.details.as_ref().is_some_and(|d| d.remembered)
    }

    pub(crate) fn resolved_branch(&self) -> Option<(&str, &str)> {
        let d = self.destination().ok()?;
        Some((&d.remote, &d.branch))
    }

    /// Pemeriksaan URL fetch tidak membuktikan keadaan pushurl terpisah.
    pub fn pushes_to_upstream(&self, upstream: &str) -> bool {
        self.destination()
            .is_ok_and(|d| !d.separate_url && format!("{}/{}", d.remote, d.branch) == upstream)
    }

    pub fn sets_upstream(&self) -> bool {
        self.destination().is_ok_and(|d| d.track)
    }

    pub fn is_manual(&self) -> bool {
        self.destination().is_ok_and(|d| d.manual)
    }

    pub(super) fn reread(&self, repo: &Path, branch: &str) -> Result<Self, GitError> {
        let selected = self
            .destination()
            .ok()
            .filter(|d| d.manual)
            .map(|d| (d.remote.as_str(), d.branch.as_str()));
        Self::read_for(repo, branch, selected)
    }

    pub fn github(&self) -> Option<&str> {
        self.destination().ok()?.github.as_deref()
    }

    pub fn pull_request(&self) -> Option<&PullRequestLink> {
        self.destination().ok()?.pull_request.as_ref()
    }

    pub fn problem(&self) -> Option<&str> {
        self.route()?.as_ref().err().map(String::as_str)
    }

    pub fn tracking_ref(&self) -> Option<&str> {
        self.destination().ok()?.tracking_ref.as_deref()
    }

    pub fn label(&self) -> Option<String> {
        let d = self.destination().ok()?;
        Some(format!("{}/{}", d.remote, d.branch))
    }

    pub fn summary(&self) -> String {
        match self.route() {
            Some(Ok(d)) => format!("{}/{} · {}", d.remote, d.branch, d.address),
            Some(Err(error)) => error.clone(),
            None => "No push remote".into(),
        }
    }

    pub(super) fn destination(&self) -> Result<&Destination, GitError> {
        self.route()
            .ok_or_else(|| GitError::Failed("This repository has no remote to push to.".into()))?
            .as_ref()
            .map_err(|s| GitError::Failed(s.clone()))
    }

    pub(crate) fn outgoing(&self, repo: &Path, upstream: Option<&str>, ahead: u32) -> Option<u32> {
        let d = self.destination().ok()?;
        let reference = self.tracking_ref()?;
        let target = format!("{}/{}", d.remote, d.branch);
        if upstream == Some(&target) && reference == format!("refs/remotes/{target}") {
            return Some(ahead);
        }
        git::count(repo, ["HEAD", "--not", reference]).ok()
    }
}

fn resolve(
    repo: &Path,
    branch: &str,
    entries: &[(&[u8], &[u8])],
    manual: Option<(&str, &str)>,
) -> Result<Destination, String> {
    let values = |key: &str| {
        entries
            .iter()
            .filter(|(k, _)| *k == key.as_bytes())
            .map(|(_, line)| {
                String::from_utf8_lossy(line.get(key.len() + 1..).unwrap_or(b"true")).into_owned()
            })
            .collect::<Vec<_>>()
    };
    let last = |key: &str| values(key).pop();
    let saved = last(&format!("branch.{branch}.gitokpushto"));
    let once = manual.is_some();
    let manual = match (manual, saved.as_deref()) {
        (None, Some(value)) => Some(
            value
                .split_once(' ')
                .ok_or("Review the saved push destination.")?,
        ),
        (choice, _) => choice,
    };
    let tracking = last(&format!("branch.{branch}.remote"));
    let merges = values(&format!("branch.{branch}.merge"));
    let remotes = super::remotes(repo).map_err(|e| e.to_string())?;
    let chosen = manual
        .map(|(remote, _)| remote.to_owned())
        .or_else(|| last(&format!("branch.{branch}.pushremote")))
        .or_else(|| last("remote.pushdefault"))
        .or_else(|| tracking.clone());
    let remote = match chosen {
        Some(name) => remotes
            .iter()
            .find(|r| r.name == name)
            .ok_or("Review the configured push remote. It is not a named remote.")?,
        None if remotes.len() == 1 => &remotes[0],
        None => remotes.iter().find(|r| r.name == "origin").ok_or_else(|| {
            format!(
                "Choose a push remote from {}.",
                remotes
                    .iter()
                    .map(|r| r.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?,
    };
    let name = &remote.name;
    let urls = remote.push.as_deref().unwrap_or(&remote.fetch);
    let address = urls
        .lines()
        .map(|u| redact_diagnostic(u.split(['?', '#']).next().unwrap_or_default()))
        .collect::<Vec<_>>()
        .join(", ");
    let specs = match manual {
        Some((_, branch)) => vec![format!("HEAD:refs/heads/{branch}")],
        None => values(&format!("remote.{name}.push")),
    };
    let mode = last("push.default")
        .unwrap_or_else(|| "simple".into())
        .to_ascii_lowercase();
    let mirror = last(&format!("remote.{name}.mirror")).is_some_and(|v| {
        !matches!(
            v.to_ascii_lowercase().as_str(),
            "false" | "no" | "off" | "0"
        )
    });
    let refs = if mirror {
        "mirror (all refs)".to_string()
    } else if specs.is_empty() {
        format!("{mode} · {branch}")
    } else {
        specs.join(", ")
    };
    let blocked = || {
        format!(
            "Review push targets for {name} ({address}): {refs}. Quick Push requires one branch and one address."
        )
    };
    if mirror || urls.contains(['\r', '\n']) || urls.is_empty() || specs.len() > 1 {
        return Err(blocked());
    }
    let same = tracking.as_ref().is_none_or(|t| t == name);
    let dst = if let Some(spec) = specs.first() {
        let (src, dst) = spec.split_once(':').unwrap_or((spec, spec));
        if src != "HEAD" && src != branch && src != format!("refs/heads/{branch}") {
            return Err(blocked());
        }
        if dst.starts_with("refs/") && !dst.starts_with("refs/heads/") {
            return Err(blocked());
        }
        let dst = dst.strip_prefix("refs/heads/").unwrap_or(dst);
        if dst == "HEAD"
            || dst.starts_with('-')
            || git::read(repo, ["check-ref-format", &format!("refs/heads/{dst}")]).is_err()
        {
            return Err(blocked());
        }
        dst
    } else {
        match mode.as_str() {
            "current" => branch,
            "simple" if !same || merges.is_empty() => branch,
            "simple" if merges == [format!("refs/heads/{branch}")] => branch,
            "upstream" | "tracking" if same && merges.len() == 1 => {
                merges[0].strip_prefix("refs/heads/").ok_or_else(blocked)?
            }
            _ => return Err(blocked()),
        }
    };
    let github = super::RemoteEntry {
        name: name.clone(),
        fetch: urls.into(),
        push: None,
    }
    .github_repository();
    let pull_request = github.as_deref().and_then(|head| {
        let base_remote = remotes
            .iter()
            .find(|r| Some(&r.name) == tracking.as_ref())
            .unwrap_or(remote);
        let base = base_remote.github_repository()?;
        let tracked = merges.first().and_then(|m| m.strip_prefix("refs/heads/"));
        let base_branch = match tracked {
            Some(reference) if reference != dst || !base.eq_ignore_ascii_case(head) => {
                reference.to_owned()
            }
            _ => {
                let prefix = format!("refs/remotes/{}/", base_remote.name);
                let default =
                    git::read(repo, ["symbolic-ref", "-q", &format!("{prefix}HEAD")]).ok()?;
                std::str::from_utf8(&default)
                    .ok()?
                    .trim_end()
                    .strip_prefix(&prefix)?
                    .to_owned()
            }
        };
        PullRequestLink::new(&base, &base_branch, head, dst)
    });
    let tracking_ref = if remote.push.is_some() {
        None
    } else {
        tracking_ref(dst, &values(&format!("remote.{name}.fetch")))
    };
    Ok(Destination {
        github,
        pull_request,
        remote: name.clone(),
        branch: dst.into(),
        address,
        address_id: STATE.hash_one(urls),
        // URL yang sama juga bisa dipakai klon pengganti di path semula.
        recovery_id: crate::WorktreeGuard::capture(repo).map(|guard| {
            use sha2::Digest as _;
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut key = DefaultHasher::new();
            guard.hash(&mut key);
            sha2::Sha256::new()
                .chain_update(key.finish().to_le_bytes())
                .chain_update(urls.as_bytes())
                .finalize()
                .into()
        }),
        track: merges.is_empty() && same && specs.is_empty() && tracking_ref.is_some(),
        tracking_ref,
        separate_url: remote.push.is_some(),
        manual: once,
    })
}

/// Pemeriksaan hanya membaca ref server. Jangan menafsirkan tip yang belum
/// dikenal sebagai penolakan, karena commit bisa sudah menjadi leluhurnya.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushReceipt {
    BranchMissing,
    Found,
    Missing,
    Unknown,
}

/// Bukti tujuan lintas proses. Jangan simpan URL, kredensial, atau
/// fingerprint RandomState yang hanya berlaku selama satu proses.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PushCheckpoint {
    branch: String,
    commit: String,
    remote: String,
    destination: String,
    manual: bool,
    address: [u8; 32],
}

impl PushCheckpoint {
    pub fn capture(target: &super::PushTarget) -> Option<Self> {
        let route = target.push_config.destination().ok()?;
        Some(Self {
            branch: target.branch.clone(),
            commit: target.commit.clone(),
            remote: route.remote.clone(),
            destination: route.branch.clone(),
            manual: route.manual,
            address: route.recovery_id?,
        })
    }

    pub fn commit(&self) -> &str {
        &self.commit
    }

    pub fn label(&self) -> String {
        format!("{}/{}", self.remote, self.destination)
    }

    /// Bangun ulang tujuan dari konfigurasi lokal, tanpa menghubungi server.
    pub(crate) fn restore(&self, repo: &Path) -> Option<super::PushTarget> {
        if !matches!(self.commit.len(), 40 | 64)
            || !self.commit.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        let manual = self
            .manual
            .then_some((self.remote.as_str(), self.destination.as_str()));
        let push_config = PushConfig::read_for(repo, &self.branch, manual).ok()?;
        let target = super::PushTarget {
            branch: self.branch.clone(),
            commit: self.commit.clone(),
            push_config,
        };
        (Self::capture(&target).as_ref() == Some(self)).then_some(target)
    }

    /// Kembalikan tujuan tervalidasi untuk perbandingan dan pencegahan Push ganda.
    pub fn check(&self, repo: &Path) -> Option<(super::PushTarget, PushReceipt)> {
        let target = self.restore(repo)?;
        let receipt = check_push(repo, &target).unwrap_or(PushReceipt::Unknown);
        Some((target, receipt))
    }

    /// Hanya baca. Jangan mengirim ulang meskipun hasil belum diketahui.
    pub fn verify(&self, repo: &Path) -> PushReceipt {
        self.check(repo)
            .map_or(PushReceipt::Unknown, |(_, receipt)| receipt)
    }
}

pub fn check_push(repo: &Path, target: &super::PushTarget) -> Result<PushReceipt, GitError> {
    let Some(worktree) = crate::WorktreeGuard::capture(repo) else {
        return Ok(PushReceipt::Unknown);
    };
    let receipt = read_receipt(repo, target)?;
    // Konfigurasi dan gitdir bisa berganti selama ls-remote menunggu jaringan.
    if !worktree.same_directories(repo)
        || target.push_config.reread(repo, &target.branch)? != target.push_config
    {
        return Ok(PushReceipt::Unknown);
    }
    Ok(receipt)
}

fn read_receipt(repo: &Path, target: &super::PushTarget) -> Result<PushReceipt, GitError> {
    let d = target.push_config.destination()?;
    if target.push_config.reread(repo, &target.branch)? != target.push_config {
        return Err(GitError::Failed(
            "The push destination changed. Review it before checking the remote.".into(),
        ));
    }
    let urls = git::read(
        repo,
        ["remote", "get-url", "--push", "--all", "--", &d.remote],
    )?;
    let address = std::str::from_utf8(&urls)
        .ok()
        .and_then(|u| u.strip_suffix('\n'))
        .filter(|u| !u.contains(['\r', '\n']) && STATE.hash_one(*u) == d.address_id)
        .ok_or_else(|| {
            GitError::Failed("The push address changed. Review the destination.".into())
        })?;
    let reference = format!("refs/heads/{}", d.branch);
    let Some(output) = git::remote_head(
        repo,
        &d.remote,
        d.separate_url.then_some(address),
        &reference,
    )?
    else {
        return Ok(PushReceipt::Unknown);
    };
    if output.is_empty() {
        return Ok(PushReceipt::BranchMissing);
    }
    let text = String::from_utf8_lossy(&output);
    let Some((tip, name)) = text.trim_end().split_once('\t') else {
        return Ok(PushReceipt::Unknown);
    };
    if name != reference
        || tip.len() != target.commit.len()
        || !tip.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Ok(PushReceipt::Unknown);
    }
    if tip == target.commit {
        return Ok(PushReceipt::Found);
    }
    git::includes_commit(repo, tip, &target.commit)
}

impl super::PushTarget {
    /// Hanya gunakan ref lokal yang masih memetakan tujuan yang ditinjau.
    pub fn compare_last_fetch(&self, repo: &Path) -> Result<crate::Comparison, GitError> {
        if self.push_config.reread(repo, &self.branch)? != self.push_config {
            return Err(GitError::Failed(
                "The push destination changed. Review it before comparing.".into(),
            ));
        }
        let before = self.push_config.tracking_ref().ok_or_else(|| {
            GitError::Failed("No local tracking reference for this destination.".into())
        })?;
        crate::Comparison::read(repo, before, &self.commit)
    }

    /// Siapkan pratinjau untuk sekali kirim tanpa menyunting konfigurasi.
    pub fn for_remote(
        &self,
        repo: &Path,
        remote: &super::RemoteEntry,
        branch: &str,
    ) -> Result<(Self, Option<u32>), GitError> {
        if branch.is_empty()
            || branch.starts_with("refs/")
            || branch.starts_with('-')
            || branch == "HEAD"
            || git::read(repo, ["check-ref-format", &format!("refs/heads/{branch}")]).is_err()
        {
            return Err(GitError::Failed(
                "Enter a valid destination branch name.".into(),
            ));
        }
        let stale =
            || GitError::Failed("The branch or remote changed. Refresh and review again.".into());
        let current = crate::Branch::read(repo)?;
        if current.head != crate::Head::Branch(self.branch.clone())
            || current.oid.as_ref() != Some(&self.commit)
            || !super::remotes(repo)?.contains(remote)
        {
            return Err(stale());
        }
        let config = PushConfig::read_for(repo, &self.branch, Some((&remote.name, branch)))?;
        if config.fingerprint != self.push_config.fingerprint {
            return Err(stale());
        }
        config.destination()?;
        let count = config.outgoing(repo, current.upstream.as_deref(), current.ahead);
        Ok((
            Self {
                push_config: config,
                ..self.clone()
            },
            count,
        ))
    }
}

/// Simpan satu nilai lokal yang ikut berpindah saat Git mengganti nama
/// branch. Perintah Git dari terminal tetap memakai konfigurasinya sendiri.
pub fn set_push_choice(
    repo: &Path,
    target: &super::PushTarget,
    remember: bool,
) -> Result<(), GitError> {
    let current = crate::Branch::read(repo)?;
    if current.head != crate::Head::Branch(target.branch.clone())
        || current.oid.as_ref() != Some(&target.commit)
        || target.push_config.reread(repo, &target.branch)? != target.push_config
    {
        return Err(GitError::Failed(
            "The branch or remote changed. Review the destination again.".into(),
        ));
    }
    let key = format!("branch.{}.gitokPushTo", target.branch);
    if remember {
        let d = target.push_config.destination()?;
        if !d.manual {
            return Err(GitError::Failed("Review a destination first.".into()));
        }
        git::write(
            repo,
            [
                "config",
                "--local",
                &key,
                &format!("{} {}", d.remote, d.branch),
            ],
            Vec::new(),
        )
    } else {
        git::write(repo, ["config", "--local", "--unset", &key], Vec::new())
    }
}

/// Identitas berasal dari remote Git yang sudah divalidasi, terpisah dari
/// pilihan panel Issues. URL perbandingan tidak membuat PR tanpa pengguna.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequestLink {
    pub from: String,
    pub to: String,
    pub url: String,
}

impl PullRequestLink {
    fn new(base: &str, base_branch: &str, head: &str, head_branch: &str) -> Option<Self> {
        let same = base.eq_ignore_ascii_case(head);
        let (owner, project) = head.split_once('/')?;
        if same && base_branch == head_branch
            || !base.split_once('/')?.1.eq_ignore_ascii_case(project)
        {
            return None;
        }
        let encode = |name: &str| {
            name.bytes()
                .map(|b| {
                    if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
                        (b as char).to_string()
                    } else {
                        format!("%{b:02X}")
                    }
                })
                .collect::<String>()
        };
        let prefix = if same {
            String::new()
        } else {
            format!("{owner}:")
        };
        Some(Self {
            from: format!("{head}:{head_branch}"),
            to: format!("{base}:{base_branch}"),
            url: format!(
                "https://github.com/{base}/compare/{}...{prefix}{}?expand=1",
                encode(base_branch),
                encode(head_branch)
            ),
        })
    }
}

/// Pemetaan lokal mengikuti fetch refspec. Jangan pakai origin/main
/// sebagai pengganti bila pushurl atau pemetaannya berbeda.
fn tracking_ref(branch: &str, specs: &[String]) -> Option<String> {
    let reference = format!("refs/heads/{branch}");
    let mut found = None;
    for spec in specs {
        let negative = spec.starts_with('^');
        let spec = spec.trim_start_matches(['+', '^']);
        let (source, local) = spec.split_once(':').unwrap_or((spec, ""));
        let mapped = if let Some((prefix, suffix)) = source.split_once('*') {
            let Some(name) = reference
                .strip_prefix(prefix)
                .and_then(|name| name.strip_suffix(suffix))
            else {
                continue;
            };
            local.replace('*', name)
        } else if source == reference {
            local.to_owned()
        } else {
            continue;
        };
        if negative
            || !mapped.starts_with("refs/")
            || found.as_ref().is_some_and(|old| old != &mapped)
        {
            return None;
        }
        found = Some(mapped);
    }
    found
}
