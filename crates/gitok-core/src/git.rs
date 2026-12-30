pub(crate) mod console;
mod diagnostics;
mod signature;
pub use diagnostics::redact as redact_diagnostic;
pub use signature::{Signature, SignatureProblem, verify_signature};

use std::{
    ffi::OsStr,
    fmt, fs,
    io::{ErrorKind, Read as _},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{Mutex, OnceLock},
    thread,
    time::Duration,
};

use crate::{cancel::Cancel, environment, paths::path_from_bytes, process};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitError {
    /// Tidak ada program `git` di PATH.
    NotInstalled,
    /// Program `git` ada tetapi tidak bisa dijalankan.
    Unavailable(String),
    /// Folder yang dibuka bukan bagian dari repo git.
    NotARepository(PathBuf),
    /// Folder yang dibuka tidak ada, atau tidak bisa dijangkau.
    NoFolder(PathBuf),
    /// Git berjalan tetapi gagal; isinya pesan dari git.
    Failed(String),
    /// Hasil pembacaan ulang per file setelah operasi gagal.
    WriteFailed {
        detail: String,
        files: crate::health::FileProgress,
    },
    /// Kandidat dari simulasi Git. UI hanya membuka entri status yang cocok.
    WouldOverwrite { path: PathBuf, destination: String },
    /// Dihentikan atas permintaan pengguna; isinya akibat yang perlu diketahui.
    Cancelled(&'static str),
    /// Keluaran git tidak sesuai format yang diharapkan.
    Unexpected(String),
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled => f.write_str(
                "Git was not found on this computer. Install it, then select Check again.",
            ),
            Self::Unavailable(reason) => write!(f, "Git could not be started: {reason}"),
            Self::NotARepository(path) => {
                write!(f, "{} is not a git repository.", path.display())
            }
            Self::NoFolder(path) => write!(
                f,
                "{} was not found. It may have been moved, renamed, or deleted, or its disk is not \
                 connected.",
                path.display()
            ),
            Self::Failed(message) | Self::WriteFailed { detail: message, .. } => f.write_str(message),
            Self::WouldOverwrite { path, destination } => f.write_str(&diagnostics::redact(&format!(
                "Local changes to {} would be overwritten by {destination}. Move or back up the file before continuing.",
                path.display()
            ))),
            Self::Cancelled(effect) => f.write_str(effect),
            Self::Unexpected(detail) => write!(f, "Unexpected output from git: {detail}"),
        }
    }
}

impl std::error::Error for GitError {}

impl GitError {
    /// Pesan ini hanya petunjuk pemulihan, bukan bukti hasil Push.
    pub fn access_problem(&self) -> Option<crate::health::AccessProblem> {
        match self {
            Self::Failed(message) => crate::health::AccessProblem::detect(message),
            _ => None,
        }
    }
}

static PROGRAM: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

/// Program git untuk semua perintah. `None` berarti `git` yang pertama di PATH.
pub fn set_git_program(program: Option<PathBuf>) {
    let slot = PROGRAM.get_or_init(|| Mutex::new(None));
    let mut slot = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *slot = program;
}

fn program() -> Option<PathBuf> {
    let slot = PROGRAM.get()?;
    let slot = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    slot.clone()
}

#[derive(Clone, Debug)]
pub struct GitProgram {
    pub path: PathBuf,
    pub version: String,
}

impl GitProgram {
    pub fn verify(path: PathBuf) -> Result<Self, GitError> {
        let version = git_version(&path)?;
        let mut numbers = version.trim_start_matches("git version ").split('.');
        let mut number = || {
            numbers
                .next()
                .and_then(|s| s.parse::<u32>().ok())
                .ok_or_else(|| {
                    GitError::Failed("Git did not report a valid version number.".into())
                })
        };
        // merge-tree --write-tree menghitung hasil merge tanpa menyentuh
        // index pengguna. Mode tiga argumen lama tidak setara.
        const MINIMUM: (u32, u32) = (2, 38);
        if (number()?, number()?) < MINIMUM {
            return Err(GitError::Failed(format!(
                "Gitok requires Git {}.{} or newer for merge previews (merge-tree --write-tree). Found {version}. Choose a newer Git in Settings.",
                MINIMUM.0, MINIMUM.1
            )));
        }
        Ok(Self { path, version })
    }
}

