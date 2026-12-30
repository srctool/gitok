//! Riwayat commit dari HEAD.

use std::{path::Path, time::SystemTime};

use crate::{
    git::{self, GitError},
    paths::path_from_bytes,
    status::{Change, ChangeKind, Snapshot},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RefKind {
    /// Branch yang sedang dipakai, atau HEAD itu sendiri bila terlepas.
    Head,
    Branch,
    Remote,
    Tag,
}

/// Nama yang menunjuk ke sebuah commit.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Ref {
    pub kind: RefKind,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub oid: String,
    /// Kosong untuk commit pertama, lebih dari satu untuk merge.
    pub parents: Vec<String>,
    pub author: String,
    /// Tanggal dan jam masuknya ke branch, menurut zona waktu komputer ini.
    pub day: String,
    /// Commit time in Unix seconds, independent of the display locale.
    pub committed_at: i64,
    pub time: String,
    pub refs: Vec<Ref>,
    pub subject: String,
}

impl Commit {
    pub fn short_oid(&self) -> &str {
        self.oid.get(..7).unwrap_or(&self.oid)
    }

    pub fn is_merge(&self) -> bool {
        self.parents.len() > 1
    }

    /// Commit berisi file yang belum dilacak, bila ini sebuah stash.
    pub(crate) fn untracked(&self) -> Option<&str> {
        self.parents.get(2).map(String::as_str)
    }

