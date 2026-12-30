//! Smart Submodule Sync. Setiap repo berbagi satu hasil commit dan push
//! dengan langkah yang bergantung padanya. Hash baru hanya boleh berasal
//! dari commit pointer yang sudah diperiksa.

use std::{
    cmp::Reverse,
    collections::HashMap,
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use crate::{
    Branch, Cancel, GitError, Head, PushTarget, RemoteEntry, RepoKind, RepoNode, RepoState,
    Workspace, git, ongoing, paths::path_bytes, remote, repository_root, submodule,
};

fn changed(repo: &Path) -> GitError {
    GitError::Failed(format!(
        "{} has changed since the plan was made. Review the plan again.",
        repo.display()
    ))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Destination {
    remote: RemoteEntry,
    branch: String,
    upstream: Option<String>,
    tracking: Option<String>,
}

impl Destination {
    fn read(repo: &Path, branch: &str, config: &crate::PushConfig) -> Result<Self, GitError> {
        let resolved = config.resolved_branch();
        let name = if let Some((remote, _)) = resolved {
            remote.to_owned()
        } else if config.remembered() {
            return Err(GitError::Failed(
                "Review the saved push destination first.".into(),
            ));
        } else {
            remote::publish_remote(repo, branch)?
        };
        let remote = remote::remotes(repo)?
            .into_iter()
            .find(|entry| entry.name == name)
            .ok_or_else(|| {
                GitError::Failed(format!("Review the push remote for {branch} first."))
            })?;
        if remote.push.as_ref().is_some_and(|url| url.contains('\n')) {
            return Err(GitError::Failed(format!(
                "{name} has multiple push addresses. Push this repository separately."
            )));
        }
        let tracking = remote::setting(repo, &format!("branch.{branch}.remote"));
        let upstream = remote::setting(repo, &format!("branch.{branch}.merge"));
        let destination = if let Some((_, dst)) = resolved {
            dst
        } else if tracking.as_deref() == Some(&name)
            && let Some(merge) = &upstream
        {
            merge.strip_prefix("refs/heads/").ok_or_else(|| {
                GitError::Failed(format!("Choose an upstream branch for {branch} first."))
            })?
        } else {
            branch
        };
        let reference = format!("refs/heads/{destination}");
        git::read(repo, ["check-ref-format", &reference])?;
        Ok(Self {
            remote,
            branch: destination.to_owned(),
            upstream,
            tracking,
        })
    }
}

/// Data yang disetujui pengguna dan hasil yang hanya boleh diisi sekali.
#[derive(Debug, PartialEq, Eq)]
pub struct SyncReview {
    before: PushTarget,
    identity: Option<Arc<String>>,
    destination: Destination,
    outgoing: Vec<String>,
    ahead: u32,
    pull_tip: Option<String>,
    created: Option<OnceLock<String>>,
    pushed: Option<OnceLock<PushProof>>,
    retry: OnceLock<crate::PushReceipt>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PushProof {
    Sent,
    Checked,
}

impl SyncReview {
    pub fn needs_fetch(&self) -> bool {
        self.pushed.as_ref().and_then(OnceLock::get) == Some(&PushProof::Checked)
    }

    pub fn remote(&self) -> &RemoteEntry {
        &self.destination.remote
    }

    pub fn remote_branch(&self) -> &str {
        &self.destination.branch
    }

    pub fn branch(&self) -> &str {
        &self.before.branch
    }

    pub fn outgoing(&self) -> &[String] {
        &self.outgoing
    }

    pub fn identity(&self) -> Option<&str> {
        self.identity.as_deref().map(String::as_str)
    }

    pub fn ahead(&self) -> u32 {
        self.ahead
    }

    pub fn created(&self) -> Option<&str> {
        self.created.as_ref()?.get().map(String::as_str)
    }

    fn tip(&self, repo: &Path) -> Result<&str, GitError> {
        match &self.created {
            Some(result) => result
                .get()
                .map(String::as_str)
                .ok_or_else(|| changed(repo)),
            None => Ok(&self.before.commit),
        }
    }

    fn verify_pull(&self, repo: &Path, tip: &str, upstream: &str) -> Result<(), GitError> {
        self.verify(repo, &self.before.commit)?;
        let status = crate::RepoStatus::read_at_root(repo)?;
        if self.pull_tip.as_deref() != Some(tip)
            || status.branch.upstream.as_deref() != Some(upstream)
            || !status.staged.is_empty()
        {
            return Err(changed(repo));
        }
        git::check_tree_change(repo, tip, upstream)
    }

    fn verify(&self, repo: &Path, expected: &str) -> Result<(), GitError> {
        if repository_root(repo)? != repo {
            return Err(changed(repo));
        }
        if self.identity().is_some()
            && crate::effective_identity(repo).as_deref() != self.identity()
        {
            return Err(GitError::Failed(
                "Git identity changed. Review the sync plan again.".into(),
            ));
        }
        let now = Branch::read(repo)?;
        if now.head != Head::Branch(self.before.branch.clone()) {
            return Err(GitError::Failed(format!(
                "This repository is on {} now, not {}, so nothing was committed or pushed.",
                now.label(),
                self.before.branch
            )));
        }
        let sent = self
            .pushed
            .as_ref()
            .is_some_and(|result| result.get().is_some());
        let created = u32::from(self.created().is_some());
        if now.oid.as_deref() != Some(expected)
            || now.push_config != self.before.push_config
            || (!sent && now.outgoing.unwrap_or(now.ahead) != self.ahead.saturating_add(created))
            || (now.behind > 0 && self.pull_tip.is_none())
            || (self.pull_tip.is_some()
                && (now.ahead != 0
                    || now.behind == 0
                    || Some(upstream_oid(repo)?) != self.pull_tip))
            || Destination::read(repo, self.branch(), &now.push_config)? != self.destination
        {
            return Err(changed(repo));
        }
        if git::directory(repo).join("index.lock").exists() {
            return Err(GitError::Failed(
                "The Git index is locked. Wait and review the plan again.".into(),
            ));
        }
        if git::has_conflicts(repo) {
            return Err(GitError::Failed("Resolve the conflicts first.".into()));
        }
        ongoing::refuse(repo)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerUpdate {
    /// Path submodule relatif terhadap induknya.
    pub path: PathBuf,
    pub recorded: String,
    /// HEAD saat pratinjau. Jika anak juga membuat commit, hasilnya menggantikan hash ini.
    pub oid: String,
    child: Arc<SyncReview>,
}

impl PointerUpdate {
    pub fn child(&self) -> &SyncReview {
        &self.child
    }

    pub fn follows_commit(&self) -> bool {
        self.child.created.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncStep {
    Pull {
        repo: PathBuf,
        upstream: String,
        tip: String,
        review: Arc<SyncReview>,
    },
    CommitStaged {
        repo: PathBuf,
        plan: Arc<crate::CommitPlan>,
        group: crate::CommitGroup,
        review: Arc<SyncReview>,
    },
    CommitPointers {
        repo: PathBuf,
        pointers: Vec<PointerUpdate>,
        branch: String,
        message: String,
        review: Arc<SyncReview>,
    },
    Push {
        repo: PathBuf,
        target: PushTarget,
        after_commit: bool,
        review: Arc<SyncReview>,
    },
}

impl SyncStep {
    pub fn repo(&self) -> &Path {
        match self {
            Self::Pull { repo, .. }
            | Self::CommitStaged { repo, .. }
            | Self::CommitPointers { repo, .. }
            | Self::Push { repo, .. } => repo,
        }
    }

    /// Sesudah CommitPointers, hash yang dikirim berbeda dari hash pratinjau.
    pub fn push_target(&self) -> Option<PushTarget> {
        let Self::Push { repo, review, .. } = self else {
            return None;
        };
        Some(PushTarget {
            commit: review.tip(repo).ok()?.to_owned(),
            ..review.before.clone()
        })
    }

    pub fn review(&self) -> &SyncReview {
        match self {
            Self::Pull { review, .. }
            | Self::CommitStaged { review, .. }
            | Self::CommitPointers { review, .. }
            | Self::Push { review, .. } => review,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncPlan {
    pub steps: Vec<SyncStep>,
    repos: Vec<PathBuf>,
}

impl SyncPlan {
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Termasuk anak yang sudah dikirim tetapi belum dicatat induknya.
    pub fn repos(&self) -> &[PathBuf] {
        &self.repos
    }

    /// Hanya untuk pratinjau baru. Tracking ref lokal bisa tertinggal sesudah
    /// server menerima Push tanpa mengirim balasan.
    pub fn recheck_push(
        &mut self,
        repo: &Path,
        saved: &crate::PushCheckpoint,
    ) -> Result<Option<(PushTarget, crate::PushReceipt)>, GitError> {
        use crate::PushReceipt;

        let retry = self.steps.iter().position(|step| {
            matches!(step, SyncStep::Push { repo: path, after_commit: false, target, .. }
                if path == repo && target.commit == saved.commit())
        });
        let planned = retry.map(|i| &self.steps[i].review().before).or_else(|| {
            self.steps.iter().find_map(|step| {
                let SyncStep::CommitPointers {
                    repo: parent,
                    pointers,
                    ..
                } = step
                else {
                    return None;
                };
                pointers
                    .iter()
                    .find(|p| {
                        !p.follows_commit()
                            && p.oid == saved.commit()
                            && parent.join(&p.path) == repo
                    })
                    .map(|p| &p.child.before)
            })
        });
        let Some(planned) = planned else {
            return Ok(None);
        };
        let uncertain = || {
            GitError::Failed(format!(
                "Push status unknown for {} → {}. Check the original repository, destination and connection before reviewing again.",
                repo.display(),
                saved.label()
            ))
        };
        let Some((target, receipt)) = saved.check(repo) else {
            return Err(uncertain());
        };
        if *planned != target {
            // Konfirmasi Push once ke fork tidak berlaku untuk tujuan Sync.
            return Ok(None);
        }
        match (receipt, retry) {
            (PushReceipt::Found, Some(index)) => {
                let pushed = self.steps[index]
                    .review()
                    .pushed
                    .as_ref()
                    .ok_or_else(uncertain)?;
                pushed.set(PushProof::Checked).map_err(|_| changed(repo))?;
                self.steps.remove(index);
            }
            (PushReceipt::Found, None) => {}
            (PushReceipt::Missing | PushReceipt::BranchMissing, Some(index)) => {
                self.steps[index]
                    .review()
                    .retry
                    .set(receipt)
                    .map_err(|_| changed(repo))?;
            }
            (PushReceipt::Missing | PushReceipt::BranchMissing, None) => {
                // Jangan izinkan pointer tanpa langkah Push hanya karena tracking ref usang.
                return Err(GitError::Failed(format!(
                    "Fetch {} in {} before reviewing again. The remote does not contain the commit.",
                    saved.label(),
                    repo.display()
                )));
            }
            (PushReceipt::Unknown, _) => return Err(uncertain()),
        }
        Ok(Some((target, receipt)))
    }

    /// Sebelum langkah pertama, periksa juga target langkah yang lebih akhir.
    pub fn verify(&self, cancel: &Cancel) -> Result<(), GitError> {
        for step in &self.steps {
            check_stop(cancel)?;
            let review = step.review();
            match step {
                SyncStep::Pull {
                    repo,
                    tip,
                    upstream,
                    ..
                } => {
                    review.verify_pull(repo, tip, upstream)?;
                }
                SyncStep::CommitStaged { repo, plan, .. } => {
                    review.verify(repo, &review.before.commit)?;
                    plan.check(repo, Some(&review.before.commit))?;
                }
                SyncStep::CommitPointers { repo, pointers, .. } => {
                    review.verify(repo, &review.before.commit)?;
                    verify_pointers(repo, pointers, false, cancel)?;
                }
                SyncStep::Push {
                    repo,
                    after_commit: false,
                    ..
                } => {
                    review.verify(repo, &review.before.commit)?;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn upstream_oid(repo: &Path) -> Result<String, GitError> {
    let oid = git::read(repo, ["rev-parse", "--verify", "@{upstream}^{commit}"])?;
    Ok(String::from_utf8_lossy(&oid).trim().to_owned())
}

/// Satu fase per persetujuan. Setelah HEAD berubah, baca lagi relasi
/// gitlink dan tujuan push sebelum menawarkan langkah berikutnya.
pub fn plan_workspace_sync(
    selected: &[PathBuf],
    commit_staged: &[PathBuf],
) -> Result<SyncPlan, GitError> {
    let mut all = Workspace::open_many(selected)?;
    all.repos.retain(|r| selected.contains(&r.path));
    for path in selected {
        let Some(repo) = all.find(path) else {
            return Err(changed(path));
        };
        match &repo.state {
            RepoState::Failed(e) => return Err(e.clone()),
            RepoState::Uninitialized => return Err(changed(path)),
            RepoState::Ready(status) => {
                if !status.conflicts.is_empty() || status.ongoing.is_some() || status.lock.is_some()
                {
                    return Err(GitError::Failed(format!(
                        "Finish the operation or resolve conflicts in {} first.",
                        path.display()
                    )));
                }
                if status.branch.has_remote
                    && status.branch.oid.is_some()
                    && !status.branch.is_detached()
                    && status.branch.push_config.problem().is_none()
                    && status.branch.outgoing.is_none()
                {
                    return Err(GitError::Failed(format!(
                        "{} has no verified push tracking branch. Fetch the destination or publish it separately first.",
                        path.display()
                    )));
                }
                if let Some(problem) = status.branch.push_config.problem() {
                    return Err(GitError::Failed(format!("{} · {problem}", path.display())));
                }
            }
        }
    }
    let mut steps = Vec::new();
    for node in &all.repos {
        let status = node.status().unwrap();
        let branch = &status.branch;
        if branch.behind == 0 {
            continue;
        }
        if branch.ahead > 0 || !status.staged.is_empty() {
            return Err(GitError::Failed(format!(
                "{} needs a separate Pull. Review divergent commits or staged changes first.",
                node.path.display()
            )));
        }
        let upstream = branch.upstream.clone().ok_or_else(|| changed(&node.path))?;
        let tip = upstream_oid(&node.path)?;
        git::check_tree_change(&node.path, &tip, &upstream)?;
        let review = Arc::new(review(node, branch, false, false, Some(tip.clone()))?);
        steps.push(SyncStep::Pull {
            repo: node.path.clone(),
            upstream,
            tip,
            review,
        });
    }
    if steps.is_empty() {
        all.repos.sort_by_key(|node| Reverse(node.depth));
        for node in &all.repos {
            let status = node.status().unwrap();
            if !commit_staged.contains(&node.path) || status.staged.is_empty() {
                continue;
            }
            if status.staged.iter().any(|c| c.is_submodule) {
                return Err(GitError::Failed(format!(
                    "Review staged pointers in {} separately.",
                    node.path.display()
                )));
            }
            let plan = crate::CommitPlan::new(&node.path)?;
            let paths = status.staged.iter().map(|c| c.path.clone()).collect();
            let group = plan.group_for(&status.branch, &paths)?;
            let review = Arc::new(review(node, &status.branch, false, false, None)?);
            steps.push(SyncStep::CommitStaged {
                repo: node.path.clone(),
                plan: Arc::new(plan),
                group,
                review,
            });
        }
    }
    if steps.is_empty() {
        return plan(&all);
    }
    Ok(SyncPlan {
        steps,
        repos: all.repos.into_iter().map(|node| node.path).collect(),
    })
}

/// Tinjau dari bawah agar commit baru di tengah ikut dicatat oleh semua induk.
pub fn plan(workspace: &Workspace) -> Result<SyncPlan, GitError> {
    let mut repos = workspace.repos.iter().collect::<Vec<_>>();
    repos.sort_by_key(|repo| Reverse(repo.depth));
    let mut steps = Vec::new();
    let mut pending = HashMap::<PathBuf, Vec<PointerUpdate>>::new();
    let mut involved = Vec::new();
    for repo in repos {
        let status = match &repo.state {
            RepoState::Ready(status) => status,
            RepoState::Failed(error) => return Err(error.clone()),
            RepoState::Uninitialized => continue,
        };
        if status.staged.iter().any(|change| change.is_submodule) {
            return Err(GitError::Failed(format!(
                "Commit or unstage the staged submodule pointers in {} first.",
                repo.name()
            )));
        }
        let pointers = pending.remove(&repo.path).unwrap_or_default();
        let will_commit = !pointers.is_empty();
        let update = needs_update(repo, will_commit)?;
        let will_push = status.branch.outgoing.unwrap_or(status.branch.ahead) > 0 || will_commit;
        if !will_push && !update {
            continue;
        }
        if !status.conflicts.is_empty() || status.ongoing.is_some() {
            return Err(GitError::Failed(format!(
                "Resolve conflicts and finish the ongoing operation in {} first.",
                repo.name()
            )));
        }
        let review = Arc::new(review(repo, &status.branch, will_commit, will_push, None)?);
        involved.push(repo.path.clone());
        if update
            && let RepoKind::Submodule {
                parent,
                path,
                recorded,
                ..
            } = &repo.kind
        {
            pending
                .entry(parent.clone())
                .or_default()
                .push(PointerUpdate {
                    path: path.clone(),
                    recorded: recorded.clone(),
                    oid: review.before.commit.clone(),
                    child: review.clone(),
                });
        }
        if will_commit {
            steps.push(SyncStep::CommitPointers {
                repo: repo.path.clone(),
                message: pointer_message(&pointers),
                branch: review.before.branch.clone(),
                pointers,
                review: review.clone(),
            });
        }
        if will_push {
            steps.push(SyncStep::Push {
                repo: repo.path.clone(),
                after_commit: will_commit,
                target: review.before.clone(),
                review,
            });
        }
    }
    Ok(SyncPlan {
        steps,
        repos: involved,
    })
}

fn review(
    repo: &RepoNode,
    branch: &Branch,
    commit: bool,
    push: bool,
    pull_tip: Option<String>,
) -> Result<SyncReview, GitError> {
    let name = repo.name();
    let before = branch.push_target().ok_or_else(|| {
        GitError::Failed(format!(
            "{name} has a detached HEAD or no commit. Check out a branch with a commit first."
        ))
    })?;
    if !branch.has_remote {
        return Err(GitError::Failed(format!(
            "{name} has no remote to push to."
        )));
    }
    if branch.behind > 0 && pull_tip.is_none() {
        return Err(GitError::Failed(format!(
            "Pull the remote changes in {name} first."
        )));
    }
    let destination = Destination::read(&repo.path, &before.branch, &before.push_config)?;
    let mut outgoing = Vec::new();
    let ahead = branch.outgoing.unwrap_or(branch.ahead);
    if ahead > 0 {
        let mut args = vec![
            "log",
            "--no-show-signature",
            "--no-color",
            "-10",
            "--format=%h %s",
            &before.commit,
            "--not",
        ];
        args.push(
            if let Some(reference) = branch.push_config.tracking_ref()
                && branch.outgoing.is_some()
            {
                reference
            } else if branch.upstream.is_some() {
                "@{upstream}"
            } else {
                "--remotes"
            },
        );
        args.push("--");
        let output = git::read(&repo.path, args)?;
        outgoing = String::from_utf8_lossy(&output)
            .lines()
            .map(str::to_owned)
            .collect();
    }
    Ok(SyncReview {
        identity: repo.status().and_then(|s| s.identity.clone()),
        before,
        destination,
        pull_tip,
        outgoing,
        ahead,
        created: commit.then(OnceLock::new),
        pushed: push.then(OnceLock::new),
        retry: OnceLock::new(),
    })
}

fn needs_update(repo: &RepoNode, will_commit: bool) -> Result<bool, GitError> {
    let RepoKind::Submodule { recorded, .. } = &repo.kind else {
        return Ok(false);
    };
    let Some(oid) = repo.status().and_then(|s| s.branch.oid.as_ref()) else {
        return Err(changed(&repo.path));
    };
    if recorded == oid {
        return Ok(will_commit);
    }
    match repo.drift {
        Some(drift) if drift.ahead > 0 && drift.behind == 0 => {}
        Some(drift) if drift.ahead == 0 => {
            return Err(GitError::Failed(format!(
                "{} is behind the commit its parent records. Update the submodule first.",
                repo.name()
            )));
        }
        Some(_) => {
            return Err(GitError::Failed(format!(
                "{} and the commit its parent records have diverged. Update the submodule first.",
                repo.name()
            )));
        }
        None => {
            return Err(GitError::Failed(format!(
                "{} records a commit that is not here yet. Update the submodule first.",
                repo.name()
            )));
        }
    }
    Ok(true)
}

fn pointer_message(pointers: &[PointerUpdate]) -> String {
    let names = pointers
        .iter()
        .map(|pointer| pointer.path.display().to_string())
        .collect::<Vec<_>>();
    match names.as_slice() {
        [only] => format!("Update submodule {only}"),
        _ => format!("Update submodules: {}", names.join(", ")),
    }
}

fn verify_pointers(
    repo: &Path,
    pointers: &[PointerUpdate],
    ready: bool,
    cancel: &Cancel,
) -> Result<(), GitError> {
    let recorded = submodule::list(repo)?
        .into_iter()
        .map(|entry| (entry.path, entry.recorded))
        .collect::<HashMap<_, _>>();
    for pointer in pointers {
        check_stop(cancel)?;
        let path = repo.join(&pointer.path);
        if recorded.get(&pointer.path) != Some(&pointer.recorded) {
            return Err(changed(&path));
        }
        let child = &pointer.child;
        // Saat pemeriksaan awal, anak yang punya langkah push sudah diperiksa.
        if !ready && child.pushed.is_some() && !child.needs_fetch() {
            continue;
        }
        let expected = if ready {
            child.tip(&path)?
        } else {
            &pointer.oid
        };
        child.verify(&path, expected)?;
        if ready && child.needs_fetch() {
            refresh_confirmed_child(&path, child, expected, cancel)?;
            child.verify(&path, expected)?;
        }
        if ready
            && child
                .pushed
                .as_ref()
                .is_some_and(|result| result.get().is_none())
        {
            return Err(GitError::Failed(format!(
                "Push {} before updating its parent.",
                pointer.path.display()
            )));
        }
    }
    Ok(())
}

// Git memeriksa tracking ref anak saat Push induk dengan --recurse-submodules=check.
// Perbarui hanya ref tujuan yang disetujui, setelah pengguna menerima pratinjau.
fn refresh_confirmed_child(
    path: &Path,
    child: &SyncReview,
    expected: &str,
    cancel: &Cancel,
) -> Result<(), GitError> {
    let tracking = child.before.push_config.tracking_ref()
        .filter(|reference| reference.starts_with("refs/remotes/"))
        .ok_or_else(|| GitError::Failed(format!(
            "No remote-tracking ref for {}/{}. Fetch the confirmed commit before updating its parent.",
            child.remote().name, child.remote_branch()
        )))?;
    let spec = format!("refs/heads/{}:{tracking}", child.remote_branch());
    git::write_until(
        path,
        [
            "fetch",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            "--no-tags",
            "--no-prune",
            "--refmap=",
            "--",
            &child.remote().name,
            &spec,
        ],
        Vec::new(),
        cancel,
        "Fetch cancelled.",
    )?;
    if git::includes_commit(path, tracking, expected)? != crate::PushReceipt::Found {
        return Err(changed(path));
    }
    Ok(())
}

fn check_stop(cancel: &Cancel) -> Result<(), GitError> {
    if cancel.is_requested() {
        return Err(GitError::Cancelled("Sync stopped before this step."));
    }
    Ok(())
}

/// Jalankan satu langkah. Hash hasil commit digunakan oleh push di repo ini
/// serta oleh commit di induk langsung, termasuk pada submodule bertingkat.
pub fn run(step: &SyncStep, cancel: &Cancel) -> Result<String, GitError> {
    check_stop(cancel)?;
    let repo = step.repo();
    let review = step.review();
    match step {
        SyncStep::Pull { tip, upstream, .. } => {
            review.verify_pull(repo, tip, upstream)?;
            git::write_until(
                repo,
                ["fetch", "--quiet", "--no-recurse-submodules"],
                Vec::new(),
                cancel,
                "Fetch cancelled.",
            )?;
            // Jangan gabungkan commit baru yang belum disetujui.
            review.verify_pull(repo, tip, upstream)?;
            check_stop(cancel)?;
            git::write(
                repo,
                [
                    "-c",
                    "submodule.recurse=false",
                    "merge",
                    "--ff-only",
                    "--no-overwrite-ignore",
                    "--no-autostash",
                    "--no-edit",
                    tip,
                ],
                Vec::new(),
            )?;
            if Branch::read(repo)?.oid.as_ref() != Some(tip) {
                return Err(changed(repo));
            }
            Ok(tip.clone())
        }
        SyncStep::CommitStaged { plan, group, .. } => {
            review.verify(repo, &review.before.commit)?;
            plan.commit(repo, std::slice::from_ref(group), cancel)?
                .pop()
                .ok_or_else(|| changed(repo))
        }
        SyncStep::CommitPointers {
            pointers, message, ..
        } => {
            review.verify(repo, &review.before.commit)?;
            verify_pointers(repo, pointers, true, cancel)?;
            let result = review.created.as_ref().ok_or_else(|| changed(repo))?;
            if result.get().is_some() {
                return Err(changed(repo));
            }
            // Setelah git commit dimulai, Stop hanya membatalkan langkah berikutnya.
            check_stop(cancel)?;
            let mut args: Vec<&OsStr> = [
                "--literal-pathspecs",
                "commit",
                "--quiet",
                "--only",
                "-m",
                message,
                "--",
            ]
            .into_iter()
            .map(OsStr::new)
            .collect();
            args.extend(pointers.iter().map(|pointer| pointer.path.as_os_str()));
            git::write(repo, args, Vec::new())?;
            let oid = verify_commit(repo, &review.before.commit, pointers)?;
            result.set(oid.clone()).map_err(|_| changed(repo))?;
            Ok(oid)
        }
        SyncStep::Push { .. } => {
            let oid = review.tip(repo)?;
            review.verify(repo, oid)?;
            let result = review.pushed.as_ref().ok_or_else(|| changed(repo))?;
            if result.get().is_some() {
                return Err(changed(repo));
            }
            if let Some(previous) = review.retry.get() {
                // Server mungkin baru menyelesaikan Push pertama sesudah pratinjau.
                if &crate::check_push(repo, &review.before)? != previous {
                    return Err(changed(repo));
                }
                check_stop(cancel)?;
            }
            // Satu hash dan satu ref yang ditinjau. Jangan biarkan konfigurasi
            // push matching, tag, atau rekursi menambah target yang lain.
            let refspec = format!("{oid}:refs/heads/{}", review.remote_branch());
            git::write_until(
                repo,
                [
                    "push",
                    "--quiet",
                    "--no-follow-tags",
                    "--recurse-submodules=check",
                    "--",
                    &review.remote().name,
                    &refspec,
                ],
                Vec::new(),
                cancel,
                remote::PUSH_CANCELLED,
            )?;
            result.set(PushProof::Sent).map_err(|_| changed(repo))?;
            Ok(oid.to_owned())
        }
    }
}

/// Hook bisa mengubah index atau bahkan membuat commit lain. Jangan pernah
/// mengirim hasil itu sebagai pengganti commit pointer yang disetujui.
fn verify_commit(
    repo: &Path,
    before: &str,
    pointers: &[PointerUpdate],
) -> Result<String, GitError> {
    let unexpected = || {
        GitError::Failed(
            "A local commit was made, but it differs from the reviewed pointers. \
             Check History before pushing."
                .into(),
        )
    };
    let output = git::read(
        repo,
        [
            "--no-replace-objects",
            "rev-list",
            "--parents",
            "-1",
            "HEAD",
        ],
    )?;
    let text = String::from_utf8_lossy(&output);
    let fields = text.split_whitespace().collect::<Vec<_>>();
    let [oid, parent] = fields.as_slice() else {
        return Err(unexpected());
    };
    if *parent != before {
        return Err(unexpected());
    }
    let diff = git::read(
        repo,
        [
            "--no-replace-objects",
            "diff-tree",
            "--no-renames",
            "--no-abbrev",
            "--raw",
            "-r",
            "-z",
            "--ignore-submodules=none",
            before,
            oid,
            "--",
        ],
    )?;
    let mut expected = Vec::new();
    for pointer in pointers {
        let tip = pointer.child.tip(&repo.join(&pointer.path))?;
        expected.extend(format!(":160000 160000 {} {tip} M\0", pointer.recorded).as_bytes());
        expected.extend(path_bytes(&pointer.path)?);
        expected.push(0);
    }
    if diff != expected {
        return Err(unexpected());
    }
    Ok((*oid).to_owned())
}
