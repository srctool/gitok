//! Auto Fetch: ambil commit baru secara berkala, tanpa menahan yang diminta
//! pengguna.

use crate::i18n::review as review_text;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use gitok_core::{Cancel, GitError};
use gpui_kit::{
    AppContext as _, AsyncWindowContext, Context, SharedString, Task, WeakEntity, Window,
};

use super::{Gitok, queue::Job, watching::refresh_when_ready};

/// Berhenti dari git biasanya selesai seketika.
const PAUSE: Duration = Duration::from_millis(20);

/// Auto Fetch untuk proyek yang sedang dibuka.
#[derive(Default)]
pub(super) struct Fetching {
    /// Kosong bila dimatikan.
    waiting: Option<Task<()>>,
    /// Sedang mengambil dari repo satu per satu.
    pub(super) is_busy: bool,
    running: Option<Running>,
    /// Kapan putaran terakhir selesai.
    last: Option<Instant>,
    // Hanya catat upstream yang benar-benar diketahui saat Fetch berhasil.
    reached: HashMap<(PathBuf, String), Instant>,
    /// Yang terakhir kali tidak bisa diambil, dan alasannya.
    problems: Vec<(PathBuf, SharedString)>,
}

struct Running {
    repo: PathBuf,
    cancel: Cancel,
}

/// Proyek lain dibuka, jadi hasilnya tidak ditunggu lagi.
impl Drop for Running {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

impl Fetching {
    pub(super) fn is_on(&self) -> bool {
        self.waiting.is_some()
    }

    pub(super) fn problems(&self) -> &[(PathBuf, SharedString)] {
        &self.problems
    }

    pub(super) fn problem(&self, repo: &Path) -> Option<&SharedString> {
        let mut problems = self.problems.iter();
        problems.find_map(|(path, problem)| (path == repo).then_some(problem))
    }

    /// Waktu fetch Gitok untuk acuan yang sama di workspace ini.
    pub(super) fn last_fetch(
        &self,
        repo: &Path,
        reference: &str,
        disk: Option<std::time::SystemTime>,
    ) -> String {
        let recorded = self
            .reached
            .get(&(repo.to_owned(), reference.to_owned()))
            .map(Instant::elapsed);
        let Some(age) = recorded
            .into_iter()
            .chain(disk.and_then(|time| time.elapsed().ok()))
            .min()
        else {
            return review_text::LAST_FETCH_UNKNOWN.into();
        };
        match age.as_secs() {
            0..60 => review_text::FETCHED_RECENTLY.into(),
            s if s < 3600 => format!("Fetched {} min ago", s / 60),
            s => format!("Fetched {} h ago", s / 3600),
        }
    }

    fn has_reached(&mut self, repo: &Path, upstream: Option<String>) {
        if let Some(name) = upstream {
            self.reached.insert((repo.to_owned(), name), Instant::now());
        }
        self.problems.retain(|(path, _)| path != repo);
    }

    /// `true` selama `job` harus menunggu. Yang diminta pengguna didahulukan,
    /// karena dua git di repo yang sama saling mengunci.
    pub(super) fn makes_wait(&self, job: &Job) -> bool {
        let running = self.running.as_ref();
        let running = running.filter(|one| job.covers(&one.repo) && job.action.blocks_auto_fetch());
        running.is_some_and(|one| one.cancel.request())
    }
}

/// Dipakai oleh skenario alur.
#[cfg(not(feature = "production"))]
impl Fetching {
    pub(super) fn is_fetching(&self, repo: &Path) -> bool {
        self.running.as_ref().is_some_and(|one| one.repo == repo)
    }

    pub(super) fn is_resting(&self) -> bool {
        !self.is_busy && (self.waiting.is_none() || self.last.is_some())
    }

    pub(super) fn forget_last(&mut self) {
        self.last = None;
    }
}

impl Gitok {
    pub(super) fn record_fetch(&mut self, repo: &Path) {
        let upstream = self
            .project
            .workspace()
            .and_then(|w| w.find(repo))
            .and_then(|r| r.status())
            .and_then(|s| s.branch.upstream.clone());
        self.project.fetching.has_reached(repo, upstream);
    }

    /// Mulai, atur ulang, atau hentikan sesuai pilihan di Settings.
    pub(super) fn follow_auto_fetch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_on = self.git_ready() && self.settings.auto_fetch().is_some();
        let fetching = &mut self.project.fetching;
        if !is_on {
            fetching.problems.clear();
            if let Some(running) = &fetching.running {
                running.cancel.request();
            }
        }
        // Putaran yang sedang berjalan membaca pilihannya sendiri.
        if fetching.is_busy {
            return;
        }
        fetching.waiting = is_on.then(|| {
            cx.spawn_in(window, async move |this, cx| {
                keep_fetching(&this, cx).await;
            })
        });
    }

    /// Petunjuk tombol Fetch.
    pub(super) fn fetch_hint(&self, repo: &Path) -> SharedString {
        match self.project.fetching.problem(repo) {
            None => review_text::CHECK_REMOTE_HINT.into(),
            Some(problem) => format!("Auto Fetch could not reach this remote. {problem}").into(),
        }
    }

    /// Sisa waktu sampai putaran berikutnya; `None` bila dimatikan.
    fn until_next_fetch(&self) -> Option<Duration> {
        if !self.git_ready() {
            return None;
        }
        let every = self.settings.auto_fetch()?;
        let last = self.project.fetching.last;
        Some(last.map_or(Duration::ZERO, |last| every.saturating_sub(last.elapsed())))
    }