    /// Argumen `git diff-tree` untuk isi commit ini. Merge dibandingkan
    /// dengan branch yang menerimanya.
    pub(crate) fn range(&self) -> Vec<&str> {
        match self.parents.first() {
            Some(parent) => vec![parent, &self.oid],
            None => vec!["--root", "--no-commit-id", &self.oid],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Log {
    /// Yang terbaru lebih dulu.
    pub commits: Vec<Commit>,
    /// Masih ada yang lebih lama.
    pub has_more: bool,
}

/// Yang tidak ikut dibaca di daftar riwayat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitDetails {
    /// Pesan commit tanpa baris judulnya.
    pub body: String,
    pub changes: Vec<Change>,
}

pub(crate) const FIELDS: usize = 7;

/// Paling banyak `limit` commit terakhir dari HEAD. HEAD harus punya commit.
pub fn log(repo: &Path, limit: usize) -> Result<Log, GitError> {
    graph_log(repo, limit, false)
}

/// Urutkan anak sebelum induk meski jam pembuat commit berbeda. Stash dan
/// catatan internal tidak ikut ketika semua branch ditampilkan.
pub fn graph_log(repo: &Path, limit: usize, all_branches: bool) -> Result<Log, GitError> {
    // Satu lebih banyak, untuk mengetahui apakah masih ada sisanya.
    let count = format!("--max-count={}", limit.saturating_add(1));
    let mut selection = vec![count.as_str(), "--topo-order", "HEAD"];
    if all_branches {
        selection.extend(["--branches", "--remotes", "--tags"]);
    }
    let mut commits = commits(repo, &selection)?;
    let has_more = commits.len() > limit;
    commits.truncate(limit);
    Ok(Log { commits, has_more })
}

pub(crate) const LOG_OPTIONS: &[&str] = &[
    "--literal-pathspecs",
    "-c",
    "i18n.logOutputEncoding=UTF-8",
    "log",
    "-z",
    "--no-color",
    "--no-notes",
    "--no-show-signature",
    "--decorate=full",
    "--date=format-local:%d %b %Y|%H:%M",
    "--format=%H%x00%P%x00%an%x00%ct%x7c%cd%x00%D%x00%s%x00",
];

/// Commit yang dipilih `selection`, yaitu argumen untuk `git log`.
pub(crate) fn commits(repo: &Path, selection: &[&str]) -> Result<Vec<Commit>, GitError> {
    commits_at(repo, selection, None)
}

pub(crate) fn commits_at(
    repo: &Path,
    selection: &[&str],
    path: Option<&str>,
) -> Result<Vec<Commit>, GitError> {
    parse_log(&git::read(
        repo,
        LOG_OPTIONS
            .iter()
            .copied()
            .chain(selection.iter().copied())
            .chain(["--"])
            .chain(path),
    )?)
}

fn parse_log(output: &[u8]) -> Result<Vec<Commit>, GitError> {
    let text = String::from_utf8_lossy(output);
    let fields = text.split('\0').collect::<Vec<_>>();
    // Setiap commit ditutup dua NUL: dari format, lalu dari `-z`.
    fields
        .chunks(FIELDS)
        .filter(|record| record.len() > 1)
        .map(parse_commit)
        .collect()
}

pub(crate) fn parse_commit(record: &[&str]) -> Result<Commit, GitError> {
    let [oid, parents, author, date, refs, subject, _] = record else {
        return Err(GitError::Unexpected(record.join(" ")));
    };
    let Some((timestamp, date)) = date.split_once('|') else {
        return Err(GitError::Unexpected(record.join(" ")));
    };
    let committed_at = timestamp
        .parse()
        .map_err(|_| GitError::Unexpected(timestamp.to_owned()))?;
    let (day, time) = date.split_once('|').unwrap_or((date, ""));
    Ok(Commit {
        oid: (*oid).to_owned(),
        parents: parents.split_whitespace().map(str::to_owned).collect(),
        author: (*author).to_owned(),
        day: day.to_owned(),
        committed_at,
        time: time.to_owned(),
        refs: refs.split(", ").filter_map(parse_ref).collect(),
        subject: (*subject).to_owned(),
    })
}

/// Satu bagian dari `%D` dengan `--decorate=full`.
fn parse_ref(text: &str) -> Option<Ref> {
    let (kind, name) = if text == "HEAD" {
        (RefKind::Head, text)
    } else if let Some(name) = text.strip_prefix("HEAD -> refs/heads/") {
        (RefKind::Head, name)
    } else if let Some(name) = text.strip_prefix("tag: refs/tags/") {
        (RefKind::Tag, name)
    } else if let Some(name) = text.strip_prefix("refs/heads/") {
        (RefKind::Branch, name)
    } else {
        // Yang lain, misalnya stash, bukan bagian dari riwayat.
        let name = text.strip_prefix("refs/remotes/")?;
        // Hanya penunjuk ke branch utama remote, yang juga ada di daftar.
        if name.ends_with("/HEAD") {
            return None;
        }
        (RefKind::Remote, name)
    };
    Some(Ref {
        kind,
        name: name.to_owned(),
    })
}

pub fn details(repo: &Path, commit: &Commit) -> Result<CommitDetails, GitError> {
    let body = git::read(
        repo,
        [
            "-c",
            "i18n.logOutputEncoding=UTF-8",
            "log",
            "--max-count=1",
            "--no-color",
            "--no-show-signature",
            "--format=%b",
            &commit.oid,
            "--",
        ],
    )?;
    Ok(CommitDetails {
        body: String::from_utf8_lossy(&body).trim().to_owned(),
        changes: changes(repo, &commit.range())?,
    })
}

/// File yang berubah di `range`, yaitu argumen untuk `git diff-tree`.
pub(crate) fn changes(repo: &Path, range: &[&str]) -> Result<Vec<Change>, GitError> {
    let options = ["diff-tree", "-r", "-z", "--raw", "--find-renames"];
    parse_changes(&git::read(
        repo,
        options.iter().chain(range).chain(&["--"]),
    )?)
}

/// `:<mode lama> <mode baru> <oid> <oid> <status>\0<path>\0`, dengan path asal
/// lebih dulu untuk rename dan copy.
fn parse_changes(output: &[u8]) -> Result<Vec<Change>, GitError> {
    let mut changes = Vec::new();
    let mut fields = output.split(|byte| *byte == 0);
    while let Some(header) = fields.next().filter(|header| !header.is_empty()) {
        changes.push(parse_change(header, &mut fields)?);
    }
    Ok(changes)
}

pub(crate) fn parse_change<'a>(
    header: &[u8],
    fields: &mut impl Iterator<Item = &'a [u8]>,
) -> Result<Change, GitError> {
    let unexpected = || GitError::Unexpected(String::from_utf8_lossy(header).into_owned());
    let parts = header.split(|byte| *byte == b' ').collect::<Vec<_>>();
    // Pada diff gabungan (-c) ada satu titik dua, mode, hash dan kode
    // perubahan per induk. Panel diff membandingkan dengan induk pertama.
    let parents = header.iter().take_while(|&&b| b == b':').count();
    if parents == 0 || parts.len() != 2 * (parents + 1) + 1 {
        return Err(unexpected());
    }
    let old = &parts[0][parents..];
    let new = parts[parents];
    let status = parts.last().ok_or_else(unexpected)?;
    let code = *status.first().ok_or_else(unexpected)?;
    let kind = ChangeKind::from_code(code)?.ok_or_else(unexpected)?;
    let mut path = || fields.next().map(path_from_bytes).ok_or_else(unexpected);
    let original = (parents == 1 && matches!(kind, ChangeKind::Renamed | ChangeKind::Copied))
        .then(&mut path)
        .transpose()?;
    Ok(Change {
        path: path()?,
        kind,
        original,
        is_submodule: old == b"160000" || new == b"160000",
        snapshot: Snapshot::default(),
    })
}

/// Solo dan Hide memilih titik awal penelusuran, bukan membuang baris
/// sesudah dibaca. Leluhur bersama tetap terlihat dari cabang yang tersisa.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GraphFilter {
    Solo(Ref),
    Hide(Ref),
    /// Commit unik pada upstream Pull atau HEAD terhadap tujuan Push.
    Incoming,
    Outgoing,
}

impl Ref {
    fn full_name(&self) -> String {
        match self.kind {
            RefKind::Head if self.name == "HEAD" => "HEAD".to_owned(),
            RefKind::Head | RefKind::Branch => format!("refs/heads/{}", self.name),
            RefKind::Remote => format!("refs/remotes/{}", self.name),
            RefKind::Tag => format!("refs/tags/{}", self.name),
        }
    }
}

