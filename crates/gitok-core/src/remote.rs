//! Bertukar commit dengan remote: fetch, pull, dan push.

use std::{fs, path::Path, time::Duration};

use crate::{
    cancel::Cancel,
    git::{self, GitError},
    ongoing::{self, Ongoing},
    status::{Branch, Head},
    submodule,
};

/// Branch dan commit yang dipilih pengguna untuk dikirim. Disimpan sejak
/// dipilih, karena keduanya bisa berubah selama menunggu giliran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PushTarget {
    pub branch: String,
    pub commit: String,
    pub push_config: PushConfig,
}

mod destination;
pub use destination::{
    PullRequestLink, PushCheckpoint, PushConfig, PushReceipt, check_push, set_push_choice,
};

/// Akhir dari pull yang tidak gagal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pulled {
    /// Branch yang di-pull beserta commit terakhirnya sekarang.
    Done(PushTarget),
    /// Merge berhenti di tengah. Setelah bentroknya dibereskan, commit
    /// menyelesaikannya; `message` adalah pesan yang disiapkan git.
    Conflicts { message: String },
}

const FETCH_CANCELLED: &str = "The fetch was cancelled. Your branches and files are unchanged.";
const PULL_CANCELLED: &str = "The pull was cancelled. Your branches and files are unchanged.";
pub(crate) const PUSH_CANCELLED: &str = "The push was cancelled, but the remote may already have received it. \
                              Fetch to check before you push again.";

/// Ambil commit baru dari remote tanpa mengubah branch atau file.
pub fn fetch(repo: &Path, cancel: &Cancel) -> Result<(), GitError> {
    fetch_or(repo, cancel, FETCH_CANCELLED)
}

/// Seperti [`fetch`], untuk yang berjalan sendiri: tidak pernah bertanya, dan
/// tidak mengubah apa yang mungkin sedang dipakai pengguna di terminal. `false`
/// bila dihentikan lewat `cancel`.
pub fn fetch_unasked(repo: &Path, cancel: &Cancel) -> Result<bool, GitError> {
    /// Sambungan yang putus tanpa kabar tidak boleh menahan repo lain.
    const LONGEST: Duration = Duration::from_secs(10 * 60);
    let arguments = [
        "fetch",
        "--quiet",
        "--no-write-fetch-head",
        // Setiap submodule diambil sendiri, dengan pembatalannya sendiri.
        "--no-recurse-submodules",
    ];
    let finished = git::write_unasked(repo, arguments, cancel, LONGEST)?;
    Ok(finished.is_some())
}

fn fetch_or(repo: &Path, cancel: &Cancel, cancelled: &'static str) -> Result<(), GitError> {
    git::write_until(repo, ["fetch", "--quiet"], Vec::new(), cancel, cancelled)
}

/// Cara menggabungkan commit remote ke branch saat menarik.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PullStrategy {
    /// Gabungkan tanpa rebase, termasuk bila git diatur untuk rebase.
    Merge,
    /// Memutar commit lokal di atas commit remote.
    Rebase,
    /// Hanya maju lurus; berhenti bila riwayat bercabang.
    FastForward,
}

/// Satu remote yang terdaftar di repo, beserta alamat yang dipakai git.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteEntry {
    pub name: String,
    /// Alamat untuk fetch, dan untuk push bila tidak ada alamat push sendiri.
    pub fetch: String,
    /// Tujuan push, satu per baris. Kosong bila hanya ada alamat fetch.
    pub push: Option<String>,
}