/// Periksa di thread latar. Jangan mengganti program aktif saat probe berjalan.
pub fn probe_git(saved: Option<PathBuf>, retry: bool) -> Result<GitProgram, GitError> {
    let path = match saved {
        Some(path) => {
            if matches!(path.try_exists(), Ok(false)) {
                return Err(GitError::Failed(format!(
                    "Saved Git location no longer exists: {}",
                    path.display()
                )));
            }
            path
        }
        None => if retry {
            environment::rediscover_git()
        } else {
            environment::find_program("git")
        }
        .ok_or(GitError::NotInstalled)?,
    };
    GitProgram::verify(path)
}

/// Periksa keluaran `--version` dari program tepercaya pilihan pengguna.
pub fn git_version(program: &Path) -> Result<String, GitError> {
    if !program.is_absolute() || program.to_str().is_none() {
        return Err(GitError::Failed(
            "Choose an absolute UTF-8 path to Git.".into(),
        ));
    }
    let not_git = || {
        GitError::Failed(format!(
            "{} is not Git. Choose the git program itself, not another file.",
            program.display()
        ))
    };
    let mut command = environment::program_command(program);
    command
        .arg("--version")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .stdin(Stdio::null());
    if let Some(path) = environment::path() {
        command.env("PATH", path);
    }
    environment::detach(&mut command);
    environment::refuse_questions(&mut command);
    environment::own_group(&mut command);
    let ran = process::run(command, &[], None, Some(Duration::from_secs(5))).map_err(|error| {
        GitError::Failed(format!("{} could not be run. {error}", program.display()))
    })?;
    if ran.timed_out {
        return Err(GitError::Failed(
            "Git did not report its version within 5 seconds.".into(),
        ));
    }
    let output = ran.output;
    if !output.status.success() {
        return Err(not_git());
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !text.starts_with("git version ") || text.lines().count() != 1 {
        return Err(not_git());
    }
    Ok(text)
}

thread_local! {
    static OFFLINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Batasi hanya perintah Git pada thread penyusun pesan lokal. Operasi
/// sinkronisasi lain tetap memakai transport dan konfigurasi normal.
pub(crate) fn offline<T>(run: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            OFFLINE.set(self.0);
        }
    }
    let _restore = Restore(OFFLINE.replace(true));
    run()
}

/// Perintah git di dalam `dir`, terisolasi dari environment pemanggil.
fn command(dir: &Path) -> Command {
    let mut command = match program() {
        Some(program) => environment::program_command(program),
        None => environment::program_command("git"),
    };
    command
        .arg("--no-pager")
        .arg("-C")
        .arg(dir)
        // Variabel ini ter-set bila Gitok dijalankan dari hook atau alias git,
        // dan akan mengarahkan semua perintah ke repo yang salah.
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_PREFIX")
        // GPG akan bertanya di terminal ini walau git sudah dilepaskan darinya.
        .env_remove("GPG_TTY")
        // Tidak ada terminal untuk menjawab: gagal saja daripada menggantung.
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    if let Some(path) = environment::path() {
        command.env("PATH", path);
    }
    environment::detach(&mut command);
    environment::refuse_questions(&mut command);
    if OFFLINE.get() {
        command
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "");
    }
    command
}

/// Perintah yang hanya membaca. Tidak mengambil lock opsional, supaya tidak
/// bertabrakan dengan git yang dijalankan pengguna.
fn reader(dir: &Path) -> Command {
    let mut command = command(dir);
    command
        .env("GIT_OPTIONAL_LOCKS", "0")
        // Pesan galat dicocokkan dalam bahasa Inggris. Tidak dipasang pada
        // perintah yang menulis, karena akan ikut diwarisi oleh hook.
        .env("LC_ALL", "C");
    command
}

fn unavailable(error: std::io::Error) -> GitError {
    match error.kind() {
        ErrorKind::NotFound => GitError::NotInstalled,
        _ => GitError::Unavailable(error.to_string()),
    }
}