    fn begin_fetching(&mut self) -> Vec<PathBuf> {
        let all = self.project.workspace().map(|all| all.repos.iter());
        let repos = all.into_iter().flatten().filter(|repo| {
            let status = repo.status();
            status.is_some_and(|status| status.branch.has_remote)
        });
        let repos = repos.map(|repo| repo.path.clone()).collect::<Vec<_>>();
        let fetching = &mut self.project.fetching;
        fetching.is_busy = true;
        fetching.problems.retain(|(repo, _)| repos.contains(repo));
        repos
    }

    /// `None` bila `repo` harus dilewati kali ini.
    fn begin_fetch(&mut self, repo: &Path) -> Option<Cancel> {
        let is_free = self.git_ready()
            && self.settings.auto_fetch().is_some()
            && !self.operations.is_closing()
            && !self.operations.blocks_auto_fetch(repo);
        is_free.then(|| {
            let cancel = Cancel::default();
            self.project.fetching.running = Some(Running {
                repo: repo.to_owned(),
                cancel: cancel.clone(),
            });
            cancel
        })
    }

    /// `true` bila berhasil. Kegagalan tidak mengganggu yang sedang dikerjakan:
    /// alasannya ada di indikator repo, tombol Fetch dan Settings.
    fn finish_fetch(
        &mut self,
        repo: PathBuf,
        result: Result<bool, GitError>,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_on = self.settings.auto_fetch().is_some();
        let before = self.project.fetching.problems.clone();
        if matches!(result, Ok(true)) {
            self.record_fetch(&repo);
        }
        let fetching = &mut self.project.fetching;
        fetching.running = None;
        let is_done = matches!(result, Ok(true));
        match result {
            Err(error) if is_on => {
                let message = gitok_core::redact_diagnostic(&brief(&error)).into();
                if let Some((_, old)) = fetching.problems.iter_mut().find(|(path, _)| *path == repo)
                {
                    *old = message;
                } else {
                    fetching.problems.push((repo.clone(), message));
                }
            }
            Ok(_) | Err(_) => {}
        }
        let recovered = is_done
            && self
                .project
                .problems
                .resolved(&repo, &super::queue::Action::Fetch);
        if recovered || fetching.problems != before {
            cx.notify();
        }
        is_done
    }
}

/// Penyebabnya saja. Selengkapnya ditampilkan bila pengguna menekan Fetch.
fn brief(error: &GitError) -> String {
    let text = error.to_string();
    let mut lines = text.lines().map(str::trim);
    let first = lines.find(|line| !line.is_empty()).unwrap_or_default();
    first.strip_prefix("fatal: ").unwrap_or(first).to_owned()
}

/// `None` bila jendelanya sudah ditutup, atau Auto Fetch dimatikan.
async fn keep_fetching(this: &WeakEntity<Gitok>, cx: &mut AsyncWindowContext) -> Option<()> {
    loop {
        let left = this.read_with(cx, |this, _| this.until_next_fetch());
        let left = left.ok()??;
        if left.is_zero() {
            fetch_all(this, cx).await?;
        } else {
            cx.background_executor().timer(left).await;
        }
    }
}

/// Satu per satu, supaya jaringan yang lambat masih bisa dipakai yang lain.
async fn fetch_all(this: &WeakEntity<Gitok>, cx: &mut AsyncWindowContext) -> Option<()> {
    let repos = this.update(cx, |this, _| this.begin_fetching()).ok()?;
    let mut has_fetched = false;
    for repo in repos {
        let cancel = this.update(cx, |this, _| this.begin_fetch(&repo)).ok()?;
        let Some(cancel) = cancel else { continue };
        let path = repo.clone();
        let result = cx
            .background_spawn(async move { super::queue::locks::auto_fetch(&path, &cancel) })
            .await;
        has_fetched |= this
            .update_in(cx, |this, window, cx| {
                if let Err(error) = &result {
                    this.git_lost(error, window, cx);
                }
                let result = if this.git_ready() { result } else { Ok(false) };
                this.finish_fetch(repo, result, cx)
            })
            .ok()?;
    }
    if has_fetched {
        refresh_when_ready(this, None, cx).await?;
    }
    let end = |this: &mut Gitok, cx: &mut Context<Gitok>| {
        this.project.fetching.is_busy = false;
        this.project.fetching.last = Some(Instant::now());
        if !this.git_ready() || this.settings.auto_fetch().is_none() {
            this.project.fetching.waiting = None;
        }
        cx.notify();
    };
    this.update(cx, end).ok()
}

/// Tunggu sampai `job` tidak lagi bersamaan dengan Auto Fetch di repo-nya.
pub(super) async fn make_way(
    this: &WeakEntity<Gitok>,
    job: &Job,
    cx: &AsyncWindowContext,
) -> Option<()> {
    loop {
        let must_wait = this.read_with(cx, |this, _| this.project.fetching.makes_wait(job));
        if !must_wait.ok()? {
            return Some(());
        }
        cx.background_executor().timer(PAUSE).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_cause_is_mentioned() {
        for (full, short) in [
            (
                "fatal: unable to access 'https://example.com/': Could not resolve host",
                "unable to access 'https://example.com/': Could not resolve host",
            ),
            (
                "\ngit@example.com: Permission denied (publickey).\r\nfatal: Could not read",
                "git@example.com: Permission denied (publickey).",
            ),
            ("", ""),
        ] {
            assert_eq!(brief(&GitError::Failed(full.into())), short);
        }
    }
}
