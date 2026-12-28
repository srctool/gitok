use std::{ffi::OsStr, fs, path::Path};

use crate::{
    git::{self, GitError},
    history::Commit,
    status::{Area, Change, ChangeKind},
};

/// Patch yang lebih besar dari ini hampir pasti file buatan mesin, dan terlalu
/// berat untuk ditampilkan.
const LIMIT: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Diff {
    /// Patch git. Kosong bila isinya ternyata sama.
    Patch(String),
    TooLarge,
}

/// Hanya untuk tampilan. Patch untuk stage dan discard tetap memakai
/// konteks standar dan menyertakan seluruh perubahan spasi.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiffOptions {
    pub ignore_whitespace: bool,
    pub context: DiffContext,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiffContext {
    #[default]
    Standard,
    Expanded,
    Full,
}

/// Perubahan satu file:
/// - di area stage: dibandingkan dengan commit terakhir;
/// - belum di-stage: dibandingkan dengan area stage;
/// - bentrok: dibandingkan dengan versi branch ini.
pub fn diff(repo: &Path, area: Area, change: &Change) -> Result<Diff, GitError> {
    raw(repo, area, change).map(Diff::new)
}

/// Patch untuk [`diff`] apa adanya; `None` bila terlalu besar.
pub(crate) fn raw(repo: &Path, area: Area, change: &Change) -> Result<Option<Vec<u8>>, GitError> {
    raw_with(repo, area, change, DiffOptions::default())
}

impl DiffOptions {
    pub fn changes(self, repo: &Path, area: Area, change: &Change) -> Result<Diff, GitError> {
        raw_with(repo, area, change, self).map(Diff::new)
    }

    pub fn comparison(
        self,
        repo: &Path,
        pair: &crate::Comparison,
        change: &Change,
    ) -> Result<Diff, GitError> {
        read_with(
            repo,
            &["diff-tree", "-r", &pair.before().oid, &pair.after().oid],
            change,
            self,
        )
        .map(Diff::new)
    }
}

fn raw_with(
    repo: &Path,
    area: Area,
    change: &Change,
    display: DiffOptions,
) -> Result<Option<Vec<u8>>, GitError> {
    let untracked = change.kind == ChangeKind::Untracked;
    if untracked
        && area == Area::Unstaged
        && let Ok(target) = fs::read_link(repo.join(&change.path))
    {
        return Ok(Some(new_symlink(&change.path, &target)));
    }
    let command: &[&str] = match area {
        Area::Conflicts => &["diff", "--ours"],
        Area::Staged => &["diff", "--cached"],
        Area::Unstaged if untracked => &["diff", "--no-index"],
        Area::Unstaged => &["diff"],
    };
    read_with(repo, command, change, display)
}

/// Patch untuk symlink baru, sama seperti buatan git. `git diff --no-index`
/// mengikuti symlink yang menunjuk ke folder lalu gagal. Namanya tidak dikutip,
/// karena file baru tidak punya bagian yang bisa di-stage.
fn new_symlink(path: &Path, target: &Path) -> Vec<u8> {
    let (path, target) = (path.display(), target.display());
    format!(
        "diff --git a/{path} b/{path}\nnew file mode 120000\n--- /dev/null\n+++ b/{path}\n\
         @@ -0,0 +1 @@\n+{target}\n\\ No newline at end of file\n"
    )
    .into_bytes()
}

/// Perubahan satu file di sebuah commit atau stash.
pub fn commit_diff(repo: &Path, commit: &Commit, change: &Change) -> Result<Diff, GitError> {
    DiffOptions::default().commit(repo, commit, change)
}

impl DiffOptions {
    pub fn commit(self, repo: &Path, commit: &Commit, change: &Change) -> Result<Diff, GitError> {
        let mut command = vec!["diff-tree", "-r"];
        match commit.untracked() {
            // Hanya ada di stash, dan disimpan di commit tersendiri.
            Some(oid) if change.kind == ChangeKind::Untracked => {
                command.extend(["--root", "--no-commit-id", oid]);
            }
            _ => command.extend(commit.range()),
        }
        read_with(repo, &command, change, self).map(Diff::new)
    }
}

/// Perbedaan antara dua tree atau commit, dipotong supaya muat dibaca agent.
/// Jatah dibagi per file: yang kecil utuh, dan yang besar tidak menghabiskan
/// tempat untuk yang lain.
pub(crate) fn excerpt(repo: &Path, before: &str, after: &str) -> Result<String, GitError> {
    /// Batas yang dibaca dari git, sebelum dipotong.
    const READ: usize = 16 * 1024 * 1024;
    const TOTAL: usize = 64 * 1024;
    const PER_FILE: usize = 8 * 1024;

    let arguments = options(&["diff-tree", "-r", before, after], DiffOptions::default());
    let (output, is_all) = git::read_start(repo, arguments, READ, false)?;
    let mut text = cut(&String::from_utf8_lossy(&output), TOTAL, PER_FILE);
    if !is_all {
        text.push_str("[the remaining files are not shown]\n");
    }
    Ok(text)
}