/// Baca alamat efektif tanpa menghubungi remote. Partial clone menambahkan
/// keterangan seperti `[blob:none]` sesudah penanda fetch.
pub fn remotes(repo: &Path) -> Result<Vec<RemoteEntry>, GitError> {
    let output = git::read(repo, ["remote", "-v"])?;
    let text = std::str::from_utf8(&output).map_err(|_| {
        GitError::Failed("A remote name or address could not be read as UTF-8.".into())
    })?;
    let mut entries: Vec<RemoteEntry> = Vec::new();
    for line in text.lines() {
        let Some((name, rest)) = line.split_once('\t') else {
            continue;
        };
        if let Some(url) = rest.strip_suffix(" (push)") {
            if let Some(entry) = entries.last_mut().filter(|entry| entry.name == name) {
                match &mut entry.push {
                    Some(push) => {
                        push.push('\n');
                        push.push_str(url);
                    }
                    None => entry.push = Some(url.to_owned()),
                }
            }
        } else if let Some((url, _)) = rest.rsplit_once(" (fetch)") {
            entries.push(RemoteEntry {
                name: name.to_owned(),
                fetch: url.to_owned(),
                push: None,
            });
        }
    }
    for entry in &mut entries {
        if entry.push.as_ref() == Some(&entry.fetch) {
            entry.push = None;
        }
    }
    Ok(entries)
}

/// Tambah remote bernama `name` dengan alamat `url`.
pub fn add_remote(repo: &Path, name: &str, url: &str) -> Result<(), GitError> {
    let url = crate::repository_url(url)?;
    check_name(repo, name)?;
    if remotes(repo)?.iter().any(|remote| remote.name == name) {
        return Err(GitError::Failed(format!(
            "A remote named {name} already exists."
        )));
    }
    git::write(repo, ["remote", "add", "--", name, url], Vec::new())
}

/// Ganti alamat fetch. Alamat push yang diatur terpisah tidak berubah.
pub fn set_remote_url(repo: &Path, remote: &RemoteEntry, url: &str) -> Result<(), GitError> {
    let url = crate::repository_url(url)?;
    verify_remote(repo, remote)?;
    let name = &remote.name;
    if remote.fetch == url {
        return Err(GitError::Failed(format!(
            "That is already the URL of {name}."
        )));
    }
    git::write(repo, ["remote", "set-url", "--", name, url], Vec::new())
}

/// Hapus remote, beserta catatan branch remote dan upstream yang
/// menunjuk kepadanya. Branch dan file lokal tetap utuh.
pub fn remove_remote(repo: &Path, remote: &RemoteEntry) -> Result<(), GitError> {
    verify_remote(repo, remote)?;
    git::write(repo, ["remote", "remove", "--", &remote.name], Vec::new())
}

/// Git menolak nama remote yang tidak bisa jadi nama ref. `check-ref-format`
/// pada `refs/remotes/<name>/HEAD` memakai aturan yang sama persis.
fn check_name(repo: &Path, name: &str) -> Result<(), GitError> {
    let refname = format!("refs/remotes/{name}/HEAD");
    if !name.starts_with('-') && git::read(repo, ["check-ref-format", &refname]).is_ok() {
        return Ok(());
    }
    Err(GitError::Failed(format!(
        "{name} is not a valid remote name. Use a name without spaces."
    )))
}

pub(crate) fn verify_remote(repo: &Path, expected: &RemoteEntry) -> Result<(), GitError> {
    let name = &expected.name;
    let current = remotes(repo)?
        .into_iter()
        .find(|remote| remote.name == *name)
        .ok_or_else(|| GitError::Failed(format!("There is no remote named {name}.")))?;
    if &current != expected {
        return Err(GitError::Failed(format!(
            "The address of {name} changed. Review the remote again before continuing."
        )));
    }
    Ok(())
}

