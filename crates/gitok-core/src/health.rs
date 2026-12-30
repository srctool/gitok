//! Diagnosis operasi yang terhenti. Simpan konteks sebelum menulis, lalu
//! periksa worktree yang sama. Pemeriksaan lokal tidak menghubungi server.
mod access;
pub use access::AccessProblem;
use std::path::{Path, PathBuf};

use crate::{
    Branch, GitError, Head, Ongoing, PushCheckpoint, PushReceipt, PushTarget, RepoStatus,
    WorktreeGuard, redact_diagnostic,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileProgress {
    pub completed: usize,
    pub remaining: usize,
    pub unverified: usize,
}

/// Dibedakan dari status keseluruhan rangkaian. Push terakhir bisa belum
/// pasti meskipun beberapa langkah sebelumnya selesai.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    NotStarted,
    Partial,
    Unknown,
    NotApplied,
    Confirmed,
}

#[derive(Clone, Copy, Debug)]
pub enum CommandResult<'a> {
    /// Ditolak oleh pemeriksaan sebelum eksekusi.
    Blocked(&'a GitError),
    Failed(&'a GitError),
    Interrupted,
}

/// Gejala diurutkan menurut hambatan pada operasi aktif. Referensi lokal
/// yang hilang bukan bukti bahwa branch di server juga hilang.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Issue {
    WorktreeChanged,
    StatusUnavailable(String),
    Ongoing(Ongoing),
    Conflicts(usize),
    IndexLocked,
    HeadChanged,
    MissingTrackingRef(String),
    Diverged {
        upstream: String,
        ahead: u32,
        behind: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnosis {
    pub repo: PathBuf,
    pub head: Head,
    pub commit: Option<String>,
    pub upstream: Option<String>,
    pub push: Option<PushCheckpoint>,
    pub receipt: Option<PushReceipt>,
    pub outcome: Outcome,
    pub completed_steps: usize,
    pub files: Option<FileProgress>,
    pub issues: Vec<Issue>,
    pub access: Option<AccessProblem>,
    pub detail: Option<String>,
}

impl Diagnosis {
    pub fn overall(&self) -> Outcome {
        if self.completed_steps > 0 && self.outcome != Outcome::Confirmed {
            Outcome::Partial
        } else {
            self.outcome
        }
    }
}

pub struct OperationContext {
    repo: PathBuf,
    worktree: Option<WorktreeGuard>,
    head: Head,
    commit: Option<String>,
    upstream: Option<String>,
    push: Option<PushCheckpoint>,
}

impl OperationContext {
    /// Gunakan target eksplisit untuk Push once atau Push dalam sebuah rencana.
    pub fn capture(repo: &Path, branch: &Branch, push: Option<&PushTarget>) -> Self {
        Self {
            repo: repo.to_owned(),
            worktree: WorktreeGuard::capture(repo),
            head: branch.head.clone(),
            commit: branch.oid.clone(),
            upstream: branch
                .upstream
                .clone()
                .or_else(|| branch.missing_upstream.as_deref().map(str::to_owned)),
            push: push.and_then(PushCheckpoint::capture),
        }
    }

    /// Konfirmasi konteks dari worker sebelum menerbitkan diagnosis.
    /// Tujuan Push once tidak boleh diganti dengan tujuan default saat ini.
    pub fn is_current(&self) -> bool {
        self.matches()
            && self
                .push
                .as_ref()
                .is_none_or(|push| push.restore(&self.repo).is_some())
    }

    fn matches(&self) -> bool {
        self.worktree
            .as_ref()
            .is_some_and(|guard| guard.same_directories(&self.repo))
    }

    /// Tidak menyimpulkan keberhasilan atau penolakan dari teks stderr.
    pub fn diagnose(&self, result: CommandResult<'_>, completed_steps: usize) -> Diagnosis {
        let mut files = None;
        let (outcome, error) = match result {
            CommandResult::Blocked(error) => (Outcome::NotStarted, Some(error)),
            CommandResult::Interrupted => (Outcome::Unknown, None),
            CommandResult::Failed(error) => {
                let state = match error {
                    GitError::NotInstalled
                    | GitError::Unavailable(_)
                    | GitError::WouldOverwrite { .. } => Outcome::NotStarted,
                    GitError::WriteFailed {
                        files: progress, ..
                    } => {
                        files = Some(*progress);
                        match (progress.completed, progress.remaining, progress.unverified) {
                            (0, _, 0) => Outcome::NotApplied,
                            (0, _, _) => Outcome::Unknown,
                            // Keadaan file saja tidak membuktikan semua tahap selesai.
                            (_, 0, 0) => Outcome::Unknown,
                            _ => Outcome::Partial,
                        }
                    }
                    _ => Outcome::Unknown,
                };
                (state, Some(error))
            }
        };
        Diagnosis {
            repo: self.repo.clone(),
            head: self.head.clone(),
            commit: self.commit.clone(),
            upstream: self.upstream.clone(),
            push: self.push.clone(),
            receipt: None,
            outcome,
            completed_steps,
            files,
            issues: self.issues(),
            access: error.and_then(GitError::access_problem),
            detail: error.map(|e| redact_diagnostic(&e.to_string())),
        }
    }

    /// Hanya atas permintaan pengguna. Baca tujuan yang direkam, tanpa
    /// mengulangi operasi atau mengubah referensi tracking.
    pub fn check_push(&self, completed_steps: usize) -> Diagnosis {
        let mut report = self.diagnose(CommandResult::Interrupted, completed_steps);
        let receipt = match &self.push {
            Some(push) if self.matches() => push.verify(&self.repo),
            _ => PushReceipt::Unknown,
        };
        let receipt = if self.matches() {
            receipt
        } else {
            report.issues = vec![Issue::WorktreeChanged];
            PushReceipt::Unknown
        };
        report.outcome = match receipt {
            PushReceipt::Found => Outcome::Confirmed,
            PushReceipt::BranchMissing | PushReceipt::Missing => Outcome::NotApplied,
            PushReceipt::Unknown => Outcome::Unknown,
        };
        report.receipt = Some(receipt);
        report
    }

    fn issues(&self) -> Vec<Issue> {
        if !self.matches() {
            return vec![Issue::WorktreeChanged];
        }
        let status = RepoStatus::read_at_root(&self.repo);
        if !self.matches() {
            return vec![Issue::WorktreeChanged];
        }
        let status = match status {
            Ok(status) => status,
            Err(error) => {
                return vec![Issue::StatusUnavailable(redact_diagnostic(
                    &error.to_string(),
                ))];
            }
        };
        status.ordered_issues(
            status.lock.is_some() || !crate::index_is_unlocked(&self.repo),
            status.branch.head != self.head || status.branch.oid != self.commit,
        )
    }
}

impl RepoStatus {
    /// Ringkasan dari status yang sudah dibaca. Tidak menjalankan Git.
    pub fn health_issues(&self) -> Vec<Issue> {
        self.ordered_issues(self.lock.is_some(), false)
    }

    fn ordered_issues(&self, locked: bool, head_changed: bool) -> Vec<Issue> {
        let mut issues = self.active_issues().collect::<Vec<_>>();
        if locked {
            issues.push(Issue::IndexLocked);
        }
        if head_changed {
            issues.push(Issue::HeadChanged);
        }
        let branch = &self.branch;
        if let Some(missing) = &branch.missing_upstream {
            issues.push(Issue::MissingTrackingRef(missing.to_string()));
        } else if let Some(upstream) = &branch.upstream
            && branch.ahead > 0
            && branch.behind > 0
        {
            issues.push(Issue::Diverged {
                upstream: upstream.clone(),
                ahead: branch.ahead,
                behind: branch.behind,
            });
        }
        issues
    }

    /// Urutan yang sama untuk diagnosis dan tampilan. Gunakan status yang
    /// sudah dibaca agar menggambar jendela tidak menjalankan perintah Git.
    pub fn active_issues(&self) -> impl Iterator<Item = Issue> {
        self.ongoing
            .map(Issue::Ongoing)
            .into_iter()
            .chain((!self.conflicts.is_empty()).then_some(Issue::Conflicts(self.conflicts.len())))
    }
}