// FETCH_HEAD berlaku per worktree dan bisa ditimpa fetch remote lain.
// Cocokkan hash, branch dan alamat sekaligus. Jangan tampilkan alamat.
fn fetched_at(repo: &Path, label: &str, tip: &str) -> Option<SystemTime> {
    let file = git::directory(repo).join("FETCH_HEAD");
    let meta = file.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 4 * 1024 * 1024 {
        return None;
    }
    let contents = std::fs::read_to_string(file).ok()?;
    let remotes = crate::remotes(repo).ok()?;
    let mut candidates = remotes.iter().filter_map(|remote| {
        let branch = label.strip_prefix(&remote.name)?.strip_prefix('/')?;
        Some((branch, &remote.fetch))
    });
    let (branch, url) = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    let address = url.trim_end_matches('/');
    let short = address.strip_suffix(".git").unwrap_or(address);
    let prefix = format!("branch '{branch}' of ");
    let found = contents.lines().any(|line| {
        let mut fields = line.splitn(3, '\t');
        fields.next() == Some(tip)
            && fields
                .nth(1)
                .and_then(|v| v.strip_prefix(&prefix))
                .is_some_and(|source| source == address || source == short)
    });
    found.then(|| meta.modified().ok()).flatten()
}

impl GraphFilter {
    fn remote_log(&self, repo: &Path, limit: usize) -> Result<(Log, Option<SystemTime>), GitError> {
        let branch = crate::Branch::read(repo)?;
        let head = branch
            .oid
            .as_deref()
            .ok_or_else(|| GitError::Failed("Create a commit before comparing branches.".into()))?;
        let incoming = matches!(self, Self::Incoming);
        let tracking = if incoming {
            "@{upstream}"
        } else {
            let push = &branch.push_config;
            if let Some(problem) = push.problem() {
                return Err(GitError::Failed(problem.to_owned()));
            }
            push.tracking_ref().ok_or_else(|| {
                GitError::Failed(
                    "Choose a push destination with a matching fetch ref in Remotes.".into(),
                )
            })?
        };
        let tip = git::read(repo, ["rev-parse", "--verify", "--end-of-options", &format!("{tracking}^{{commit}}")])
            .map_err(|_| GitError::Failed(if incoming {
                "Fetch the pull source or set an upstream branch first.".into()
            } else {
                "Fetch the push destination first. A new branch has no remote commits to compare yet.".into()
            }))?;
        let tip = String::from_utf8_lossy(&tip);
        let (include, exclude) = if incoming {
            (tip.trim(), head)
        } else {
            (head, tip.trim())
        };
        let count = format!("--max-count={}", limit.saturating_add(1));
        let mut commits = commits(repo, &[&count, "--topo-order", include, "--not", exclude])?;
        let has_more = commits.len() > limit;
        commits.truncate(limit);
        let label = if incoming {
            branch.upstream
        } else {
            branch.push_config.label()
        };
        let fetched = label.and_then(|name| fetched_at(repo, &name, tip.trim()));
        Ok((Log { commits, has_more }, fetched))
    }

    pub fn log(&self, repo: &Path, limit: usize) -> Result<Log, GitError> {
        self.log_with_fetch_time(repo, limit).map(|(log, _)| log)
    }

    pub fn log_with_fetch_time(
        &self,
        repo: &Path,
        limit: usize,
    ) -> Result<(Log, Option<SystemTime>), GitError> {
        let wanted = match self {
            Self::Solo(item) | Self::Hide(item) => item.full_name(),
            Self::Incoming | Self::Outgoing => return self.remote_log(repo, limit),
        };
        let keep = |name: &str| (name == wanted) == matches!(self, Self::Solo(_));
        let refs = git::read(
            repo,
            [
                "for-each-ref",
                "--format=%(objectname) %(refname)",
                "refs/heads",
                "refs/remotes",
                "refs/tags",
            ],
        )?;
        let mut tips = Vec::new();
        for line in String::from_utf8_lossy(&refs).lines() {
            let Some((oid, name)) = line.split_once(' ') else {
                continue;
            };
            if name.starts_with("refs/remotes/") && name.ends_with("/HEAD") {
                continue;
            }
            if keep(name) {
                tips.extend_from_slice(oid.as_bytes());
                tips.push(b'\n');
            }
        }
        if keep("HEAD") && git::read(repo, ["symbolic-ref", "-q", "HEAD"]).is_err() {
            tips.extend_from_slice(b"HEAD\n");
        }
        if tips.is_empty() {
            return Ok((Log::default(), None));
        }
        let count = format!("--max-count={}", limit.saturating_add(1));
        let args = ["--topo-order", &count, "--stdin", "--"];
        let mut commits = parse_log(&git::ask(repo, LOG_OPTIONS.iter().chain(&args), &tips)?)?;
        let has_more = commits.len() > limit;
        commits.truncate(limit);
        for commit in &mut commits {
            commit.refs.retain(|item| keep(&item.full_name()));
        }
        Ok((Log { commits, has_more }, None))
    }
}