fn cut(patch: &str, total: usize, per_file: usize) -> String {
    const HEADER: &str = "diff --git ";
    // Di dalam sebuah patch, setiap baris isi diawali spasi, `+`, atau `-`.
    let starts = patch.match_indices(HEADER).map(|(start, _)| start);
    let starts = starts.filter(|start| *start == 0 || patch[..*start].ends_with('\n'));
    let mut starts = starts.collect::<Vec<_>>();
    starts.push(patch.len());
    let files = starts.windows(2).map(|part| &patch[part[0]..part[1]]);
    let files = files.collect::<Vec<_>>();

    let mut smallest = (0..files.len()).collect::<Vec<_>>();
    smallest.sort_by_key(|index| files[*index].len());
    let mut left = total;
    let mut lengths = vec![0; files.len()];
    for (done, index) in smallest.into_iter().enumerate() {
        let share = left / (files.len() - done);
        let length = files[index].len().min(per_file).min(share);
        lengths[index] = files[index].floor_char_boundary(length);
        left -= lengths[index];
    }
    let mut text = String::new();
    for (file, length) in files.into_iter().zip(lengths) {
        text.push_str(&file[..length]);
        if length < file.len() {
            text.push_str("\n[the rest of this file is not shown]\n");
        }
    }
    text
}

/// `command` dengan bentuk patch yang tidak dipengaruhi konfigurasi pengguna.
/// Yang sesudahnya dianggap path.
fn options<'a>(command: &[&'a str], display: DiffOptions) -> Vec<&'a OsStr> {
    let context = match display.context {
        DiffContext::Standard => "--unified=3",
        DiffContext::Expanded => "--unified=20",
        // Tidak ada patch yang muat bila jumlah baris melebihi batas byte.
        DiffContext::Full => "--unified=4194304",
    };
    [
        "--literal-pathspecs",
        "-c",
        "core.quotePath=false",
        "-c",
        "diff.suppressBlankEmpty=false",
    ]
    .iter()
    .chain(command)
    .chain(display.ignore_whitespace.then_some(&"--ignore-all-space"))
    .chain(&[
        "--patch",
        context,
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--find-renames",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "--",
    ])
    .map(|argument| OsStr::new(*argument))
    .collect()
}

pub(crate) fn read(
    repo: &Path,
    command: &[&str],
    change: &Change,
) -> Result<Option<Vec<u8>>, GitError> {
    read_with(repo, command, change, DiffOptions::default())
}

fn read_with(
    repo: &Path,
    command: &[&str],
    change: &Change,
    display: DiffOptions,
) -> Result<Option<Vec<u8>>, GitError> {
    // Git belum mengenal filenya, jadi dibandingkan dengan file kosong.
    let untracked = command.contains(&"--no-index");
    let mut arguments = options(command, display);
    if untracked {
        // Dikenali git sebagai teks di semua OS, termasuk Windows.
        arguments.push("/dev/null".as_ref());
    }
    arguments.extend(change.original.as_deref().map(Path::as_os_str));
    arguments.push(change.path.as_os_str());

    // `--no-index` keluar dengan kode 1 bila kedua file berbeda.
    git::read_up_to(repo, arguments, LIMIT, untracked)
}

impl Diff {
    fn new(output: Option<Vec<u8>>) -> Self {
        let Some(output) = output else {
            return Self::TooLarge;
        };
        let text = String::from_utf8_lossy(&output);
        // Baris ini mendahului patch file yang bentrok.
        let patch = match text.strip_prefix("* Unmerged path ") {
            Some(rest) => rest.split_once('\n').map_or("", |(_, patch)| patch),
            None => &text,
        };
        Self::Patch(patch.to_owned())
    }
}

impl crate::Comparison {
    pub fn diff(&self, repo: &Path, change: &Change) -> Result<Diff, GitError> {
        DiffOptions::default().comparison(repo, self, change)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_huge_file_does_not_crowd_out_the_others() {
        let file = |name: &str, line: &str, count: usize| {
            format!("diff --git a/{name} b/{name}\n{}", line.repeat(count))
        };
        let small = file("small", "+diff --git a/x b/x\n", 2);
        let patch = [
            &file("big", "+é\n", 5000),
            &*small,
            &file("medium", "+b\n", 200),
        ]
        .concat();

        assert_eq!(cut(&patch, 1 << 20, 1 << 20), patch);
        let text = cut(&patch, 1000, 600);
        assert!(text.contains(&small), "{text}");
        assert!(
            text.contains("b/big") && text.contains("b/medium"),
            "{text}"
        );
        assert_eq!(
            text.matches("[the rest of this file is not shown]").count(),
            2
        );
        assert!(text.len() < 1100, "{}", text.len());
        assert_eq!(cut("", 1000, 600), "");
    }
}
