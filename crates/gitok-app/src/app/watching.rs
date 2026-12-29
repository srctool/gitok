//! Membaca ulang proyek saat isinya berubah dari luar Gitok.

use std::time::{Duration, Instant};

use gitok_core::{News, Watch, Workspace};
use gpui_kit::{
    AppContext as _, AsyncWindowContext, Context, SharedString, Task, WeakEntity, Window,
};

use super::Gitok;
use crate::platform::shortcuts;

/// Menunggu yang berubah beruntun, misalnya saat editor menyimpan banyak file.
const SETTLE: Duration = Duration::from_millis(200);
/// Jeda paling singkat di antara dua pembacaan. Yang lambat diberi jeda lebih
/// lama, supaya komputer tidak terus sibuk.
const REST: Duration = Duration::from_secs(1);
const PAUSE: Duration = Duration::from_millis(50);
/// Git lain biasanya selesai sebelum ini. Bila tidak, kuncinya ditampilkan.
const PATIENCE: Duration = Duration::from_secs(3);

/// Pengawas proyek yang sedang dibuka.
pub(super) struct Watching {
    /// Alasan sebagian perubahan tidak akan terlihat.
    problem: Option<SharedString>,
    _task: Task<()>,
}

impl Gitok {
    /// Awasi proyek ini sampai proyek lain dibuka.
    pub(super) fn watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.keeps_up || self.project.watching.is_some() {
            return;
        }
        let task = cx.spawn_in(window, async move |this, cx| {
            keep_up(&this, cx).await;
        });
        self.project.watching = Some(Watching {
            problem: None,
            _task: task,
        });
    }

    /// Petunjuk tombol Refresh, yang masih diperlukan bila sebagian perubahan
    /// tidak terdengar.
    pub(super) fn refresh_hint(&self, cx: &gpui_kit::App) -> String {
        let watching = self.project.watching.as_ref();
        match watching.and_then(|watching| watching.problem.as_ref()) {
            None => shortcuts::with_key(
                crate::i18n::workspace::READ_EVERY_REPOSITORY_AGAIN,
                &shortcuts::Refresh,
                cx,
            ),
            Some(problem) => format!(
                "{problem} Changes from other programs may only show after you refresh, or \
                 return to this window."
            ),
        }
    }

    fn set_watch_problem(&mut self, problem: Option<String>, cx: &mut Context<Self>) {
        let problem = problem.map(SharedString::from);
        if let Some(watching) = &mut self.project.watching
            && watching.problem != problem
        {
            watching.problem = problem;
            cx.notify();
        }
    }
}

/// `None` bila jendelanya sudah ditutup atau proyeknya tidak bisa diawasi.
async fn keep_up(this: &WeakEntity<Gitok>, cx: &mut AsyncWindowContext) -> Option<()> {
    let news = News::default();
    let made = {
        let news = news.clone();
        cx.background_spawn(async move { Watch::new(&news) }).await
    };
    let mut watch = match made {
        Ok(watch) => watch,
        Err(problem) => {
            let set = |this: &mut Gitok, cx: &mut Context<Gitok>| {
                this.set_watch_problem(Some(problem), cx);
            };
            return this.update(cx, set).ok();
        }
    };
    loop {
        let folders = this.read_with(cx, |this, _| {
            this.project.workspace().map(Workspace::folders)
        });
        let folders = folders.ok()??;
        let (back, result) = cx
            .background_spawn(async move {
                let result = watch.follow(&folders);
                (watch, result)
            })
            .await;
        watch = back;
        let has_new = matches!(result, Ok(true));
        this.update(cx, |this, cx| this.set_watch_problem(result.err(), cx))
            .ok()?;
        // Yang berubah sebelum tempat itu diawasi tidak terdengar.
        let heard = if has_new {
            Instant::now()
        } else {
            next_change(&news, cx).await
        };
        let took = refresh_when_ready(this, Some((&news, heard)), cx).await?;
        cx.background_executor().timer(REST.max(took * 4)).await;
    }
}

/// Baca ulang diam-diam setelah yang lain selesai, dan lamanya. Bila disebabkan
/// oleh sebuah kabar, tidak perlu lagi bila yang tampil sudah lebih baru.
pub(super) async fn refresh_when_ready(
    this: &WeakEntity<Gitok>,
    heard: Option<(&News, Instant)>,
    cx: &mut AsyncWindowContext,
) -> Option<Duration> {
    until_ready(this, heard.map(|(news, _)| news), cx).await?;
    let started = Instant::now();
    let is_known = this.read_with(cx, |this, _| {
        heard.is_some_and(|(_, moment)| this.project.has_read_since(moment))
    });
    if !is_known.ok()? {
        this.update_in(cx, Gitok::refresh_quietly).ok()?;
        until_read(this, cx).await?;
    }
    Some(started.elapsed())
}

/// Tunggu perubahan yang bisa terlihat di git, dan kapan terakhir terdengar.
async fn next_change(news: &News, cx: &AsyncWindowContext) -> Instant {
    let timer = |time| cx.background_executor().timer(time);
    loop {
        news.wait().await;
        timer(SETTLE).await;
        let changed = news.take();
        let last = changed.last();
        let matters = cx.background_spawn(async move { changed.matters() });
        if matters.await {
            return last.unwrap_or_else(Instant::now);
        }
        timer(REST).await;
    }
}

/// Tunggu sampai tidak ada yang sedang membaca atau mengubah file. Hasil di
/// tengah pekerjaan itu hanya akan berkedip.
async fn until_ready(
    this: &WeakEntity<Gitok>,
    news: Option<&News>,
    cx: &mut AsyncWindowContext,
) -> Option<()> {
    let started = Instant::now();
    loop {
        let is_busy = this.read_with(cx, |this, _| {
            this.project.is_reading() || this.changing_files_here()
        });
        let other = match news.cloned() {
            Some(news) => cx.background_spawn(async move { news.is_git_busy() }).await,
            None => false,
        };
        if !is_busy.ok()? && (!other || started.elapsed() > PATIENCE) {
            return Some(());
        }
        cx.background_executor().timer(PAUSE).await;
    }
}

/// Tunggu pembacaan yang baru dimulai.
async fn until_read(this: &WeakEntity<Gitok>, cx: &mut AsyncWindowContext) -> Option<()> {
    loop {
        cx.background_executor().timer(PAUSE).await;
        let is_reading = this.read_with(cx, |this, _| this.project.is_reading());
        if !is_reading.ok()? {
            break;
        }
    }
    // Bisa jadi hanya terbaca di tengah perubahan. Bila masih gagal, alasannya
    // ditampilkan.
    let has_failed = this.update(cx, |this, _| this.project.take_quiet_failure());
    if has_failed.ok()? {
        cx.background_executor().timer(REST).await;
        this.update_in(cx, Gitok::refresh).ok()?;
    }
    Some(())
}
