use std::{
    fs::{self, FileType},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use crate::{
    git::{self, GitError},
    ongoing::Ongoing,
    paths::{path_bytes, path_from_bytes},
    remote::{PushConfig, PushTarget},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Head {
    Branch(String),
    Detached,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    pub head: Head,
    /// Commit pada HEAD; `None` bila repo belum punya commit.
    pub oid: Option<String>,
    /// Upstream dengan referensi lokal yang bisa dibandingkan.
    pub upstream: Option<String>,
    /// Upstream terkonfigurasi tanpa referensi lokal. Keadaan server belum diketahui.
    pub missing_upstream: Option<Box<str>>,
    pub has_remote: bool,
    pub push_config: PushConfig,
    /// Jumlah terhadap tujuan push, bila ref lokalnya tersedia.
    pub outgoing: Option<u32>,
    /// Jumlah commit yang belum di-push. Selalu 0 bila tidak ada tujuannya,
    /// yaitu saat HEAD terlepas atau repo tidak punya remote.
    pub ahead: u32,
    /// Jumlah commit upstream yang belum di-pull.
    pub behind: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpstreamPresence {
    Present,
    Absent,
    Unknown,
}

impl Branch {
    /// Periksa sisi fetch, yang bisa berbeda dari tujuan Push. Jangan
    /// mengubah referensi lokal atau menyimpulkan hasil dari kegagalan akses.
    pub fn check_upstream(&self, repo: &Path) -> Result<UpstreamPresence, GitError> {
        use UpstreamPresence::{Absent, Present, Unknown};
        let Head::Branch(name) = &self.head else {
            return Ok(Unknown);
        };
        if self.missing_upstream.is_none() || Self::read(repo)? != *self {
            return Ok(Unknown);
        }
        let local = format!("refs/heads/{name}");
        let output = git::read(
            repo,
            [
                "for-each-ref",
                "--format=%(upstream:remotename)%00%(upstream:remoteref)",
                "--",
                &local,
            ],
        )?;
        let Some((remote, reference)) = std::str::from_utf8(&output)
            .ok()
            .and_then(|s| s.trim_end().split_once('\0'))
        else {
            return Ok(Unknown);
        };
        if !reference.starts_with("refs/heads/")
            || !crate::remotes(repo)?
                .iter()
                .any(|entry| entry.name == remote)
        {
            return Ok(Unknown);
        }
        let Some(output) = git::remote_head(repo, remote, None, reference)? else {
            return Ok(Unknown);
        };
        if Self::read(repo)? != *self {
            return Ok(Unknown);
        }
        if output.is_empty() {
            return Ok(Absent);
        }
        let found = std::str::from_utf8(&output)
            .ok()
            .and_then(|s| s.trim_end().split_once('\t'))
            .is_some_and(|(oid, branch)| {
                branch == reference
                    && matches!(oid.len(), 40 | 64)
                    && oid.bytes().all(|b| b.is_ascii_hexdigit())
            });
        Ok(if found { Present } else { Unknown })
    }

    /// Seperti [`RepoStatus::read`], tanpa memeriksa file satu per satu.
    pub(crate) fn read(repo: &Path) -> Result<Self, GitError> {
        let mut branch = parse(&git::read(
            repo,
            [
                "status",
                "--porcelain=v2",
                "--branch",
                "-z",
                "--untracked-files=no",
                "--ignore-submodules=all",
            ],
        )?)?
        .branch;
        branch.complete(repo)?;
        Ok(branch)
    }

    /// Simpan konfigurasi yang berlaku saat tujuan ditinjau bersama status.
    fn complete(&mut self, repo: &Path) -> Result<(), GitError> {
        self.has_remote = self.upstream.is_some() || !git::read(repo, ["remote"])?.is_empty();
        if self.has_remote
            && self.oid.is_some()
            && let Head::Branch(branch) = &self.head
        {
            self.push_config = PushConfig::read(repo, branch)?;
            self.outgoing = self
                .push_config
                .outgoing(repo, self.upstream.as_deref(), self.ahead);
            if self.upstream.is_none() {
                self.ahead = git::count(repo, ["HEAD", "--not", "--remotes"])?;
            }
        } else {
            self.push_config.read_protection(repo)?;
        }
        Ok(())
    }

    pub fn is_detached(&self) -> bool {
        self.head == Head::Detached
    }

    /// Yang akan dikirim bila pengguna memilih push sekarang; `None` bila tidak
    /// ada branch atau commit-nya.
    pub fn push_target(&self) -> Option<PushTarget> {
        match (&self.head, &self.oid) {
            (Head::Branch(branch), Some(commit)) => Some(PushTarget {
                branch: branch.clone(),
                commit: commit.clone(),
                push_config: self.push_config.clone(),
            }),
            _ => None,
        }
    }

    /// Nama branch, atau hash pendek bila HEAD terlepas.
    pub fn label(&self) -> String {
        match &self.head {
            Head::Branch(name) => name.clone(),
            Head::Detached => self
                .oid
                .as_deref()
                .map_or("detached", |oid| oid.get(..7).unwrap_or(oid))
                .to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    TypeChanged,
    Untracked,
    Conflicted,
}

impl ChangeKind {
    pub(crate) fn from_code(code: u8) -> Result<Option<Self>, GitError> {
        Ok(Some(match code {
            b'.' => return Ok(None),
            b'A' => Self::Added,
            b'M' => Self::Modified,
            b'D' => Self::Deleted,
            b'R' => Self::Renamed,
            b'C' => Self::Copied,
            b'T' => Self::TypeChanged,
            _ => {
                return Err(GitError::Unexpected(format!(
                    "status code '{}'",
                    code as char
                )));
            }
        }))
    }
}

/// Penanda isi sebuah file saat status dibaca, untuk mengenali perubahan
/// sesudahnya yang belum terlihat pengguna.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Mode dan hash isinya di area stage.
    staged: Option<String>,
    /// Waktu ubah, ukuran, dan jenisnya di folder kerja; `None` bila tidak ada.
    file: Option<(Option<SystemTime>, u64, FileType)>,
    /// Isi file biasa atau target symlink. Jangan ikuti symlink keluar repo.
    pub(crate) content: Option<[u8; 32]>,
}

impl Snapshot {
    /// Identitas index dan metadata file yang dibaca bersama status.
    pub fn review_stamp(&self) -> String {
        let mut stamp = self.staged.clone().unwrap_or_default();
        if let Some((modified, size, kind)) = &self.file {
            let nanos = modified
                .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos());
            stamp.push_str(&format!(":{nanos:?}:{size}:{}", kind.is_symlink()));
        }
        if let Some(digest) = self.content {
            use std::fmt::Write;
            for byte in digest {
                let _ = write!(stamp, "{byte:02x}");
            }
        }
        stamp
    }

    fn look(&mut self, path: &Path) {
        use sha2::{Digest, Sha256};
        use std::io::Read;
        self.file = fs::symlink_metadata(path)
            .ok()
            .map(|file| (file.modified().ok(), file.len(), file.file_type()));
        self.content = self.file.and_then(|(_, len, kind)| {
            if kind.is_symlink() {
                let target = fs::read_link(path).ok()?;
                return Some(Sha256::digest(target.as_os_str().as_encoded_bytes()).into());
            }
            if !kind.is_file() {
                return None;
            }
            let mut file = fs::File::open(path).ok()?;
            let mut hash = Sha256::new();
            let mut buffer = [0; 16384];
            let mut read = 0;
            loop {
                let count = file.read(&mut buffer).ok()?;
                if count == 0 {
                    return (read == len).then(|| hash.finalize().into());
                }
                read += count as u64;
                if read > len {
                    return None;
                }
                hash.update(&buffer[..count]);
            }
        });
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// Relatif terhadap akar repo.
    pub path: PathBuf,
    pub kind: ChangeKind,
    /// Path asal untuk rename dan copy.
    pub original: Option<PathBuf>,
    /// Benar bila entri ini pointer submodule, bukan file.
    pub is_submodule: bool,
    /// Lengkap hanya untuk yang belum di-stage.
    pub snapshot: Snapshot,
}

impl Change {
    /// Filenya belum ada di area stage maupun di commit, jadi tidak ada versi
    /// lama untuk dikembalikan.
    pub fn is_created(&self) -> bool {
        matches!(
            self.kind,
            ChangeKind::Untracked | ChangeKind::Added | ChangeKind::Copied
        )
    }

    /// Bisa dibuang selama belum di-stage. Pointer submodule dipindahkan
    /// dengan cara lain, folder yang ternyata repo git sendiri terlalu berharga
    /// untuk dibuang dari sini, dan nama yang tidak terbaca utuh bisa menunjuk
    /// ke file lain.
    pub fn can_discard(&self) -> bool {
        !self.is_submodule
            && !matches!(self.kind, ChangeKind::Conflicted | ChangeKind::Renamed)
            && path_bytes(&self.path).is_ok_and(|path| !path.ends_with(b"/"))
    }
}

/// Kelompok tempat sebuah perubahan berada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Area {
    Conflicts,
    Staged,
    Unstaged,
}

/// Git memperhitungkan includeIf, konfigurasi worktree dan environment.
/// Hilangkan waktu yang berubah setiap detik sebelum membandingkan identitas.
pub fn effective_identity(repo: &Path) -> Option<String> {
    let read = |name: &str| {
        let output = git::read(repo, ["var", name]).ok()?;
        let text = std::str::from_utf8(&output).ok()?.trim_end();
        let identity = text.rsplitn(3, ' ').nth(2)?;
        (identity.ends_with('>') && !identity.contains(['\n', '\r'])).then(|| identity.to_owned())
    };
    let author = read("GIT_AUTHOR_IDENT")?;
    let committer = read("GIT_COMMITTER_IDENT")?;
    Some(if author == committer {
        author
    } else {
        format!("{author} · committed by {committer}")
    })
}

/// Isi `git status`, dikelompokkan seperti area stage di UI. File yang
/// di-stage lalu diubah lagi muncul di `staged` dan `unstaged`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoStatus {
    pub branch: Branch,
    pub identity: Option<std::sync::Arc<String>>,
    pub conflicts: Vec<Change>,
    pub staged: Vec<Change>,
    pub unstaged: Vec<Change>,
    /// Merge, rebase, atau sejenisnya yang belum selesai. Hasilnya bisa saja
    /// sama persis dengan commit terakhir, jadi tidak terlihat dari perubahan.
    pub ongoing: Option<Ongoing>,
    /// Kunci area stage yang tertinggal, biasanya karena git atau komputer
    /// berhenti mendadak. Selama ada, git menolak semua perubahan.
    pub lock: Option<PathBuf>,
}

/// Berbeda dari peringatan lock lama, pemulihan harus memastikan kunci
/// sudah hilang, termasuk kunci yang baru dibuat.
pub fn index_is_unlocked(repo: &Path) -> bool {
    matches!(
        git::directory(repo).join("index.lock").try_exists(),
        Ok(false)
    )
}

impl RepoStatus {
    /// Periksa satu repo tanpa memindai anak atau naik ke induknya bila .git hilang.
    pub fn read_at_root(repo: &Path) -> Result<Self, GitError> {
        let root = crate::repository_root(repo)?;
        if root != repo && !same_file::is_same_file(&root, repo).unwrap_or(false) {
            return Err(GitError::Failed(
                "Repository root changed. Refresh and review the changes again.".into(),
            ));
        }
        Self::read(repo)
    }

    pub fn changes(&self, area: Area) -> &[Change] {
        match area {
            Area::Conflicts => &self.conflicts,
            Area::Staged => &self.staged,
            Area::Unstaged => &self.unstaged,
        }
    }

    /// Tidak ada yang bisa di-commit atau di-stage.
    pub fn is_clean(&self) -> bool {
        self.change_count() == 0 && self.ongoing.is_none()
    }

    /// Hitung tiap path sekali untuk ringkasan repo. File atau pointer
    /// submodule yang sebagian di-stage tetap punya dua baris di Changes.
    pub fn changed_path_count(&self) -> usize {
        self.conflicts
            .iter()
            .chain(&self.staged)
            .chain(&self.unstaged)
            .map(|change| &change.path)
            .collect::<std::collections::HashSet<_>>()
            .len()
    }

    pub fn change_count(&self) -> usize {
        self.conflicts.len() + self.staged.len() + self.unstaged.len()
    }

    pub(crate) fn read(repo: &Path) -> Result<Self, GitError> {
        let mut status = parse(&git::read(
            repo,
            [
                "status",
                "--porcelain=v2",
                "--branch",
                "-z",
                "--untracked-files=all",
                // Isi submodule yang kotor ditampilkan di submodule itu
                // sendiri. Di induk cukup pointer-nya, satu-satunya bagian
                // yang memang bisa di-stage.
                "--ignore-submodules=dirty",
            ],
        )?)?;
        for change in &mut status.unstaged {
            change.snapshot.look(&repo.join(&change.path));
        }
        status.branch.complete(repo)?;
        status.identity = effective_identity(repo).map(std::sync::Arc::new);
        status.ongoing = Ongoing::read(repo);
        status.lock = leftover_lock(repo);
        Ok(status)
    }
}

/// Git biasanya memegang kunci ini jauh lebih singkat. Yang lebih baru dari
/// batasnya kemungkinan besar milik git yang masih bekerja.
fn leftover_lock(repo: &Path) -> Option<PathBuf> {
    const USUAL: Duration = Duration::from_secs(10);
    let lock = git::directory(repo).join("index.lock");
    let age = fs::metadata(&lock).ok()?.modified().ok()?.elapsed().ok()?;
    (age > USUAL).then_some(lock)
}

fn parse(output: &[u8]) -> Result<RepoStatus, GitError> {
    let mut status = RepoStatus {
        identity: None,
        branch: Branch {
            head: Head::Detached,
            oid: None,
            upstream: None,
            missing_upstream: None,
            has_remote: false,
            push_config: PushConfig::default(),
            outgoing: None,
            ahead: 0,
            behind: 0,
        },
        conflicts: Vec::new(),
        staged: Vec::new(),
        unstaged: Vec::new(),
        ongoing: None,
        lock: None,
    };
    // Tanpa branch.ab, Git tidak punya pembanding lokal untuk upstream.
    let mut comparable = false;
    let mut records = output.split(|byte| *byte == 0);
    while let Some(record) = records.next() {
        match record.first() {
            None => {}
            Some(b'#') => {
                comparable |= record.starts_with(b"# branch.ab ");
                parse_header(record, &mut status.branch);
            }
            // 1 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <path>
            Some(b'1') => push(&mut status, record, 9, None)?,
            // 2 <XY> <sub> <mH> <mI> <mW> <hH> <hI> <Xscore> <path>\0<asal>
            Some(b'2') => {
                let original = records.next().ok_or_else(|| {
                    GitError::Unexpected("rename without its original path".into())
                })?;
                push(&mut status, record, 10, Some(path_from_bytes(original)))?;
            }
            // u <XY> <sub> <m1> <m2> <m3> <mW> <h1> <h2> <h3> <path>
            Some(b'u') => {
                let fields = fields(record, 11)?;
                status.conflicts.push(Change {
                    path: path_from_bytes(fields[10]),
                    kind: ChangeKind::Conflicted,
                    original: None,
                    is_submodule: fields[2].first() == Some(&b'S'),
                    snapshot: Snapshot::default(),
                });
            }
            Some(b'?') => status.unstaged.push(Change {
                path: path_from_bytes(record.get(2..).unwrap_or_default()),
                kind: ChangeKind::Untracked,
                original: None,
                is_submodule: false,
                snapshot: Snapshot::default(),
            }),
            Some(_) => {
                return Err(GitError::Unexpected(
                    String::from_utf8_lossy(record).into_owned(),
                ));
            }
        }
    }
    status.branch.missing_upstream = status
        .branch
        .upstream
        .take_if(|_| !comparable)
        .map(String::into_boxed_str);
    Ok(status)
}

fn parse_header(record: &[u8], branch: &mut Branch) {
    let text = String::from_utf8_lossy(record);
    let Some((key, value)) = text.trim_start_matches("# ").split_once(' ') else {
        return;
    };
    match key {
        "branch.oid" if value != "(initial)" => branch.oid = Some(value.to_owned()),
        "branch.head" if value != "(detached)" => branch.head = Head::Branch(value.to_owned()),
        "branch.upstream" => branch.upstream = Some(value.to_owned()),
        "branch.ab" => {
            for part in value.split(' ') {
                if let Some(ahead) = part.strip_prefix('+') {
                    branch.ahead = ahead.parse().unwrap_or(0);
                } else if let Some(behind) = part.strip_prefix('-') {
                    branch.behind = behind.parse().unwrap_or(0);
                }
            }
        }
        _ => {}
    }
}

/// Pecah record menjadi tepat `count` kolom; kolom terakhir adalah path, yang
/// boleh berisi spasi.
fn fields(record: &[u8], count: usize) -> Result<Vec<&[u8]>, GitError> {
    let fields = record
        .splitn(count, |byte| *byte == b' ')
        .collect::<Vec<_>>();
    if fields.len() != count || fields[1].len() != 2 {
        return Err(GitError::Unexpected(
            String::from_utf8_lossy(record).into_owned(),
        ));
    }
    Ok(fields)
}

fn push(
    status: &mut RepoStatus,
    record: &[u8],
    count: usize,
    original: Option<PathBuf>,
) -> Result<(), GitError> {
    let fields = fields(record, count)?;
    let path = path_from_bytes(fields[count - 1]);
    let is_submodule = fields[2].first() == Some(&b'S');
    let staged = format!(
        "{}:{}",
        String::from_utf8_lossy(fields[4]),
        String::from_utf8_lossy(fields[7])
    );
    let sides = [
        (fields[1][0], &mut status.staged),
        (fields[1][1], &mut status.unstaged),
    ];
    for (code, list) in sides {
        let Some(kind) = ChangeKind::from_code(code)? else {
            continue;
        };
        list.push(Change {
            path: path.clone(),
            kind,
            original: matches!(kind, ChangeKind::Renamed | ChangeKind::Copied)
                .then(|| original.clone())
                .flatten(),
            is_submodule,
            snapshot: Snapshot {
                staged: Some(staged.clone()),
                ..Snapshot::default()
            },
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OID: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn groups_changes_and_keeps_spaces_in_paths() {
        let output = format!(
            "# branch.oid {OID}\0# branch.head main\0# branch.upstream origin/main\0\
             # branch.ab +2 -3\0\
             1 MM N... 100644 100644 100644 {OID} {OID} src/two words.rs\0\
             2 R. N... 100644 100644 100644 {OID} {OID} R100 new.rs\0old.rs\0\
             1 .M SC.. 160000 160000 160000 {OID} {OID} libs/auth\0\
             u UU N... 100644 100644 100644 100644 {OID} {OID} {OID} conflict.rs\0\
             ? new notes.txt\0"
        );
        let status = parse(output.as_bytes()).unwrap();

        assert_eq!(status.branch.label(), "main");
        assert_eq!(status.branch.upstream.as_deref(), Some("origin/main"));
        assert_eq!((status.branch.ahead, status.branch.behind), (2, 3));

        let paths = |changes: &[Change]| {
            changes
                .iter()
                .map(|change| (change.path.to_string_lossy().into_owned(), change.kind))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            paths(&status.staged),
            [
                ("src/two words.rs".into(), ChangeKind::Modified),
                ("new.rs".into(), ChangeKind::Renamed),
            ]
        );
        assert_eq!(status.staged[1].original, Some("old.rs".into()));
        assert_eq!(
            paths(&status.unstaged),
            [
                ("src/two words.rs".into(), ChangeKind::Modified),
                ("libs/auth".into(), ChangeKind::Modified),
                ("new notes.txt".into(), ChangeKind::Untracked),
            ]
        );
        assert!(status.unstaged[1].is_submodule);
        assert_eq!(
            paths(&status.conflicts),
            [("conflict.rs".into(), ChangeKind::Conflicted)]
        );
        assert_eq!(status.change_count(), 6);
        assert_eq!(status.changed_path_count(), 5);
    }

    #[test]
    fn detached_and_unborn_heads_are_distinct() {
        let detached = format!("# branch.oid {OID}\0# branch.head (detached)\0");
        let branch = parse(detached.as_bytes()).unwrap().branch;
        assert!(branch.is_detached());
        assert_eq!(branch.label(), "0123456");

        let branch = parse(b"# branch.oid (initial)\0# branch.head main\0")
            .unwrap()
            .branch;
        assert!(!branch.is_detached());
        assert_eq!(branch.oid, None);
        assert_eq!(branch.label(), "main");
    }

    #[test]
    fn malformed_records_are_errors_instead_of_missing_files() {
        for output in [&b"1 M. N...\0"[..], b"x what is this\0", b"2 R. N...\0"] {
            assert!(parse(output).is_err());
        }
    }
}