/// Ambil commit baru dan gabungkan ke `branch`, yang harus masih branch saat
/// ini. Hanya bisa dibatalkan sebelum penggabungannya dimulai.
pub fn pull(
    repo: &Path,
    branch: &str,
    strategy: Option<PullStrategy>,
    cancel: &Cancel,
) -> Result<Pulled, GitError> {
    // Mengambil dan menggabungkan dipisah, karena menghentikan git yang sedang
    // mengganti file akan meninggalkannya setengah jadi.
    if ready_to_pull(repo, branch)?.upstream.is_some() {
        fetch_or(repo, cancel, PULL_CANCELLED)?;
    }
    if !cancel.close() {
        return Err(GitError::Cancelled(PULL_CANCELLED));
    }
    // Bisa sudah lama sejak pemeriksaan yang pertama.
    let now = ready_to_pull(repo, branch)?;
    if now.behind > 0
        && let Some(upstream) = &now.upstream
    {
        if now.ahead == 0 {
            git::check_tree_change(repo, "@{upstream}", upstream)?;
        } else if strategy == Some(PullStrategy::FastForward) {
            let review = divergence(repo, "HEAD", "@{upstream}", upstream).unwrap_or_default();
            return Err(GitError::Failed(format!(
                "Fast-forward only stopped because both branches have new commits. Review the histories before choosing Merge or Rebase.{review}"
            )));
        } else {
            review_incoming(repo, upstream)?;
        }
    }
    if (now.upstream.is_none() || now.behind > 0)
        && let Some(conflicts) = merge_upstream(repo, branch, strategy)?
    {
        return Ok(conflicts);
    }
    let tip = format!("refs/heads/{branch}");
    let commit = git::read(repo, ["rev-parse", "--verify", &tip])?;
    Ok(Pulled::Done(PushTarget {
        branch: branch.to_owned(),
        push_config: now.push_config,
        commit: String::from_utf8_lossy(&commit).trim().to_owned(),
    }))
}

/// Pada riwayat bercabang, perbedaan HEAD dan upstream juga mencakup
/// commit milik kita. Jangan menahan edit yang hanya berubah di sisi lokal.
fn review_incoming(repo: &Path, upstream: &str) -> Result<(), GitError> {
    use crate::paths::path_from_bytes;
    use std::collections::HashSet;
    let local = git::read(
        repo,
        ["diff", "--name-only", "--no-renames", "-z", "HEAD", "--"],
    )?;
    git::protect_local_files(repo, "@{upstream}", upstream)?;
    if local.is_empty() {
        return Ok(());
    }
    // Gunakan NUL, bukan baris atau nama yang sudah dikutip untuk tampilan.
    // Bila tidak ada leluhur bersama, biarkan Git menjelaskan penolakannya.
    let Ok(incoming) = git::read(
        repo,
        [
            "diff",
            "--name-only",
            "--no-renames",
            "-z",
            "HEAD...@{upstream}",
            "--",
        ],
    ) else {
        return Ok(());
    };
    let different = git::read(
        repo,
        [
            "diff",
            "--name-only",
            "--no-renames",
            "-z",
            "HEAD",
            "@{upstream}",
            "--",
        ],
    )?;
    let names: HashSet<_> = different.split(|b| *b == 0).collect();
    let edits: HashSet<_> = local.split(|b| *b == 0).collect();
    for file in incoming.split(|b| *b == 0) {
        if !file.is_empty() && names.contains(file) && edits.contains(file) {
            return Err(GitError::WouldOverwrite {
                path: path_from_bytes(file),
                destination: upstream.to_owned(),
            });
        }
    }
    Ok(())
}

fn ready_to_pull(repo: &Path, branch: &str) -> Result<Branch, GitError> {
    ongoing::refuse(repo)?;
    let now = Branch::read(repo)?;
    if now.head != Head::Branch(branch.to_owned()) {
        return Err(GitError::Failed(format!(
            "This repository is on {} now, not {branch}, so nothing was pulled.",
            now.label()
        )));
    }
    Ok(now)
}

