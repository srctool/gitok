//! A snapshot is a set of working changes against a specific branch and HEAD.
//! No checkout, stash, index write, or remote request during preview or save.
use crate::{
    GitError, Head, RepoStatus, Workspace, WorktreeGuard, git, local_history,
    local_store::{Store, failure},
    submodule,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

mod restore;
pub use restore::{Difference, Restore};

const FILE: &str = "workspace-snapshots-v1.json";
const MAX_STORE: usize = 64 * 1024 * 1024;
const MAX_CAPTURE: usize = 8 * 1024 * 1024;
const MAX_PATHS: usize = 256;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
enum Index {
    Same,
    Remove,
    File { mode: String, text: String },
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct File {
    path: PathBuf,
    index: Index,
    working: Option<String>,
    executable: bool,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Pointer {
    pub path: PathBuf,
    pub staged: String,
    pub checked_out: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Repository {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub pointers: Vec<Pointer>,
    pub skipped: Vec<String>,
    files: Vec<File>,
    pub unavailable: bool,
}

impl Repository {
    pub fn entries(&self) -> impl Iterator<Item = (&Path, bool, bool)> {
        self.files.iter().map(|f| {
            (
                f.path.as_path(),
                f.index != Index::Same,
                f.working.is_none(),
            )
        })
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Snapshot {
    roots: Vec<PathBuf>,
    name: String,
    time: i64,
    repos: Vec<Repository>,
}

impl Snapshot {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn saved(&self) -> i64 {
        self.time
    }
    pub fn repos(&self) -> &[Repository] {
        &self.repos
    }
    pub fn partial(&self) -> bool {
        self.repos
            .iter()
            .any(|r| r.unavailable || !r.skipped.is_empty())
    }
    pub fn bytes(&self) -> usize {
        serde_json::to_vec(self).map_or(0, |v| v.len())
    }
}

pub struct Preview {
    snapshot: Snapshot,
    guards: Vec<Option<Arc<WorktreeGuard>>>,
    excluded: BTreeSet<PathBuf>,
}

fn branch(s: &RepoStatus) -> Option<String> {
    match &s.branch.head {
        Head::Branch(name) => Some(name.clone()),
        Head::Detached => None,
    }
}

fn executable(repo: &Path, path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::symlink_metadata(repo.join(path))
            .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = (repo, path);
        false
    }
}

fn index_file(repo: &Path, path: &Path) -> Result<Index, GitError> {
    let invalid = || failure("Unsupported staged entry");
    let name = path.to_str().ok_or_else(invalid)?;
    let entry = git::read(
        repo,
        [
            "--literal-pathspecs",
            "ls-files",
            "--stage",
            "-z",
            "--",
            name,
        ],
    )?;
    if entry.is_empty() {
        return Ok(Index::Remove);
    }
    let meta = entry.split(|b| *b == b'\t').next().ok_or_else(invalid)?;
    let meta = std::str::from_utf8(meta).map_err(failure)?;
    let mut parts = meta.split(' ');
    let mode = parts
        .next()
        .filter(|mode| matches!(*mode, "100644" | "100755"))
        .ok_or_else(invalid)?;
    let oid = parts.next().ok_or_else(invalid)?;
    if parts.next() != Some("0") {
        return Err(invalid());
    }
    let bytes = git::read_up_to(
        repo,
        ["cat-file", "blob", oid],
        local_history::MAX_FILE,
        false,
    )?
    .filter(|b| !b.contains(&0))
    .ok_or_else(invalid)?;
    Ok(Index::File {
        mode: mode.into(),
        text: String::from_utf8(bytes).map_err(|_| invalid())?,
    })
}

fn capture_file(repo: &Path, path: &Path, staged: bool) -> Result<File, GitError> {
    let working = local_history::read(repo, path)?;
    let index = if staged {
        index_file(repo, path)?
    } else {
        Index::Same
    };
    Ok(File {
        path: path.into(),
        index,
        working,
        executable: executable(repo, path),
    })
}

impl Preview {
    pub fn review(
        roots: &[PathBuf],
        name: &str,
        excluded: BTreeSet<PathBuf>,
    ) -> Result<Self, GitError> {
        let name = name.trim();
        if name.is_empty() || name.chars().any(char::is_control) || name.len() > 120 {
            return Err(failure("Enter a snapshot name up to 120 bytes."));
        }
        let mut roots = roots.to_vec();
        roots.sort();
        roots.dedup();
        let workspace = Workspace::open_many(&roots)?;
        let mut repos = Vec::new();
        let mut guards = Vec::new();
        let mut remaining = MAX_CAPTURE;
        let mut count = 0;
        for node in &workspace.repos {
            let path = &node.path;
            let mut record = Repository {
                path: path.clone(),
                branch: None,
                head: None,
                pointers: vec![],
                skipped: vec![],
                files: vec![],
                unavailable: true,
            };
            guards.push(WorktreeGuard::capture(path).map(Arc::new));
            let Some(status) = node.status() else {
                repos.push(record);
                continue;
            };
            record.branch = branch(status);
            record.head = status.branch.oid.clone();
            if status.ongoing.is_some() || status.lock.is_some() || !status.conflicts.is_empty() {
                record
                    .skipped
                    .push("Finish the current Git operation first.".into());
                repos.push(record);
                continue;
            }
            record.unavailable = false;
            for link in submodule::list(path)? {
                let checked_out = workspace
                    .find(&path.join(&link.path))
                    .and_then(|n| n.status())
                    .and_then(|s| s.branch.oid.clone());
                record.pointers.push(Pointer {
                    path: link.path,
                    staged: link.recorded,
                    checked_out,
                });
            }
            let mut paths = BTreeSet::new();
            for c in status.staged.iter().chain(&status.unstaged) {
                if c.is_submodule {
                    if !record.pointers.iter().any(|p| p.path == c.path) {
                        record
                            .skipped
                            .push(format!("{} · missing submodule", c.path.display()));
                    }
                    continue;
                }
                paths.insert(&c.path);
                if let Some(original) = &c.original {
                    paths.insert(original);
                }
            }
            for file in paths {
                if count >= MAX_PATHS {
                    record
                        .skipped
                        .push("Additional paths exceed the 256-file review limit.".into());
                    break;
                }
                count += 1;
                if excluded.contains(&path.join(file)) {
                    record
                        .skipped
                        .push(format!("{} · excluded", file.display()));
                    continue;
                }
                let staged = status
                    .staged
                    .iter()
                    .any(|c| c.path == *file || c.original.as_ref() == Some(file));
                match capture_file(path, file, staged) {
                    Ok(entry) => {
                        let size = serde_json::to_vec(&entry).map_err(failure)?.len();
                        if size > remaining {
                            record
                                .skipped
                                .push(format!("{} · snapshot size limit", file.display()));
                            continue;
                        }
                        remaining -= size;
                        record.files.push(entry);
                    }
                    Err(_) => record.skipped.push(format!(
                        "{} · protected, unsupported or unreadable",
                        file.display()
                    )),
                }
            }
            repos.push(record);
        }
        if repos.iter().all(|r| r.unavailable) {
            return Err(failure("No repository is available for a snapshot."));
        }
        Ok(Self {
            snapshot: Snapshot {
                roots,
                name: name.into(),
                time: jiff::Timestamp::now().as_millisecond(),
                repos,
            },
            guards,
            excluded,
        })
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn save(&self, folder: &Path) -> Result<(), GitError> {
        let snapshot = &self.snapshot;
        let mut fresh = Self::review(&snapshot.roots, &snapshot.name, self.excluded.clone())?;
        fresh.snapshot.time = snapshot.time;
        if self.guards != fresh.guards || fresh.snapshot != *snapshot {
            return Err(failure("Workspace changed. Review the snapshot again."));
        }
        let mut archive = Archive::open(folder, &snapshot.roots)?;
        if archive
            .data
            .snapshots
            .iter()
            .any(|s| s.roots == snapshot.roots && s.name == snapshot.name)
        {
            return Err(failure(
                "Choose another name or remove the existing snapshot first.",
            ));
        }
        archive.data.snapshots.insert(0, snapshot.clone());
        archive.save()
    }
}

pub const DAYS: [u32; 3] = [7, 14, 30];
pub const MIB: [u32; 3] = [16, 32, 64];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub days: u32,
    pub mib: u32,
}
impl Default for Limits {
    fn default() -> Self {
        Self { days: 30, mib: 64 }
    }
}
impl Limits {
    fn validate(self) -> Result<(), GitError> {
        if !DAYS.contains(&self.days) || !MIB.contains(&self.mib) {
            return Err(failure("Unsupported snapshot limits."));
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Data {
    #[serde(default)]
    limits: Limits,
    snapshots: Vec<Snapshot>,
}
impl Data {
    fn expire(&mut self, now: i64) -> bool {
        let cutoff = now.saturating_sub(self.limits.days as i64 * 86_400_000);
        let before = self.snapshots.len();
        self.snapshots.retain(|s| s.time > cutoff);
        before != self.snapshots.len()
    }
    fn bytes(&self) -> Result<usize, GitError> {
        Ok(serde_json::to_vec(self).map_err(failure)?.len())
    }
}

struct Archive {
    store: Store,
    data: Data,
}
impl Archive {
    fn open(folder: &Path, roots: &[PathBuf]) -> Result<Self, GitError> {
        let paths = roots.iter().map(PathBuf::as_path).collect::<Vec<_>>();
        let store = Store::open_many(folder, &paths, FILE, MAX_STORE)?;
        let data: Data = store.read()?;
        data.limits.validate()?;
        let mut archive = Self { store, data };
        if archive.data.expire(jiff::Timestamp::now().as_millisecond()) {
            archive.save()?;
        }
        Ok(archive)
    }
    fn save(&self) -> Result<(), GitError> {
        if self.data.bytes()? > self.data.limits.mib as usize * 1024 * 1024 {
            return Err(failure(
                "Snapshot quota exceeded. Remove snapshots or raise the quota.",
            ));
        }
        self.store.save(&self.data)
    }
}

pub fn list(folder: &Path, roots: &[PathBuf]) -> Result<Vec<Snapshot>, GitError> {
    Ok(storage(folder, roots)?.items)
}

pub struct Storage {
    pub limits: Limits,
    pub bytes: usize,
    pub items: Vec<Snapshot>,
}

pub fn storage(folder: &Path, roots: &[PathBuf]) -> Result<Storage, GitError> {
    let mut roots = roots.to_vec();
    roots.sort();
    roots.dedup();
    let archive = Archive::open(folder, &roots)?;
    Ok(Storage {
        limits: archive.data.limits,
        bytes: archive.data.bytes()?,
        items: archive
            .data
            .snapshots
            .into_iter()
            .filter(|s| s.roots == roots)
            .collect(),
    })
}

pub fn set_limits(
    folder: &Path,
    roots: &[PathBuf],
    expected: Limits,
    next: Limits,
) -> Result<(), GitError> {
    next.validate()?;
    let mut archive = Archive::open(folder, roots)?;
    if archive.data.limits != expected {
        return Err(failure("Snapshot settings changed. Reopen the panel."));
    }
    archive.data.limits = next;
    archive.data.expire(jiff::Timestamp::now().as_millisecond());
    archive.save()
}

pub fn remove(folder: &Path, snapshot: &Snapshot) -> Result<(), GitError> {
    let mut archive = Archive::open(folder, &snapshot.roots)?;
    let old = archive.data.snapshots.len();
    archive.data.snapshots.retain(|s| s != snapshot);
    if old == archive.data.snapshots.len() {
        return Err(failure("Snapshot already removed or expired."));
    }
    archive.save()
}