/// Jalan keluar bila git atau alat yang dipanggilnya perlu bertanya. Gitok
/// tidak punya terminal untuk itu, jadi yang tersisa hanya pesan galatnya.
fn advice(message: &str) -> Option<&'static str> {
    let has = |parts: &[&str]| parts.iter().any(|part| message.contains(part));
    if has(&[
        "index file corrupt",
        "index file smaller than expected",
        "bad index file signature",
        "index file is too small",
    ]) {
        Some(
            "Git cannot read the index. Back up the repository, including the index and working files, before repairing it. Gitok did not rebuild the index.",
        )
    } else if let Some(problem) = crate::health::AccessProblem::detect(message) {
        Some(problem.advice())
    } else if has(&[
        "gpg failed to sign",
        "Enter passphrase for",
        "incorrect passphrase supplied",
    ]) {
        Some(
            "The commit could not be signed. If your key has a passphrase, unlock it once from a \
             terminal, then retry.",
        )
    } else if has(&["/dev/tty"]) {
        Some("A hook or tool asked a question that Gitok cannot answer. Run this from a terminal.")
    } else {
        None
    }
}

/// Baca keluaran git mentah (path di git tidak selalu UTF-8).
pub(crate) fn read<I, S>(dir: &Path, args: I) -> Result<Vec<u8>, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = reader(dir);
    command.args(args);
    console::CommandLog::command(&command);
    let output = environment::hearing_signals(|| command.output());
    finish(output.map_err(unavailable)?)
}

/// No match is a normal result (exit 1). -z preserves literal rule and path bytes.
pub(crate) fn ignore_rule(dir: &Path, path: &str) -> Result<Option<String>, GitError> {
    let mut command = reader(dir);
    command.args(["check-ignore", "-v", "--no-index", "-z", "--stdin"]);
    let result = run(command, format!("{path}\0").as_bytes(), None)?;
    if result.status.code() == Some(1) {
        return Ok(None);
    }
    let bytes = finish(result)?;
    let parts = bytes.split(|v| *v == 0).collect::<Vec<_>>();
    let [source, line, pattern, _, _] = parts.as_slice() else {
        return Err(GitError::Failed("Could not verify the ignore rule.".into()));
    };
    Ok((!pattern.starts_with(b"!")).then(|| {
        format!(
            "{}:{} · {}",
            String::from_utf8_lossy(source),
            String::from_utf8_lossy(line),
            String::from_utf8_lossy(pattern)
        )
    }))
}

/// merge-tree menulis objek Git tanpa menyentuh index atau working tree.
/// Kode 1 berarti ada konflik, termasuk konflik tanpa entri file.
pub(crate) fn merge_tree(
    repo: &Path,
    target: &str,
    source: &str,
) -> Result<(Vec<u8>, bool), GitError> {
    let mut command = reader(repo);
    command.args([
        "merge-tree",
        "--write-tree",
        "--name-only",
        "--no-messages",
        "-z",
        target,
        source,
    ]);
    let output = environment::hearing_signals(|| command.output()).map_err(unavailable)?;
    if output.status.code() == Some(1) {
        return Ok((output.stdout, true));
    }
    finish(output).map(|bytes| (bytes, false))
}

/// Tanpa --exclude-standard agar file yang diabaikan juga dilindungi.
/// Bandingkan komponen path untuk tabrakan file dengan direktori di kedua arah.
pub(crate) fn protect_local_files(
    repo: &Path,
    target: &str,
    destination: &str,
) -> Result<(), GitError> {
    use std::collections::BTreeSet;
    let local = read(repo, ["ls-files", "--others", "-z"])?;
    if local.is_empty() {
        return Ok(());
    }
    let mut incoming = read(repo, ["ls-tree", "-rz", "--name-only", target, "--"])?;
    let fold = read(repo, ["config", "--bool", "--get", "core.ignorecase"])
        .is_ok_and(|v| v.trim_ascii() == b"true");
    if fold {
        incoming.make_ascii_lowercase();
    }
    let paths: BTreeSet<_> = incoming
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .collect();
    for file in local.split(|b| *b == 0).filter(|p| !p.is_empty()) {
        let mut key = file.strip_suffix(b"/").unwrap_or(file).to_vec();
        if fold {
            key.make_ascii_lowercase();
        }
        let parent_or_same = key
            .iter()
            .enumerate()
            .filter(|(_, b)| **b == b'/')
            .any(|(i, _)| paths.contains(&key[..i]))
            || paths.contains(key.as_slice());
        key.push(b'/');
        if parent_or_same
            || paths
                .range(key.as_slice()..)
                .next()
                .is_some_and(|p| p.starts_with(&key))
        {
            return Err(GitError::WouldOverwrite {
                path: path_from_bytes(file),
                destination: destination.to_owned(),
            });
        }
    }
    Ok(())
}

