use std::{
    cmp::Reverse,
    collections::HashSet,
    path::{Path, PathBuf},
    thread,
};

use crate::{
    git::{self, GitError},
    paths::path_from_bytes,
    remote::PushTarget,
    status::RepoStatus,
    submodule,
};

/// Batas proses git paralel per tingkat, supaya proyek dengan puluhan
/// submodule tidak membanjiri mesin.
const PARALLEL: usize = 8;

/// Selisih antara commit yang dicatat induk dan HEAD submodule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drift {
    /// Commit di submodule yang belum dicatat induk.
    pub ahead: u32,
    /// Commit yang dicatat induk tetapi tidak ada di HEAD submodule.
    pub behind: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepoKind {
    Root,
    Submodule {
        /// Akar repo induk langsung.
        parent: PathBuf,
        /// Path relatif terhadap induk langsung.
        path: PathBuf,
        /// Hash di index induk saat selisih pointer dihitung.
        recorded: String,
        url: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepoState {
    /// Submodule terdaftar, tetapi isinya belum diambil.
    Uninitialized,
    Ready(RepoStatus),
    Failed(GitError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoNode {
    /// Akar repo ini (path absolut).
    pub path: PathBuf,
    pub kind: RepoKind,
    /// 0 untuk repo utama, 1 untuk submodule langsung, dan seterusnya.
    pub depth: usize,
    pub state: RepoState,
    /// `None` bila pointer sesuai, atau selisihnya tidak bisa dihitung.
    pub drift: Option<Drift>,
}

impl RepoNode {
    pub fn status(&self) -> Option<&RepoStatus> {
        match &self.state {
            RepoState::Ready(status) => Some(status),
            _ => None,
        }
    }

    /// Nama untuk daftar repo: nama folder, atau path di dalam induknya.
    pub fn name(&self) -> String {
        match &self.kind {
            RepoKind::Root => self
                .path
                .file_name()
                .unwrap_or(self.path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            RepoKind::Submodule { path, .. } => path.to_string_lossy().into_owned(),
        }
    }
}

/// Satu atau beberapa repo utama beserta seluruh submodule yang bersarang.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    /// Induk selalu tepat sebelum submodule-nya; indeks 0 adalah akar pertama.
    pub repos: Vec<RepoNode>,
}

/// Cari akar worktree tanpa membaca status atau submodule.
pub fn repository_root(folder: &Path) -> Result<PathBuf, GitError> {
    let output =
        git::read(folder, ["rev-parse", "--show-toplevel"]).map_err(|error| match error {
            GitError::Failed(message) if message.contains("not a git repository") => {
                GitError::NotARepository(folder.to_owned())
            }
            GitError::Failed(_) if !folder.is_dir() => GitError::NoFolder(folder.to_owned()),
            error => error,
        })?;
    Ok(path_from_bytes(
        output.strip_suffix(b"\n").unwrap_or(&output),
    ))
}

#[cfg(not(windows))]
use same_file::Handle as DirectoryId;

// Di Windows, handle terbuka ke .git menghalangi penggantian nama folder
// induknya. Simpan identitas yang sama dengan same-file, lalu tutup handle.
#[cfg(windows)]
#[derive(Debug, PartialEq, Eq)]
struct DirectoryId {
    volume: u64,
    index: u64,
}

#[cfg(windows)]
impl DirectoryId {
    fn from_path(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let handle = winapi_util::Handle::from_path_any(path)?;
        let info = winapi_util::file::information(&handle)?;
        Ok(Self {
            volume: info.volume_serial_number(),
            index: info.file_index(),
        })
    }
}

#[cfg(windows)]
impl std::hash::Hash for DirectoryId {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        // Pertahankan format hash Option<Key> milik same-file untuk
        // checkpoint Push yang sudah tersimpan sebelum pembaruan.
        Some((self.volume, self.index)).hash(state);
    }
}

/// Simpan identitas kedua direktori selama aksi menunggu. Path yang sama
/// bisa menunjuk ke repo baru atau ke gitdir worktree lain.
#[derive(Debug, Hash, PartialEq, Eq)]
pub struct WorktreeGuard {
    root: DirectoryId,
    git_dir: DirectoryId,
}

impl WorktreeGuard {
    pub fn capture(repo: &Path) -> Option<Self> {
        Some(Self {
            root: DirectoryId::from_path(repo).ok()?,
            git_dir: DirectoryId::from_path(git::directory(repo)).ok()?,
        })
    }

    pub(crate) fn same_directories(&self, repo: &Path) -> bool {
        Self::capture(repo).is_some_and(|now| now.root == self.root && now.git_dir == self.git_dir)
    }

    pub fn matches(&self, repo: &Path) -> bool {
        self.try_matches(repo).unwrap_or(false)
    }

    /// Pertahankan kesalahan program Git agar pemulihan dapat menawari
    /// pengguna pemeriksaan ulang tanpa mengulangi aksi.
    pub fn try_matches(&self, repo: &Path) -> Result<bool, GitError> {
        if !self.same_directories(repo) {
            return Ok(false);
        }
        let root = repository_root(repo)?;
        Ok(DirectoryId::from_path(root).is_ok_and(|actual| actual == self.root))
    }
}

impl Workspace {
    /// Buka proyek dari folder mana pun di dalam repo.
    pub fn open(folder: &Path) -> Result<Self, GitError> {
        Self::open_root(repository_root(folder)?)
    }

    fn open_root(root: PathBuf) -> Result<Self, GitError> {
        let mut repos = Vec::new();
        // Galat repo utama adalah galat seluruh proyek; galat submodule cukup
        // ditampilkan pada submodule tersebut.
        let status = RepoStatus::read(&root)?;
        scan(
            RepoNode {
                path: root,
                kind: RepoKind::Root,
                depth: 0,
                state: RepoState::Ready(status),
                drift: None,
            },
            &mut repos,
        );
        Ok(Self { repos })
    }

    /// Baca akar yang sudah disimpan. Dahulukan induk saat membaca agar
    /// submodule yang juga dipilih sendiri cukup dibaca satu kali.
    pub fn open_many(roots: &[PathBuf]) -> Result<Self, GitError> {
        if roots.is_empty() {
            return Err(GitError::Failed("Choose at least one repository.".into()));
        }
        let mut order = roots.iter().enumerate().collect::<Vec<_>>();
        order.sort_by_key(|(_, path)| path.components().count());
        let mut seen = HashSet::new();
        let mut groups = Vec::new();
        for (index, path) in order {
            if seen.contains(path) {
                continue;
            }
            // Bila .git dihapus, jangan sampai Git naik ke repo induk dan
            // menjalankan tindakan di tempat yang tidak dipilih.
            let result = if !path.is_absolute() || !path.is_dir() {
                Err(GitError::NoFolder(path.clone()))
            } else if !path.join(".git").exists() {
                Err(GitError::NotARepository(path.clone()))
            } else {
                repository_root(path).and_then(|root| {
                    if root == *path {
                        Self::open_root(root).map(|group| group.repos)
                    } else {
                        Err(GitError::Failed(format!("{} now points to a different repository. Add it again to confirm its location.", path.display())))
                    }
                })
            };
            let mut repos = result.unwrap_or_else(|error| {
                vec![RepoNode {
                    path: path.clone(),
                    kind: RepoKind::Root,
                    depth: 0,
                    state: RepoState::Failed(error),
                    drift: None,
                }]
            });
            repos.retain(|repo| seen.insert(repo.path.clone()));
            groups.push((index, repos));
        }
        groups.sort_by_key(|(index, _)| *index);
        Ok(Self {
            repos: groups.into_iter().flat_map(|(_, repos)| repos).collect(),
        })
    }

    /// Akar proyek pemilik repo ini, juga untuk submodule yang bersarang.
    pub fn root_for(&self, path: &Path) -> Option<&Path> {
        let index = self.repos.iter().position(|repo| repo.path == path)?;
        let root = self.repos[..=index]
            .iter()
            .rfind(|repo| repo.kind == RepoKind::Root)?;
        Some(&root.path)
    }

    pub fn root(&self) -> &RepoNode {
        &self.repos[0]
    }

    /// Repo yang punya commit untuk di-push, submodule lebih dulu dari
    /// induknya. Induk hanya berguna bagi orang lain bila commit submodule
    /// yang ditunjuknya sudah ada di remote.
    pub fn push_targets(&self) -> Vec<(&RepoNode, PushTarget)> {
        let mut found = self
            .repos
            .iter()
            .filter_map(|repo| {
                let branch = &repo.status()?.branch;
                let target = branch
                    .push_target()
                    .filter(|_| branch.outgoing.unwrap_or(branch.ahead) > 0)?;
                Some((repo, target))
            })
            .collect::<Vec<_>>();
        // Submodule selalu lebih dalam dari induknya; yang sejajar tetap
        // seurutan dengan daftarnya.
        found.sort_by_key(|(repo, _)| Reverse(repo.depth));
        found
    }

    /// Letak semua repo yang sudah punya isi, dimulai dari repo utama.
    pub fn folders(&self) -> Vec<PathBuf> {
        let repos = self.repos.iter();
        let repos = repos.filter(|repo| matches!(repo.state, RepoState::Ready(_)));
        repos.map(|repo| repo.path.clone()).collect()
    }

    pub fn find(&self, path: &Path) -> Option<&RepoNode> {
        self.repos.iter().find(|repo| repo.path == path)
    }
}

impl RepoNode {
    /// Ambil isi submodule yang belum di-init. Bisa mengakses jaringan.
    pub fn initialize(&self) -> Result<(), GitError> {
        let RepoKind::Submodule { parent, path, .. } = &self.kind else {
            return Ok(());
        };
        git::write(
            parent,
            [
                "submodule".as_ref(),
                "update".as_ref(),
                "--init".as_ref(),
                "--".as_ref(),
                path.as_os_str(),
            ],
            Vec::new(),
        )
    }
}

/// Tambahkan `node` dan semua turunannya ke `repos`, induk lebih dulu.
fn scan(mut node: RepoNode, repos: &mut Vec<RepoNode>) {
    let entries = match &node.state {
        RepoState::Ready(_) => submodule::list(&node.path),
        _ => Ok(Vec::new()),
    };
    let entries = match entries {
        Ok(entries) => entries,
        Err(error) => {
            node.state = RepoState::Failed(error);
            Vec::new()
        }
    };
    let (parent, depth) = (node.path.clone(), node.depth + 1);
    repos.push(node);
    for batch in entries.chunks(PARALLEL) {
        let scanned = thread::scope(|scope| {
            batch
                .iter()
                .map(|entry| {
                    let parent = &parent;
                    scope.spawn(move || {
                        let mut repos = Vec::new();
                        scan(submodule_node(parent, entry, depth), &mut repos);
                        repos
                    })
                })
                .collect::<Vec<_>>()
                .into_iter()
                .map(|thread| thread.join().expect("submodule scan panicked"))
                .collect::<Vec<_>>()
        });
        repos.extend(scanned.into_iter().flatten());
    }
}

fn submodule_node(parent: &Path, entry: &submodule::Entry, depth: usize) -> RepoNode {
    let path = parent.join(&entry.path);
    // Tanpa `.git`, git akan naik ke atas dan melaporkan status milik induk.
    let state = if !path.join(".git").exists() {
        RepoState::Uninitialized
    } else {
        match RepoStatus::read(&path) {
            Ok(status) => RepoState::Ready(status),
            Err(error) => RepoState::Failed(error),
        }
    };
    let drift = match &state {
        RepoState::Ready(status) => status
            .branch
            .oid
            .as_deref()
            .filter(|head| *head != entry.recorded)
            .and_then(|head| drift(&path, &entry.recorded, head)),
        _ => None,
    };
    RepoNode {
        path,
        kind: RepoKind::Submodule {
            parent: parent.to_owned(),
            path: entry.path.clone(),
            recorded: entry.recorded.clone(),
            url: entry.url.clone(),
        },
        depth,
        state,
        drift,
    }
}

/// `None` bila commit yang dicatat induk belum ada di clone lokal.
pub(crate) fn drift(repo: &Path, recorded: &str, head: &str) -> Option<Drift> {
    let range = format!("{recorded}...{head}");
    let output = git::read(repo, ["rev-list", "--left-right", "--count", &range, "--"]).ok()?;
    let text = String::from_utf8(output).ok()?;
    let mut counts = text.split_whitespace().map(str::parse);
    let behind = counts.next()?.ok()?;
    let ahead = counts.next()?.ok()?;
    Some(Drift { ahead, behind })
}
