//! Pemulihan hanya membuat ref baru. Reflog tidak menjamin objek masih ada.
use crate::{
    Commit,
    git::{self, GitError},
    history, ongoing,
};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct ReflogEntry {
    pub selector: String,
    pub operation: &'static str,
    pub commit: Commit,
}

/// Ambil waktu perpindahan ref dari %gD. Jangan tampilkan pesan mentah
/// karena pesan clone/fetch dapat berisi URL berkredensial.
pub fn reflog(repo: &Path) -> Result<Vec<ReflogEntry>, GitError> {
    let args = [
        "--walk-reflogs",
        "--all",
        "--max-count=150",
        "--date=format-local:%d %b %Y|%H:%M",
        "--format=%gD%x00%gs%x00%H%x00%P%x00%an%x00%ct%x7c%cd%x00%D%x00%s%x00",
        "--",
    ];
    let out = git::read(repo, history::LOG_OPTIONS.iter().chain(&args))?;
    let text = String::from_utf8_lossy(&out);
    let fields = text.split('\0').collect::<Vec<_>>();
    fields
        .chunks(9)
        .filter(|record| record.len() > 1)
        .map(|record| {
            let [selector, reason, commit @ ..] = record else {
                return Err(GitError::Unexpected("Invalid reflog entry.".into()));
            };
            let operation = match reason.split(':').next().unwrap_or("") {
                "reset" => "Reset",
                "commit (amend)" => "Amend",
                "commit" | "commit (initial)" | "commit (merge)" => "Commit",
                "checkout" => "Checkout",
                "rebase" | "rebase (finish)" => "Rebase",
                "branch" => "Branch",
                _ => "Ref update",
            };
            Ok(ReflogEntry {
                selector: selector.replace('|', " "),
                operation,
                commit: history::parse_commit(commit)?,
            })
        })
        .collect()
}

/// Branch yang dihapus kehilangan reflog sendiri. Simpan ujungnya untuk
/// riwayat sesi sebelum Git menghapus ref.
pub fn branch_tip(repo: &Path, name: &str) -> Result<Commit, GitError> {
    let reference = format!("refs/heads/{name}");
    git::read(repo, ["check-ref-format", &reference])?;
    history::commits(repo, &["--no-walk", &reference])?
        .pop()
        .ok_or_else(|| GitError::Failed("Branch no longer exists.".into()))
}

pub fn recover_branch(repo: &Path, oid: &str, name: &str) -> Result<(), GitError> {
    crate::file_history::check_oid(oid)?;
    ongoing::refuse(repo)?;
    if name.is_empty() || name.starts_with('-') || name == "HEAD" {
        return Err(GitError::Failed("Enter a new branch name.".into()));
    }
    git::read(repo, ["check-ref-format", &format!("refs/heads/{name}")])?;
    let head = git::read(repo, ["rev-parse", "--verify", "HEAD"])?;
    if head.trim_ascii().len() != oid.len() || !git::local_commits(repo, [oid, oid])?[0] {
        return Err(GitError::Failed(
            "This commit is no longer available locally. It may have expired.".into(),
        ));
    }
    git::write(repo, ["branch", "--no-track", "--", name, oid], Vec::new())
}