/// Simulasi perpindahan dua pohon memakai aturan index Git, termasuk
/// tabrakan dengan file baru. Tidak menulis index atau working tree.
pub(crate) fn check_tree_change(
    repo: &Path,
    target: &str,
    destination: &str,
) -> Result<(), GitError> {
    protect_local_files(repo, target, destination)?;
    let mut command = reader(repo);
    command.args(["read-tree", "--dry-run", "-u", "-m", "HEAD", target]);
    let output = environment::hearing_signals(|| command.output()).map_err(unavailable)?;
    if output.status.success() {
        return Ok(());
    }
    // reader mengatur LC_ALL=C. Pertahankan byte nama file sampai dicocokkan
    // dengan status, termasuk spasi, kutip dan nama non-UTF-8.
    let line = output.stderr.trim_ascii_end();
    for (prefix, suffix) in [
        ("error: Entry '", "' not uptodate. Cannot merge."),
        (
            "error: Entry '",
            "' would be overwritten by merge. Cannot merge.",
        ),
        (
            "error: Untracked working tree file '",
            "' would be overwritten by merge.",
        ),
        (
            "error: Untracked working tree file '",
            "' would be removed by merge.",
        ),
        ("error: Updating '", "' would lose untracked files in it."),
    ] {
        if let Some(path) = line
            .strip_prefix(prefix.as_bytes())
            .and_then(|p| p.strip_suffix(suffix.as_bytes()))
        {
            return Err(GitError::WouldOverwrite {
                path: path_from_bytes(path),
                destination: destination.to_owned(),
            });
        }
    }
    finish(output).map(|_| ())
}

/// Periksa gitlink tanpa meminta Git mengunduh objek pada partial clone.
pub(crate) fn local_commits(dir: &Path, ids: [&str; 2]) -> Result<[bool; 2], GitError> {
    let mut command = reader(dir);
    command
        .env("GIT_NO_LAZY_FETCH", "1")
        .args(["cat-file", "--batch-check=%(objecttype)"]);
    let input = format!("{}\n{}\n", ids[0], ids[1]);
    let output = finish(run(command, input.as_bytes(), None)?)?;
    let result = String::from_utf8_lossy(&output);
    let mut lines = result.lines();
    let mut exists = [false; 2];
    for (index, id) in ids.iter().enumerate() {
        exists[index] = match lines.next() {
            Some("commit") => true,
            Some(line) if line == format!("{id} missing") => false,
            _ => return Err(GitError::Unexpected(result.into_owned())),
        };
    }
    Ok(exists)
}

/// Seperti [`read`], dengan `input` sebagai stdin.
pub(crate) fn ask<I, S>(dir: &Path, args: I, input: &[u8]) -> Result<Vec<u8>, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = reader(dir);
    command.args(args);
    finish(run(command, input, None)?)
}

/// Jumlah commit di sebuah rentang `git rev-list`.
pub(crate) fn count<'a>(
    dir: &Path,
    range: impl IntoIterator<Item = &'a str>,
) -> Result<u32, GitError> {
    let arguments = ["rev-list", "--count"]
        .into_iter()
        .chain(range)
        .chain(["--"]);
    let output = read(dir, arguments)?;
    let text = String::from_utf8_lossy(&output);
    text.trim()
        .parse()
        .map_err(|_| GitError::Unexpected(text.trim().to_owned()))
}

/// Seperti [`read`], tetapi berhenti dan mengembalikan `None` begitu
/// keluarannya melebihi `limit` byte. `differs` menerima kode keluar 1, yang
/// oleh `git diff --no-index` dipakai untuk "berbeda".
pub(crate) fn read_up_to<I, S>(
    dir: &Path,
    args: I,
    limit: usize,
    differs: bool,
) -> Result<Option<Vec<u8>>, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    read_start(dir, args, limit, differs).map(|(output, is_all)| is_all.then_some(output))
}