/// Gabungkan isi remote dengan cara yang dipilih pengguna. `None` bila selesai
/// tanpa bentrok.
fn merge_upstream(
    repo: &Path,
    branch: &str,
    strategy: Option<PullStrategy>,
) -> Result<Option<Pulled>, GitError> {
    // Bentrok yang sudah ada sebelumnya bukan akibat pull ini.
    let conflicted = git::has_conflicts(repo);
    let mut arguments = vec!["pull", "--quiet", "--no-edit", "--no-autostash"];
    match strategy {
        Some(PullStrategy::Merge) => arguments.extend(["--no-rebase", "--ff"]),
        Some(PullStrategy::Rebase) => arguments.extend(["--rebase", "--ff"]),
        Some(PullStrategy::FastForward) => arguments.push("--ff-only"),
        None => {
            // Tanpa pilihan dari pengguna, git menolak bila kedua sisi punya
            // commit baru. Merge dipilih karena tidak mengubah commit yang
            // sudah ada.
            let chosen = ["pull.rebase", "pull.ff"].map(str::to_owned);
            let own = format!("branch.{branch}.rebase");
            if !chosen.iter().chain([&own]).any(|key| is_set(repo, key)) {
                arguments.push("--no-rebase");
            }
        }
    }
    let Err(error) = git::write(repo, arguments, Vec::new()) else {
        return Ok(None);
    };
    if conflicted || !git::has_conflicts(repo) {
        return Err(error);
    }
    if Ongoing::read(repo) == Some(Ongoing::Rebase) {
        // Rebase tidak selesai dengan commit biasa, jadi jangan tinggalkan
        // repo di tengah-tengahnya.
        git::write(repo, ["rebase", "--abort"], Vec::new())?;
        return Err(GitError::Failed(
            "Your commits change the same lines as the remote's, so the rebase was undone and \
             nothing changed here. Run git pull in a terminal to resolve it."
                .into(),
        ));
    }
    Ok(Some(Pulled::Conflicts {
        message: merge_message(&git::directory(repo)),
    }))
}

/// Kirim commit yang dipilih. Branch yang belum ada di remote dibuat di sana
/// dan dijadikan upstream. Bila repo sudah tidak sama dengan `target`, tidak ada
/// yang dikirim.
pub fn push(repo: &Path, target: &PushTarget, cancel: &Cancel) -> Result<(), GitError> {
    let branch = Branch::read(repo)?;
    let Head::Branch(name) = &branch.head else {
        return Err(GitError::Failed(
            "HEAD is detached, so there is no branch to push. Switch to a branch first.".into(),
        ));
    };
    if *name != target.branch {
        return Err(GitError::Failed(format!(
            "This repository is on {name} now, not {}, so nothing was pushed.",
            target.branch
        )));
    }
    if branch.oid.as_ref() != Some(&target.commit) {
        return Err(GitError::Failed(format!(
            "{name} has changed since you chose to push it, so nothing was pushed. Look at its \
             commits, then push again."
        )));
    }
    let config = if target.push_config.is_manual() {
        target.push_config.reread(repo, name)?
    } else {
        branch.push_config.clone()
    };
    if config != target.push_config {
        return Err(GitError::Failed(format!(
            "The push configuration for {name} changed. Review the destination again. Nothing was pushed."
        )));
    }
    let destination = target.push_config.destination()?;
    let outgoing = if config.is_manual() {
        config.outgoing(repo, branch.upstream.as_deref(), branch.ahead)
    } else {
        branch.outgoing
    };
    if outgoing == Some(0) {
        return Ok(());
    }
    let mut arguments = vec![
        "push".to_owned(),
        "--quiet".into(),
        "--no-follow-tags".into(),
    ];
    // Jangan izinkan on-demand atau only mengirim repo lain tanpa pratinjau.
    arguments.push("--recurse-submodules=check".into());
    let upstream = config
        .tracking_ref()
        .filter(|_| branch.upstream.is_none() && destination.track);
    arguments.extend([
        "--".into(),
        destination.remote.clone(),
        format!("{}:refs/heads/{}", target.commit, destination.branch),
    ]);
    match (
        git::write_until(repo, arguments, Vec::new(), cancel, PUSH_CANCELLED),
        upstream,
    ) {
        (Err(error @ GitError::Failed(_)), _) => Err(explain(repo, target, error, cancel)),
        (Ok(()), Some(reference)) => {
            // Kirim hash yang ditinjau. Git tidak menetapkan upstream bila sumbernya hash.

            git::write(
                repo,
                [
                    "branch",
                    &format!("--set-upstream-to={reference}"),
                    "--",
                    name,
                ],
                Vec::new(),
            )
            .map_err(|_| {
                GitError::Failed(format!(
                    "Pushed to {}/{} but could not set the upstream. Check branch settings.",
                    destination.remote, destination.branch
                ))
            })
        }
        (result, _) => result,
    }
}

