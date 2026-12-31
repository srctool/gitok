//! Menjalankan antrean tindakan, dan menampilkan hasilnya.

use crate::i18n::operations as operations_text;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use gitok_core::{Area, GitError, Merged, PushTarget, RepoState};
use gpui_kit::{App, AppContext as _, Context, Entity, Task, Window, component::input::InputState};

use super::{
    Gitok,
    chooser::project_name,
    fetching::make_way,
    notice::{self, Batch, BatchFailure, Done, Notice, Place},
    queue::{Action, Ending, Finished, Job, Kind, LaneKey, Outcome, Turn},
    repositories::short_path,
    rules,
};

const PULL_CONFLICTS: &str = operations_text::PULL_CONFLICT;
const MERGE_CONFLICTS: &str = operations_text::BOTH_CHANGED;
const STASH_CONFLICTS: &str = operations_text::RESOLVE_CONFLICTS_HINT;

impl Gitok {
    /// Alasan semua tindakan golongan `kind` belum bisa dilakukan di `repo`,
    /// menurut yang sedang berjalan dan keadaan repo yang terakhir dibaca.
    pub(super) fn refusal(&self, repo: &Path, kind: Kind) -> Option<&'static str> {
        if !self.git_ready() {
            return Some(operations_text::CHECK_GIT);
        }
        self.operations.refusal(repo, kind).or_else(|| {
            match &self.project.workspace()?.find(repo)?.state {
                RepoState::Ready(status) => rules::blocked(status, kind),
                RepoState::Uninitialized if kind == Kind::Initialize => None,
                RepoState::Uninitialized => Some(operations_text::INITIALIZE_FIRST),
                RepoState::Failed(_) => Some(operations_text::REFRESH_FIRST),
            }
        })
    }

    /// Alasan `action` ini belum bisa dilakukan di `repo`. Dipakai oleh tombol,
    /// pintasan keyboard, dan [`Self::act`], supaya ketiganya selalu sama.
    pub(super) fn refusal_of(&self, repo: &Path, action: &Action) -> Option<&'static str> {
        if let Action::Push(target) = action
            && self.confirmed_pushes.get(repo) == Some(target)
        {
            return Some(operations_text::PUSH_CONFIRMED);
        }
        if !self.git_ready() {
            return Some(operations_text::CHECK_GIT);
        }
        if self
            .navigation
            .repo()
            .is_some_and(|current| current == repo)
            && let Some(file) = &self.navigation.tab().file
            && file.reviewing()
            && match action {
                Action::Stage(files) | Action::Unstage(files) | Action::Discard(files) => {
                    files.iter().any(|c| c.path == file.change.path)
                }
                Action::StageHunk(c, _)
                | Action::UnstageHunk(c, _)
                | Action::DiscardHunk(c, _)
                | Action::StashSelection(c, _) => c.path == file.change.path,
                _ => false,
            }
        {
            return Some(operations_text::RESTORE_DIFF_FIRST);
        }
        self.refusal(repo, action.kind()).or_else(|| {
            let status = self.project.workspace()?.find(repo)?.status()?;
            let is_shown = self.navigation.repo().is_some_and(|shown| shown == repo);
            let listing = self.navigation.tab().listing.as_ref();
            let listing = listing
                .filter(|_| is_shown)
                .and_then(|all| all.as_ref().ok());
            rules::incomplete(status, listing, action)
        })
    }

    /// Terima `action`, atau jelaskan mengapa belum bisa.
    pub(super) fn act(
        &mut self,
        repo: PathBuf,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.enqueue_action(repo, action, None, window, cx);
    }

    pub(super) fn enqueue_action(
        &mut self,
        repo: PathBuf,
        action: Action,
        reviewed_list: Option<&gitok_core::RepoStatus>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Dialog lama bisa disetujui setelah proyeknya ditinggalkan.
        let Some(project) = self.project.workspace().and_then(|all| all.root_for(&repo)) else {
            return;
        };
        if let Some(reason) = self.refusal_of(&repo, &action) {
            // Klik kedua sebelum tombolnya sempat dimatikan bukan kesalahan.
            let kind = action.kind();
            let is_repeated =
                self.operations.is_doing(&repo, kind) || self.operations.is_outdated(&repo, kind);
            if !is_repeated {
                self.report(&repo, operations_text::refusal(reason));
                cx.notify();
            }
            return;
        }
        let mut job = Job::new(project, repo, action);
        if let Some(status) = reviewed_list.or_else(|| {
            self.project
                .workspace()
                .and_then(|all| all.find(&job.repo))
                .and_then(|node| node.status())
        }) {
            job.review_changes(status);
        }
        if matches!(
            job.action,
            Action::Commit { .. }
                | Action::Amend(..)
                | Action::Grouped(..)
                | Action::Fixups(_)
                | Action::Merge { .. }
                | Action::RebaseLayer(_)
                | Action::Replay(..)
                | Action::Pull { .. }
        ) {
            job.reviewed_identity = self
                .project
                .workspace()
                .and_then(|all| all.find(&job.repo))
                .and_then(|node| node.status())
                .and_then(|status| status.identity.clone());
        }
        if let Some(warning) = self.protection_warning(&job.repo, &job.action) {
            self.review_protection(job, warning, window, cx);
            return;
        }
        self.start_reviewed(job, window, cx);
    }

    pub(super) fn start_reviewed(&mut self, job: Job, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_news();
        let lane = self.enqueue_job(job);
        self.work(lane, window, cx);
    }

    /// Seperti [`Self::act`], di repo yang sedang ditampilkan. `None` berarti
    /// isi tabnya belum selesai dibaca.
    pub(super) fn act_here(
        &mut self,
        action: Option<Action>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let (Some(repo), Some(action)) = (self.navigation.repo().cloned(), action) {
            self.act(repo, action, window, cx);
        }
    }

    pub(super) fn enqueue_job(&mut self, mut job: Job) -> Option<LaneKey> {
        job.session = Some(self.project.session.clone());
        if let Some(status) = self
            .project
            .workspace()
            .and_then(|w| w.find(&job.repo))
            .and_then(|r| r.status())
        {
            job.capture_context(status);
        }
        self.operations.enqueue(job)
    }

    /// Kerjakan semua yang mengantre di `lane`. `None` berarti sudah ada yang
    /// mengerjakannya.
    pub(super) fn work(
        &mut self,
        lane: Option<LaneKey>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        self.checkpoint_operations(cx);
        let Some(lane) = lane else { return };
        if self.clock.is_none() {
            self.clock = Some(watch_time(cx));
        }
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let job = this.read_with(cx, |this, _| this.operations.next(&lane));
                let Ok(Some(job)) = job else { return };
                if make_way(&this, &job, cx).await.is_none() {
                    return;
                }
                // Saat itulah keterangan prosesnya muncul, bila masih berjalan.
                let _redraw = this.update(cx, |_, cx| redraw_after(job.quiet_left(), cx));
                let branch = this
                    .read_with(cx, |app, _| {
                        app.project.workspace()?.find(&job.repo)?.status().map(|s| {
                            job.capture_context(s);
                            super::repositories::branch_label(&s.branch)
                        })
                    })
                    .ok()
                    .flatten();
                let running = job.clone();
                let Ok(log) = this.update(cx, |app, cx| {
                    let log = app.activity.begin_log(&job);
                    cx.notify();
                    log
                }) else {
                    return;
                };
                let result = cx
                    .background_spawn(async move { log.capture(|| running.run()) })
                    .await;
                let finished = this.update_in(cx, |this, window, cx| {
                    this.record_activity(&job, branch, &result, cx);
                    this.finish(&lane, &job, result, window, cx);
                    this.checkpoint_operations(cx);
                });
                if finished.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn finish(
        &mut self,
        lane: &LaneKey,
        job: &Job,
        result: Result<Outcome, GitError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = job
            .session
            .as_ref()
            .is_none_or(|session| std::sync::Arc::ptr_eq(session, &self.project.session));
        let repo = &job.repo;
        if self.releases.record(job, &result) {
            cx.notify();
        }
        if let Action::WorkspaceBranch(_, receipt) = &job.action {
            let _ = receipt.set(result.as_ref().map(|_| ()).map_err(ToString::to_string));
            cx.notify();
        }
        let finished = self.operations.finish(lane, Ending::from(&result));
        if let Err(error) = &result {
            self.git_lost(error, window, cx);
        }
        if finished.turn.is_some() {
            self.target_result(
                job,
                result.as_ref().err().map(ToString::to_string),
                finished.then.is_some(),
                cx,
            );
        }
        if let Action::SmartSync(plan, index) = &job.action {
            let failed = result.is_err();
            if current
                && !job.stale_diagnosis()
                && let Some(target) = plan.steps[*index].push_target()
                && target.push_config.label().is_some()
                && self.project.contains(repo)
            {
                let action = Action::Push(target.clone());
                if let Err(error) = &result {
                    self.tell(
                        repo,
                        notice::Kind::Operation {
                            repo: repo.clone(),
                            step: action.name(),
                            diagnosis: job.diagnosis(),
                            review: None,
                            expanded: false,
                            push: Some(Box::new(super::push_check::PushCheck::new(job, target))),
                        },
                        gitok_core::redact_diagnostic(&error.to_string()),
                    );
                } else {
                    self.project.problems.resolved(repo, &action);
                    self.confirmed_pushes.insert(repo.clone(), target);
                }
            }
            self.sync_progress(plan, *index, result.err(), finished.then.is_some(), cx);
            if let Some(next) = finished.then {
                let next = self.operations.enqueue(next);
                self.work(next.filter(|next| next != lane), window, cx);
            } else {
                self.refresh(window, cx);
                self.quit_when_done(failed, window, cx);
            }
            cx.notify();
            return;
        }
        if job.action.kind() == Kind::Create {
            let failed = result.is_err();
            self.finish_setup(repo, result.err(), window, cx);
            self.quit_when_done(failed, window, cx);
            cx.notify();
            return;
        }
        if result.is_ok() && job.action.exchanges() {
            if let Action::Push(target) = &job.action {
                self.confirmed_pushes.insert(repo.clone(), target.clone());
            } else {
                self.confirmed_pushes.remove(repo);
            }
            // Push ke fork tidak membuktikan semua remote Fetch sudah pulih.
            if matches!(job.action, Action::Fetch) {
                self.record_fetch(repo);
            }
        }
        // Saat membuka proyek kita belum tahu apakah ia juga memuat repo ini.
        if finished.is_stale
            && (self.project.contains(repo)
                || self.project.workspace().is_none() && self.project.is_reading())
        {
            self.refresh(window, cx);
        }
        if let Action::Resolve(conflict, _) = &job.action {
            self.finish_resolution(
                conflict,
                result.as_ref().err().map(ToString::to_string),
                window,
                cx,
            );
        }
        if let Some(bounds) = job.rebased.get()
            && current
            && result.is_ok()
        {
            self.rebases
                .record(repo, &self.project.session, bounds.clone());
        }
        if job.action.kind() == Kind::Replay && self.navigation.repo() == Some(repo) {
            self.show_page(super::navigation::Page::Changes, cx);
        }
        if job.action.kind() == Kind::Rewrite {
            self.finish_review(
                &job.action,
                result.as_ref().err().map(ToString::to_string),
                window,
                cx,
            );
        }
        if matches!(
            &result,
            Ok(Outcome::Done | Outcome::Committed(_) | Outcome::Pulled(_) | Outcome::Merge(_))
        ) {
            if let (Action::Fixups(plan), Ok(Outcome::Committed(Some(head)))) =
                (&job.action, &result)
                && let Some(target) = plan.oldest_target()
            {
                self.fixup_reviews
                    .insert(repo.to_owned(), (head.clone(), target.to_owned()));
            }
            self.project.problems.resolved(repo, &job.action);
            self.settle(repo, &job.action, window, cx);
        }
        self.celebrate(job, &result, &finished, cx);
        // Antrean tetap diselesaikan, tetapi laporan lama tidak boleh
        // mengganti pesan untuk worktree atau tujuan lain.
        if result.is_err()
            && finished.then.is_none()
            && (job.stale_diagnosis() || (!current && !job.is_batch))
        {
            self.quit_when_done(true, window, cx);
            cx.notify();
            return;
        }
        if self.keep_batch_failure(job, &result, &finished) {
            self.quit_when_done(true, window, cx);
            cx.notify();
            return;
        }
        let mut kind = notice::Kind::Problem;
        let problem = match result {
            Ok(Outcome::NoMessage(reason)) => {
                kind = notice::Kind::NoMessage(repo.clone());
                Some(reason)
            }
            Ok(Outcome::Composed(message)) => self.fill(job, &message, window, cx),
            Ok(Outcome::Done | Outcome::Committed(_) | Outcome::Pulled(_)) => None,
            Ok(Outcome::StashConflicts) => {
                kind = notice::Kind::Conflicts(repo.clone());
                Some(STASH_CONFLICTS.to_owned())
            }
            Ok(Outcome::PullConflicts(message)) => {
                self.draft(repo, window, cx);
                self.drafts.suggest(repo, &message, window, cx);
                kind = notice::Kind::Conflicts(repo.clone());
                Some(PULL_CONFLICTS.to_owned())
            }
            Ok(Outcome::Merge(Merged::Conflicts { message })) => {
                self.draft(repo, window, cx);
                self.drafts.suggest(repo, &message, window, cx);
                kind = notice::Kind::Conflicts(repo.clone());
                Some(MERGE_CONFLICTS.to_owned())
            }
            Ok(Outcome::Merge(_)) => None,
            Err(error)
                if matches!(
                    error,
                    GitError::Failed(_)
                        | GitError::WriteFailed { .. }
                        | GitError::WouldOverwrite { .. }
                        | GitError::NotInstalled
                        | GitError::Unavailable(_)
                ) || matches!(job.action, Action::Push(_)) =>
            {
                kind = notice::Kind::Operation {
                    repo: repo.clone(),
                    step: job.action.name(),
                    diagnosis: job.diagnosis(),
                    review: match &error {
                        GitError::WouldOverwrite { path, .. } => Some(path.clone()),
                        _ => job.review_path.get().cloned(),
                    },
                    push: match &job.action {
                        Action::Push(target) if target.push_config.label().is_some() => Some(
                            Box::new(super::push_check::PushCheck::new(job, target.clone())),
                        ),
                        _ => None,
                    },
                    expanded: false,
                };
                Some(gitok_core::redact_diagnostic(&error.to_string()))
            }
            Err(error) => Some(error.to_string()),
        };
        let left = [
            (
                operations_text::CANCELLED_WHILE_WAITING,
                finished
                    .dropped
                    .iter()
                    .map(|key| crate::i18n::jobs::label(key))
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            (
                operations_text::NOT_PUSHED_YET,
                self.repo_names(&finished.not_pushed),
            ),
            (
                operations_text::NOT_FETCHED_YET,
                self.repo_names(&finished.not_fetched),
            ),
            (
                operations_text::NOT_FILLED_YET,
                self.repo_names(&finished.not_composed),
            ),
        ];
        let left = left.iter().filter(|(_, names)| !names.is_empty());
        let left = left.map(|(label, names)| operations_text::addressed(label, names));
        let has_failed = problem.is_some();
        let lines = problem.into_iter().chain(left).collect::<Vec<_>>();
        if !lines.is_empty() {
            self.tell(repo, kind, lines.join("\n"));
        }
        if let Some(next) = finished.then {
            // Jalur yang sama masih dipegang pemanggil, yang akan mengambil
            // langkah ini sendiri. Pekerja kedua akan menjalankannya dua kali.
            let next = self.operations.enqueue(next);
            self.work(next.filter(|next| next != lane), window, cx);
        }
        self.quit_when_done(has_failed, window, cx);
        cx.notify();
    }

    /// Ganti keterangan proses `job` dengan hasilnya, bila berhasil. Push All,
    /// Fetch All, dan Auto Commit all baru disebut berhasil setelah yang
    /// terakhir.
    fn celebrate(
        &mut self,
        job: &Job,
        result: &Result<Outcome, GitError>,
        finished: &Finished,
        cx: &mut Context<Self>,
    ) {
        if job.is_batch && job.action.kind() == Kind::Compose {
            // Gagal di satu repo tidak menghentikan repo lain, jadi hasilnya
            // dirangkum di akhir. Kotak pesannya sendiri diisi `fill`.
            let worked = matches!(result, Ok(Outcome::Composed(_)));
            if !worked {
                let reason = match result {
                    Err(error) => error.to_string(),
                    Ok(_) => operations_text::NO_MESSAGE.to_owned(),
                };
                let reason = reason.lines().next().unwrap_or_default().to_owned();
                self.compose_failures.push((job.repo.clone(), reason));
            }
            if finished.turn.is_some_and(Turn::is_last) {
                let total = finished.turn.map_or(1, |turn| turn.total);
                let filled = total - self.compose_failures.len();
                let failed = self
                    .compose_failures
                    .iter()
                    .map(|(repo, _)| self.repo_name(repo))
                    .collect::<Vec<_>>()
                    .join(", ");
                let text = operations_text::messages_ready(filled, total, &failed);
                self.compose_failures.clear();
                self.done = Some(match self.is_open_now(&job.project) {
                    true => Done::new(Place::ComposeAll, text, cx),
                    false => Done::new(
                        Place::Footer,
                        operations_text::addressed(&short_path(&job.project), &text),
                        cx,
                    ),
                });
            }
            return;
        }
        let Some(text) = result.as_ref().ok().and_then(|ok| job.success(ok)) else {
            return;
        };
        if matches!(job.action.kind(), Kind::Push | Kind::Fetch)
            && self
                .batch_failure
                .as_ref()
                .is_some_and(|one| one.repo == job.repo)
        {
            self.batch_failure = None;
        }
        self.done = Some(match finished.turn {
            None => {
                let text = self.addressed(&job.repo, text);
                Done::new(Place::Footer, text, cx)
            }
            Some(turn) if turn.is_last() => {
                // Teks sukses yang singkat tidak perlu diulang per repo.
                let text = match job.action.kind() {
                    Kind::Fetch => operations_text::fetched(turn.total),
                    _ => operations_text::pushed(turn.total),
                };
                if self.is_open_now(&job.project) {
                    let place = match job.action.kind() {
                        Kind::Fetch => Place::FetchAll,
                        _ => Place::PushAll,
                    };
                    Done::new(place, text, cx)
                } else {
                    Done::new(
                        Place::Footer,
                        operations_text::addressed(&short_path(&job.project), &text),
                        cx,
                    )
                }
            }
            Some(_) => return,
        });
    }

    /// Simpan kegagalan Push All atau Fetch All sampai pengguna menanganinya.
    /// `false` bila bukan itu yang terjadi.
    fn keep_batch_failure(
        &mut self,
        job: &Job,
        result: &Result<Outcome, GitError>,
        finished: &Finished,
    ) -> bool {
        let (Some(turn), Err(error)) = (finished.turn, result) else {
            return false;
        };
        if !job.is_batch {
            return false;
        }
        // Pengguna sendiri yang menghentikannya.
        if matches!(error, GitError::Cancelled(_)) {
            return false;
        }
        let repo = &job.repo;
        // Pesan ini juga dibaca setelah berpindah. Nama proyek ditambahkan
        // oleh tampilan saat pengguna berada di proyek lain.
        let name_in_project = |path: &Path| match path.strip_prefix(&job.project) {
            Ok(relative) if path != job.project => relative.display().to_string(),
            _ => project_name(path),
        };
        let name = name_in_project(repo);
        let remaining = |paths: &[PathBuf]| {
            paths
                .iter()
                .map(|path| name_in_project(path))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (batch, text) = match job.action.kind() {
            Kind::Fetch => (
                Batch::Fetch,
                operations_text::fetch_failed(&name, turn, &remaining(&finished.not_fetched)),
            ),
            Kind::Push => (
                Batch::Push,
                operations_text::push_failed(&name, turn, &remaining(&finished.not_pushed)),
            ),
            _ => return false,
        };
        self.batch_failure = Some(BatchFailure {
            diagnosis: job.diagnosis().map(|mut report| {
                std::sync::Arc::make_mut(&mut report).completed_steps =
                    turn.number.saturating_sub(1);
                report
            }),
            project: job.project.clone(),
            repo: repo.to_owned(),
            text: gitok_core::redact_diagnostic(&operations_text::with_details(&text, error))
                .into(),
            batch,
            expanded: false,
            push: match &job.action {
                Action::Push(target) if target.push_config.label().is_some() => Some(Box::new(
                    super::push_check::PushCheck::new(job, target.clone()),
                )),
                _ => None,
            },
        });
        true
    }

    /// Bereskan masukan yang sudah dipakai oleh `action`.
    fn settle(
        &mut self,
        repo: &Path,
        action: &Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let link = match action {
            Action::IssueBranch {
                name, slug, number, ..
            } => self.settings.link_issue(repo, name, slug, *number),
            Action::RenameBranch { branch, to } => {
                self.settings.move_issue_link(repo, &branch.name, Some(to))
            }
            Action::Cleanup(row) => self.settings.move_issue_link(repo, &row.branch.name, None),
            Action::DeleteBranch(branch) if !branch.is_remote => {
                self.settings.move_issue_link(repo, &branch.name, None)
            }
            Action::WorkspaceBranch(plan, _)
                if plan.intent() == gitok_core::BranchIntent::Create =>
            {
                self.settings
                    .move_issue_link(repo, plan.destination(), None)
            }
            Action::CreateBranch(name) | Action::RecoverBranch { name, .. } => {
                self.settings.move_issue_link(repo, name, None)
            }
            _ => Ok(()),
        };
        if let Err(error) = link {
            self.notice = Some(error.into());
        }
        match action {
            Action::Commit { message, .. } => self.drafts.committed(repo, message, window, cx),
            Action::CheckoutCommit { oid, .. } if self.reviewing(repo, oid) => {
                self.show_page(super::navigation::Page::Changes, cx);
            }
            Action::UndoCommit(revision) => {
                self.draft(repo, window, cx);
                self.drafts.suggest(repo, revision.message(), window, cx);
                if self.reviewing(repo, revision.oid()) {
                    self.show_page(super::navigation::Page::Changes, cx);
                }
            }
            Action::Amend(revision, _) if self.reviewing(repo, revision.oid()) => {
                self.close_commit(cx)
            }
            // Tanpa ini, folder yang sengaja dihapus tampil sebagai hilang.
            Action::RemoveWorktree(path) => {
                self.close_repository(path, window, cx);
                let _ = self.chooser.projects.forget(path);
            }
            // Kotak nama dan daftar stash hanya milik repo yang terlihat.
            _ if self.navigation.repo().is_none_or(|shown| shown != repo) => {}
            Action::CreateBranch(name) => clear(&self.branch_name, name, window, cx),
            Action::PullWorktree(plan) => self.open_worktree(plan.path().to_owned(), window, cx),
            Action::AddWorktree { branch, .. } => clear(&self.worktree_name, branch, window, cx),
            Action::Stash(message) => clear(&self.stash_message, message, window, cx),
            Action::AddRemote { name, url }
                if self.remote_editing.is_none()
                    && typed(&self.remote_name, cx) == *name
                    && typed(&self.remote_url, cx) == *url =>
            {
                self.cancel_edit_remote(window, cx);
            }
            Action::SetRemoteUrl { remote, url }
                if self.remote_editing.as_ref() == Some(remote)
                    && typed(&self.remote_url, cx) == *url =>
            {
                self.cancel_edit_remote(window, cx);
            }
            Action::RemoveRemote(remote) if self.remote_editing.as_ref() == Some(remote) => {
                self.cancel_edit_remote(window, cx);
            }
            Action::PopStash(stash) | Action::DropStash(stash) => self.forget_stash(stash),
            Action::Stage(all) => self.navigation.has_moved(repo, Area::Staged, all),
            Action::Unstage(all) => self.navigation.has_moved(repo, Area::Unstaged, all),
            Action::StageHunk(change, _) => self.navigation.has_moved(repo, Area::Staged, [change]),
            Action::UnstageHunk(change, _) => {
                self.navigation.has_moved(repo, Area::Unstaged, [change]);
            }
            _ => {}
        }
    }

    /// Tampilkan masalah di `repo`, yang belum tentu repo yang sedang dilihat.
    pub(super) fn report(&mut self, repo: &Path, text: String) {
        self.tell(repo, notice::Kind::Problem, text);
    }

    fn tell(&mut self, repo: &Path, kind: notice::Kind, text: String) {
        let text = if matches!(kind, notice::Kind::Conflicts(_)) {
            text
        } else {
            self.addressed(repo, text)
        }
        .into();
        let notice = Notice { kind, text };
        if self.project.contains(repo) {
            self.project.problems.remember(&notice);
            // Kegagalan di tab lain tetap tersedia lewat Health dan sidebar.
            if self.notice.is_some()
                && matches!(notice.kind, notice::Kind::Operation { .. })
                && self.navigation.repo().is_some_and(|shown| shown != repo)
            {
                return;
            }
        }
        self.notice = Some(notice);
    }

    /// Kabar tentang `repo`, dengan namanya bila bukan yang sedang ditampilkan.
    pub(super) fn addressed(&self, repo: &Path, text: String) -> String {
        if self.navigation.tab().all_changes.is_some() {
            return operations_text::project_message(&short_path(repo), &text);
        }
        if self.navigation.repo().is_some_and(|shown| shown == repo) {
            text
        } else {
            operations_text::addressed(&self.repo_name(repo), &text)
        }
    }

    fn repo_names(&self, repos: &[PathBuf]) -> String {
        let names = repos.iter().map(|repo| self.repo_name(repo));
        names.collect::<Vec<_>>().join(", ")
    }

    pub(super) fn repo_name(&self, repo: &Path) -> String {
        match self.project.workspace().and_then(|all| all.find(repo)) {
            Some(repo) => repo.name(),
            // Proyek lain sudah dibuka selagi menunggu.
            None => short_path(repo),
        }
    }

    /// Pesan commit di `repo` sedang dipakai.
    pub(super) fn is_committing(&self, repo: &Path) -> bool {
        self.operations.is_using_draft(repo)
    }

    /// Yang akan dikirim oleh Push All, sesuai urutannya.
    pub(super) fn push_all_targets(&self) -> Vec<(PathBuf, PushTarget)> {
        let targets = self.project.workspace().map(|all| all.push_targets());
        let targets = targets.unwrap_or_default().into_iter();
        targets
            .filter(|(repo, target)| self.confirmed_pushes.get(&repo.path) != Some(target))
            .map(|(repo, target)| (repo.path.clone(), target))
            .collect()
    }

    /// Yang akan diambil oleh Fetch All, sesuai urutannya.
    pub(super) fn fetch_all_targets(&self) -> Vec<PathBuf> {
        let all = self.project.workspace().map(|all| all.repos.iter());
        all.into_iter()
            .flatten()
            .filter(|repo| repo.status().is_some_and(|status| status.branch.has_remote))
            .map(|repo| repo.path.clone())
            .collect()
    }

    /// Repo pertama yang belum bisa dikirim, dan alasannya.
    pub(super) fn push_all_refusal<'a>(
        &self,
        targets: &'a [(PathBuf, PushTarget)],
    ) -> Option<(&'a Path, &'static str)> {
        targets.iter().find_map(|(repo, target)| {
            let reason = self.refusal_of(repo, &Action::Push(target.clone()))?;
            Some((repo.as_path(), reason))
        })
    }

    /// Repo pertama yang belum bisa diambil, dan alasannya.
    pub(super) fn fetch_all_refusal<'a>(
        &self,
        repos: &'a [PathBuf],
    ) -> Option<(&'a Path, &'static str)> {
        repos
            .iter()
            .find_map(|repo| Some((repo.as_path(), self.refusal_of(repo, &Action::Fetch)?)))
    }

    /// Buang keterangan kegagalannya bila aksi massalnya diulang.
    pub(super) fn forget_batch_failure(&mut self, project: &Path, batch: Batch) {
        if self
            .batch_failure
            .as_ref()
            .is_some_and(|failure| failure.project == project && failure.batch == batch)
        {
            self.batch_failure = None;
        }
    }

    /// Susun pesan commit untuk repo-repo terpilih, satu per satu. Hanya kotak
    /// pesannya yang diisi; commit tetap ditekan pengguna sendiri.
    pub(super) fn compose_all(
        &mut self,
        project: &Path,
        requests: Vec<(PathBuf, Action)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_open_now(project) || self.operations.composing_all().is_some() {
            return;
        }
        // Keadaan bisa berubah sejak dialognya dibuka.
        let mut refused = None;
        let requests = requests
            .into_iter()
            .filter(|(repo, action)| match self.refusal_of(repo, action) {
                None => true,
                Some(reason) => {
                    refused.get_or_insert((repo.clone(), reason));
                    false
                }
            })
            .collect::<Vec<_>>();
        if requests.is_empty() {
            if let Some((repo, reason)) = refused {
                self.report(&repo, operations_text::refusal(reason));
                cx.notify();
            }
            return;
        }
        if let Some((repo, action)) = self.operations.start_compose_all(requests) {
            self.clear_news();
            self.compose_failures.clear();
            let lane = self.enqueue_job(Job::batch(project, repo, action));
            self.work(lane, window, cx);
        }
    }

    /// Commit di repo yang sedang ditampilkan, menurut yang tertulis sekarang.
    pub(super) fn new_commit(&self, cx: &App) -> Option<Action> {
        let repo = self.selected_repo()?;
        Some(Action::Commit {
            message: self.drafts.message(&repo.path, cx).to_string(),
            during: repo.status()?.ongoing,
        })
    }

    pub(super) fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.act_here(self.new_commit(cx), window, cx);
    }
}

/// Nama yang sedang ditulis di `input`.
pub(super) fn typed(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().trim().to_owned()
}

/// Gambar ulang sekali setelah `delay`, kecuali task-nya dibuang lebih dulu.
pub(super) fn redraw_after(delay: Duration, cx: &mut Context<Gitok>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(delay).await;
        let _ = this.update(cx, |_, cx| cx.notify());
    })
}

/// Perbarui lamanya setiap detik, selama ada yang cukup lama untuk disebut.
fn watch_time(cx: &mut Context<Gitok>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let is_running = this.update(cx, |this, cx| {
                if this.operations.is_slow() {
                    cx.notify();
                }
                let is_running = !this.operations.is_idle();
                if !is_running {
                    this.clock = None;
                }
                is_running
            });
            if !is_running.unwrap_or(false) {
                return;
            }
        }
    })
}

/// Kosongkan kotak nama setelah dipakai, kecuali isinya sudah diganti lagi.
fn clear(input: &Entity<InputState>, name: &str, window: &mut Window, cx: &mut Context<Gitok>) {
    if typed(input, cx) == name {
        input.update(cx, |input, cx| input.set_value("", window, cx));
    }
}