/// Seperti [`read_up_to`], tetapi mengembalikan bagian awalnya bila terlalu
/// panjang. `true` bila itu sudah semuanya.
pub(crate) fn read_start<I, S>(
    dir: &Path,
    args: I,
    limit: usize,
    differs: bool,
) -> Result<(Vec<u8>, bool), GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = reader(dir);
    command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = environment::hearing_signals(|| command.spawn());
    let mut child = child.map_err(unavailable)?;
    let (mut output, mut errors) = (child.stdout.take(), child.stderr.take());
    let (stdout, stderr) = thread::scope(|scope| {
        let errors = scope.spawn(move || {
            let mut stderr = Vec::new();
            if let Some(errors) = &mut errors {
                let _ = errors.read_to_end(&mut stderr);
            }
            stderr
        });
        let mut stdout = Vec::new();
        if let Some(output) = output.take() {
            let _ = output.take(limit as u64 + 1).read_to_end(&mut stdout);
        }
        if stdout.len() > limit {
            let _ = child.kill();
        }
        (stdout, errors.join().unwrap_or_default())
    });
    let status = child.wait().map_err(unavailable)?;
    if stdout.len() > limit {
        return Ok((stdout, false));
    }
    // Kode 1 juga dipakai bila filenya tidak bisa dibaca; saat itu tidak ada
    // keluaran sama sekali.
    if differs && status.code() == Some(1) && !stdout.is_empty() {
        return Ok((stdout, true));
    }
    finish(Output {
        status,
        stdout,
        stderr,
    })
    .map(|output| (output, true))
}

/// Jalankan git yang mengubah repo, dengan `input` sebagai stdin.
pub(crate) fn write<I, S>(dir: &Path, args: I, input: Vec<u8>) -> Result<(), GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = command(dir);
    command.args(args);
    finish(run(command, &input, None)?).map(drop)
}

/// Seperti [`write`], tetapi berhenti bila `cancel` diminta. Hanya untuk
/// perintah yang aman dihentikan kapan saja. `cancelled` menjelaskan apa
/// akibatnya bagi pengguna.
pub(crate) fn write_until<I, S>(
    dir: &Path,
    args: I,
    input: Vec<u8>,
    cancel: &Cancel,
    cancelled: &'static str,
) -> Result<(), GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    if cancel.is_requested() {
        return Err(GitError::Cancelled(cancelled));
    }
    let mut command = command(dir);
    command.args(args);
    environment::own_group(&mut command);
    let output = run(command, &input, Some(cancel))?;
    // Permintaan yang datang terlambat tidak mengubah hasilnya.
    if !output.status.success() && cancel.is_requested() {
        return Err(GitError::Cancelled(cancelled));
    }
    finish(output).map(drop)
}

/// Seperti [`write_until`], untuk yang tidak diminta pengguna: langsung gagal
/// bila ada yang harus dijawab, dan `None` bila dihentikan lewat `cancel`.
pub(crate) fn write_unasked<I, S>(
    dir: &Path,
    args: I,
    cancel: &Cancel,
    timeout: Duration,
) -> Result<Option<()>, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = command(dir);
    command.args(["-c", "credential.interactive=false"]);
    command.args(args);
    environment::refuse_every_question(&mut command);
    environment::own_group(&mut command);
    let ran = process::run(command, &[], Some(cancel), Some(timeout)).map_err(unavailable)?;
    if ran.output.status.success() {
        return Ok(Some(()));
    }
    if ran.timed_out {
        let minutes = timeout.as_secs() / 60;
        return Err(GitError::Failed(format!(
            "The remote did not finish answering within {minutes} minutes."
        )));
    }
    if cancel.is_requested() {
        return Ok(None);
    }
    finish(ran.output).map(|_| Some(()))
}

fn run(command: Command, input: &[u8], cancel: Option<&Cancel>) -> Result<Output, GitError> {
    let log = console::CommandLog::command(&command);
    let ran = process::run_logged(command, input, cancel, None, log);
    ran.map(|ran| ran.output).map_err(unavailable)
}

/// Seperti [`write`], tetapi memakai `index` sebagai pengganti area stage, dan
/// mengembalikan keluarannya.
pub(crate) fn with_index<I, S>(
    dir: &Path,
    index: &Path,
    args: I,
    input: Vec<u8>,
) -> Result<Vec<u8>, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = command(dir);
    command.args(args).env("GIT_INDEX_FILE", index);
    finish(run(command, &input, None)?)
}