/// Tampilkan tip yang benar-benar diambil, beserta beberapa commit unik
/// pada masing-masing sisi. Jangan memakai upstream untuk menghitung fork.
fn divergence(repo: &Path, local: &str, remote: &str, label: &str) -> Option<String> {
    let tip = git::read(repo, ["rev-parse", "--verify", remote]).ok()?;
    let tip = std::str::from_utf8(&tip).ok()?.trim();
    let side = |from: &str, to: &str| {
        let range = format!("{from}..{to}");
        let count = git::count(repo, [range.as_str()]).ok()?;
        let log = git::read(
            repo,
            [
                "log",
                "--no-decorate",
                "--no-show-signature",
                "--max-count=3",
                "--format=%h %s",
                &range,
                "--",
            ],
        )
        .ok()?;
        let lines = String::from_utf8_lossy(&log);
        let summary = lines
            .lines()
            .map(|line| line.chars().take(120).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        Some((count, summary))
    };
    let (incoming, new) = side(local, tip)?;
    if incoming == 0 {
        return None;
    }
    let (outgoing, mine) = side(tip, local)?;
    Some(git::redact_diagnostic(&format!(
        "\nLast fetch from {label} at {}\nIncoming ({incoming})\n{new}\nOutgoing ({outgoing})\n{mine}",
        tip.get(..7)?
    )))
}

fn review_fork(repo: &Path, target: &PushTarget, cancel: &Cancel) -> Option<String> {
    let config = &target.push_config;
    let (remote, branch) = config.resolved_branch()?;
    let tracking = config.tracking_ref()?;
    if !tracking.starts_with("refs/remotes/")
        || config.reread(repo, &target.branch).ok()?.ne(config)
    {
        return None;
    }
    let source = format!("refs/heads/{branch}");
    git::write_until(
        repo,
        [
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            "--no-prune",
            "--",
            remote,
            &source,
        ],
        Vec::new(),
        cancel,
        PUSH_CANCELLED,
    )
    .ok()?;
    if config.reread(repo, &target.branch).ok()?.ne(config) {
        return None;
    }
    divergence(repo, &target.commit, tracking, &config.label()?)
}

/// Ganti dua penolakan yang paling sering dengan langkah berikutnya.
fn explain(repo: &Path, target: &PushTarget, error: GitError, cancel: &Cancel) -> GitError {
    // Jangan timpa penolakan akses dengan dugaan masalah riwayat atau
    // melakukan Fetch lain saat server menolak operasi.
    if error.access_problem().is_some() {
        return error;
    }
    let submodules = unpushed_submodules(repo);
    if !submodules.is_empty() {
        return GitError::Failed(format!(
            "This repository points to submodule commits that are only on this computer. Push \
             these first: {}",
            submodules.join(", ")
        ));
    }
    // Tanda ini sama dalam semua bahasa, sedangkan alasannya diterjemahkan.
    let refused = |message: &str| {
        message
            .lines()
            .any(|line| line.trim_start().starts_with("! ["))
    };
    let GitError::Failed(message) = &error else {
        return error;
    };
    if !refused(message) {
        return error;
    }
    if target.push_config.is_manual() || !pushes_to_upstream(repo, &target.branch) {
        let Some(review) = review_fork(repo, target, cancel) else {
            return error;
        };
        // Saran Pull bawaan Git bisa menunjuk ke repo tim, bukan fork.
        let reason = message
            .lines()
            .filter(|line| !line.starts_with("hint:"))
            .collect::<Vec<_>>()
            .join("\n");
        return GitError::Failed(format!(
            "Push was rejected. Compare the destination before integrating its commits.{review}\n{reason}"
        ));
    }
    // Remote sudah menjawab, jadi mengambil isinya aman dan sekaligus
    // memperbarui hitungan yang dilihat pengguna.
    if fetch(repo, cancel).is_ok()
        && let Ok(branch) = Branch::read(repo)
        && branch.push_target().as_ref() == Some(target)
        && branch.behind > 0
    {
        let commits = match branch.behind {
            1 => "1 commit that is".to_owned(),
            count => format!("{count} commits that are"),
        };
        let review = branch
            .upstream
            .as_deref()
            .and_then(|label| divergence(repo, &target.commit, "@{upstream}", label))
            .unwrap_or_default();
        return GitError::Failed(format!(
            "The remote has {commits} not here yet. Review the incoming commits before pulling.{review}"
        ));
    }
    error
}

/// Jangan menjelaskan penolakan fork dengan hitungan dari repo tim.
/// Ref yang sama pun dapat memakai alamat push dan fetch berbeda.
fn pushes_to_upstream(repo: &Path, branch: &str) -> bool {
    let Ok(remote) = publish_remote(repo, branch) else {
        return false;
    };
    if setting(repo, &format!("branch.{branch}.remote")).as_ref() != Some(&remote)
        || setting(repo, &format!("remote.{remote}.push")).is_some()
    {
        return false;
    }
    let Ok(refs) = git::read(
        repo,
        [
            "rev-parse",
            "--symbolic-full-name",
            "@{push}",
            "@{upstream}",
        ],
    ) else {
        return false;
    };
    let mut lines = refs.trim_ascii_end().split(|&b| b == b'\n');
    if lines.next() != lines.next() || lines.next().is_some() {
        return false;
    }
    let Ok(push) = git::read(
        repo,
        ["remote", "get-url", "--push", "--all", "--", &remote],
    ) else {
        return false;
    };
    !push.trim_ascii_end().contains(&b'\n')
        && git::read(repo, ["remote", "get-url", "--", &remote]).is_ok_and(|fetch| fetch == push)
}

pub(crate) fn setting(repo: &Path, key: &str) -> Option<String> {
    let output = git::read(repo, ["config", "--get", key]).ok()?;
    Some(String::from_utf8_lossy(&output).trim_end().to_owned())
}

fn is_set(repo: &Path, key: &str) -> bool {
    setting(repo, key).is_some()
}

/// Pesan merge dari git tanpa baris komentarnya.
pub(crate) fn merge_message(directory: &Path) -> String {
    let text = fs::read_to_string(directory.join("MERGE_MSG")).unwrap_or_default();
    let lines = text.lines().filter(|line| !line.starts_with('#'));
    lines.collect::<Vec<_>>().join("\n").trim().to_owned()
}

/// Remote untuk branch baru, dengan urutan pilihan yang sama seperti git.
pub(crate) fn publish_remote(repo: &Path, branch: &str) -> Result<String, GitError> {
    let chosen = [
        format!("branch.{branch}.pushRemote"),
        "remote.pushDefault".into(),
        format!("branch.{branch}.remote"),
    ];
    if let Some(remote) = chosen.iter().find_map(|key| setting(repo, key)) {
        return Ok(remote);
    }
    let output = git::read(repo, ["remote"])?;
    let output = String::from_utf8_lossy(&output);
    let remotes = output.lines().collect::<Vec<_>>();
    match remotes[..] {
        [] => Err(GitError::Failed(
            "This repository has no remote to push to.".into(),
        )),
        [only] => Ok(only.to_owned()),
        _ if remotes.contains(&"origin") => Ok("origin".into()),
        _ => Err(GitError::Failed(format!(
            "This branch could go to several remotes ({}). Choose one with git config \
             remote.pushDefault.",
            remotes.join(", ")
        ))),
    }
}

/// Submodule yang commit tercatatnya belum ada di remote mana pun.
fn unpushed_submodules(repo: &Path) -> Vec<String> {
    let entries = submodule::list(repo).unwrap_or_default();
    let unpushed = entries.iter().filter(|entry| {
        let path = repo.join(&entry.path);
        path.join(".git").exists()
            && git::read(
                &path,
                [
                    "rev-list",
                    "--max-count=1",
                    &entry.recorded,
                    "--not",
                    "--remotes",
                ],
            )
            .is_ok_and(|output| !output.is_empty())
    });
    unpushed
        .map(|entry| entry.path.display().to_string())
        .collect()
}