/// Stream a binary export to a private temporary file. Never pass the payload
/// through console capture or expose a partial file at the chosen destination.
pub(crate) fn export<I, S>(
    repo: &Path,
    args: I,
    destination: &Path,
) -> Result<tempfile::NamedTempFile, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let dir = destination.parent().unwrap_or(Path::new("."));
    let error = |e: std::io::Error| GitError::Failed(e.to_string());
    let tmp = tempfile::NamedTempFile::new_in(dir).map_err(error)?;
    let mut command = reader(repo);
    command
        .args(args)
        .stdout(tmp.as_file().try_clone().map_err(error)?);
    let result = environment::hearing_signals(|| command.output()).map_err(unavailable)?;
    finish(result)?;
    tmp.as_file().sync_all().map_err(error)?;
    Ok(tmp)
}

fn finish(output: Output) -> Result<Vec<u8>, GitError> {
    if output.status.success() {
        return Ok(output.stdout);
    }
    // Sebagian alasan ditulis ke stdout, misalnya "nothing to commit".
    let message = [&output.stderr, &output.stdout]
        .map(|text| String::from_utf8_lossy(text).trim().to_owned())
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or_else(|| format!("git exited with {}", output.status));
    let message = diagnostics::redact(&message);
    Err(GitError::Failed(match advice(&message) {
        Some(advice) => format!("{advice}\n{message}"),
        None => message,
    }))
}

/// Ada file yang bentrok dan belum dibereskan.
pub(crate) fn has_conflicts(repo: &Path) -> bool {
    read(repo, ["ls-files", "--unmerged", "-z"]).is_ok_and(|output| !output.is_empty())
}

/// Folder tempat git menyimpan keadaan repo. Pada submodule dan worktree,
/// `.git` adalah file yang menunjuk ke folder itu.
pub(crate) fn directory(repo: &Path) -> PathBuf {
    let git = repo.join(".git");
    match fs::read(&git) {
        Ok(content) => {
            let mut target = content.strip_prefix(b"gitdir: ").unwrap_or(&content);
            // Hanya akhir barisnya: nama folder boleh diakhiri spasi.
            while let [rest @ .., b'\n' | b'\r'] = target {
                target = rest;
            }
            repo.join(path_from_bytes(target))
        }
        Err(_) => git,
    }
}

/// Jalankan operasi riwayat tanpa membuka editor terminal. Hanya kode tetap
/// yang dijalankan shell. Isi daftar rebase berupa perintah dan hash tervalidasi.
type Sequence<'a> = (&'a str, &'a [(&'a str, &'a str)]);
pub(crate) fn replay(
    dir: &Path,
    args: &[&str],
    sequence: Option<Sequence<'_>>,
) -> Result<(), GitError> {
    let mut command = command(dir);
    command.args(args).env("GIT_EDITOR", ":");
    let messages;
    let mut reword = false;
    if let Some((sequence, edits)) = sequence {
        command.env("GITOK_SEQUENCE", sequence);
        if edits.is_empty() {
            command.env(
                "GIT_SEQUENCE_EDITOR",
                r#"sh -c 'printf "%s" "$GITOK_SEQUENCE" > "$1"' gitok"#,
            );
        } else {
            // Never interpolate message text into a command or the todo list.
            // Let Git remove these files on completion/abort, including after a conflict.
            let io = |e: std::io::Error| GitError::Failed(e.to_string());
            messages = tempfile::tempdir().map_err(io)?;
            for (oid, text) in edits {
                std::fs::write(messages.path().join(format!("gitok-{oid}")), text).map_err(io)?;
            }
            command.env("GITOK_REWORDS",messages.path()).env("GIT_SEQUENCE_EDITOR",
                r#"sh -c 'cp "$GITOK_REWORDS"/gitok-* "$(dirname "$1")/" && printf "%s" "$GITOK_SEQUENCE" > "$1"' gitok"#);
            reword = true;
        }
    }
    if reword
        || (args == ["rebase", "--continue"] && directory(dir).join("rebase-merge/done").is_file())
    {
        command.env(
            "GIT_EDITOR",
            r#"sh -c '
            d=$(git rev-parse --git-path rebase-merge) || exit 1
            line=$(tail -n 1 "$d/done") || exit 1
            case "$line" in
                "reword "*) oid=${line#reword }; oid=${oid%% *} ;;
                *) exit 0 ;;
            esac
            case "$oid" in ""|*[!0-9a-f]*) exit 1 ;; esac
            if test -f "$d/gitok-$oid"; then cat "$d/gitok-$oid" > "$1"; fi
        ' gitok"#,
        );
    }
    finish(run(command, &[], None)?).map(drop)
}

/// Tidak menulis FETCH_HEAD atau memindahkan tracking ref. Alamat push
/// terpisah diserahkan lewat environment agar tidak muncul di argv.
pub(crate) fn remote_head(
    dir: &Path,
    remote: &str,
    separate: Option<&str>,
    reference: &str,
) -> Result<Option<Vec<u8>>, GitError> {
    let mut command = reader(dir);
    let name = if let Some(address) = separate {
        let alias = format!("gitok-check-{}", std::process::id());
        command
            .env("GITOK_CHECK_URL", address)
            .arg(format!("--config-env=remote.{alias}.url=GITOK_CHECK_URL"));
        let mut verify = reader(dir);
        let url = verify
            .env("GITOK_CHECK_URL", address)
            .arg(format!("--config-env=remote.{alias}.url=GITOK_CHECK_URL"))
            .args(["ls-remote", "--get-url", "--", &alias])
            .output()
            .map_err(unavailable)?;
        if !url.status.success() || url.stdout.strip_suffix(b"\n") != Some(address.as_bytes()) {
            return Ok(None);
        }
        alias
    } else {
        remote.to_owned()
    };
    command.args([
        "-c",
        "credential.interactive=false",
        "ls-remote",
        if reference.starts_with("refs/tags/") {
            "--refs"
        } else {
            "--heads"
        },
        "--",
        &name,
        reference,
    ]);
    environment::refuse_every_question(&mut command);
    environment::own_group(&mut command);
    let ran =
        process::run(command, &[], None, Some(Duration::from_secs(30))).map_err(unavailable)?;
    Ok((!ran.timed_out && ran.output.status.success()).then_some(ran.output.stdout))
}

pub(crate) fn includes_commit(
    dir: &Path,
    tip: &str,
    commit: &str,
) -> Result<crate::PushReceipt, GitError> {
    use crate::PushReceipt;
    let output = reader(dir)
        .env("GIT_NO_LAZY_FETCH", "1")
        .args(["merge-base", "--is-ancestor", commit, tip])
        .output()
        .map_err(unavailable)?;
    Ok(match output.status.code() {
        Some(0) => PushReceipt::Found,
        Some(1)
            if read(dir, ["rev-parse", "--is-shallow-repository"])?.trim_ascii() == b"false" =>
        {
            PushReceipt::Missing
        }
        _ => PushReceipt::Unknown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_messages_cannot_use_git_transports_even_in_a_nested_call() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path();
        let init = read(repo, ["init", "-q"]);
        init.unwrap();
        let remote = repo.to_str().unwrap();
        let probe = || read(repo, ["ls-remote", "--", remote]);
        assert!(probe().is_ok());
        offline(|| {
            assert!(
                matches!(probe(), Err(GitError::Failed(message)) if message.contains("not allowed"))
            );
            offline(|| assert!(probe().is_err()));
            assert!(probe().is_err());
        });
        assert!(probe().is_ok());
    }

    #[test]
    fn only_failures_that_need_an_answer_get_advice() {
        for (message, expected) in [
            (
                "fatal: could not read Username for 'https://x': terminal prompts disabled",
                "credential helper",
            ),
            (
                "Permission denied (publickey).\nfatal: Could not read",
                "ssh-add",
            ),
            (
                "error: Enter passphrase for \"/k\": \n\nfatal: failed to write commit object",
                "could not be signed",
            ),
        ] {
            assert!(advice(message).unwrap().contains(expected), "{message}");
        }
        assert_eq!(advice("fatal: failed to write commit object"), None);
        assert_eq!(advice("nothing to commit, working tree clean"), None);
    }

    #[test]
    fn the_git_folder_keeps_spaces_in_its_name() {
        let temp = tempfile::TempDir::new().unwrap();
        for (content, expected) in [
            ("gitdir: ../data/sub \n", "../data/sub "),
            ("gitdir: ../data/sub\r\n", "../data/sub"),
            ("gitdir: ../data/sub", "../data/sub"),
        ] {
            fs::write(temp.path().join(".git"), content).unwrap();
            assert_eq!(directory(temp.path()), temp.path().join(expected));
        }
    }
}
