//! Cek berkala untuk tag `vX.Y.Z` yang lebih baru dari versi terpasang.

use crate::i18n::controls;
use std::time::Duration;

use gitok_core::update::{self, Installation, Package, PrepareError, Version};
use gpui_kit::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Task, Window,
    component::{ActiveTheme as _, WindowExt as _, h_flex},
    div, px,
};

use super::Gitok;
use crate::{
    channel,
    components::{Pressable as _, hint, ringed},
    motion::Glow,
    theme,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Offer {
    Page(Version),
    Install(Package),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Downloading,
    Installing,
}

fn current() -> Version {
    env!("CARGO_PKG_VERSION").parse().expect("expected X.Y.Z")
}

fn check(repository: &str) -> Result<Option<Offer>, String> {
    if channel::PRODUCTION
        && let Some(install) = Installation::detect()
    {
        return update::latest_package(current(), install.target())
            .map(|package| package.map(Offer::Install))
            .map_err(str::to_owned);
    }
    update::check(repository, current())
        .map(|version| version.map(Offer::Page))
        .map_err(|error| error.to_string())
}

const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// Setelah gagal, biasanya karena sedang offline.
const RETRY: Duration = Duration::from_secs(10 * 60);

/// Cek saat aplikasi dibuka, lalu sekali sehari selama aplikasi hidup.
pub(super) fn watch(cx: &mut Context<Gitok>) -> Task<()> {
    watch_after(cx, Duration::ZERO)
}

fn watch_after(cx: &mut Context<Gitok>, delay: Duration) -> Task<()> {
    let Some(repository) = repository() else {
        return Task::ready(());
    };
    cx.spawn(async move |this, cx| {
        if !delay.is_zero() {
            cx.background_executor().timer(delay).await;
        }
        loop {
            let repository = repository.clone();
            let result = cx.background_spawn(async move { check(&repository) }).await;
            let delay = match result {
                Ok(version) => {
                    let updated = this.update(cx, |this, cx| {
                        if this.update_phase.is_none() && this.update != version {
                            this.update = version;
                            cx.notify();
                        }
                    });
                    if updated.is_err() {
                        return;
                    }
                    INTERVAL
                }
                // Bukan sesuatu yang perlu mengganggu pengguna.
                Err(error) => {
                    eprintln!("Update check failed: {error}");
                    RETRY
                }
            };
            cx.background_executor().timer(delay).await;
        }
    })
}

/// Repo yang tag-nya dicek. Gitok Dev dibangun dari source, jadi rilis baru
/// bukan update baginya; ia hanya mengecek repo yang ditunjuk untuk menguji
/// penandanya.
fn repository() -> Option<String> {
    if channel::PRODUCTION {
        Some(update::REPOSITORY.to_owned())
    } else {
        std::env::var("GITOK_UPDATE_REPOSITORY")
            .ok()
            .filter(|repository| !repository.is_empty())
    }
}

/// Penanda kecil di sidebar selama ada versi baru, seperti di Togok.
pub(super) fn marker(
    offer: Offer,
    phase: Option<Phase>,
    cx: &mut Context<Gitok>,
) -> impl IntoElement {
    let theme = cx.theme();
    let (version, label, tip) = match offer {
        Offer::Page(v) => (
            v,
            controls::UPDATE_AVAILABLE,
            crate::i18n::workspace::OPEN_THE_RELEASE_PAGE,
        ),
        Offer::Install(package) => (
            package.version(),
            crate::i18n::workspace::UPDATE,
            controls::DOWNLOAD_UPDATE,
        ),
    };
    let tag = controls::version_tag(version);
    let label = if phase.is_some() {
        controls::DOWNLOADING_UPDATE
    } else {
        label
    };
    let glow = Glow::new(theme.muted, theme.border);
    hint(
        ringed(h_flex().id("update"))
            .flex_none()
            .h(px(24.))
            .px(px(6.))
            .gap_2()
            .rounded_md()
            .text_size(theme::SMALL)
            .pressable(controls::update_label(&tag), cx)
            .child(glow)
            .child(div().flex_none().size(px(6.)).rounded_full().bg(theme.info))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(
                div()
                    .flex_none()
                    .text_color(theme.muted_foreground)
                    .child(tag),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.update != Some(offer) || this.update_phase.is_some() {
                    return;
                }
                match offer {
                    Offer::Page(v) => cx.open_url(&v.release_url()),
                    Offer::Install(package) => this.confirm_update(package, window, cx),
                }
            })),
        tip,
    )
}

impl Gitok {
    fn ready_for_update(&mut self, cx: &mut Context<Self>) -> bool {
        if self.operations.is_idle()
            && !self.operations.is_closing()
            && !self.drafts.has_text(cx)
            && !self.is_covered()
        {
            return true;
        }
        self.notice = Some(controls::UPDATE_BUSY.to_owned().into());
        cx.notify();
        false
    }

    fn confirm_update(&mut self, package: Package, window: &mut Window, cx: &mut Context<Self>) {
        if !channel::PRODUCTION || window.has_active_dialog(cx) || !self.ready_for_update(cx) {
            return;
        }
        let owner = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let owner = owner.clone();
            alert
                .title(controls::update_label(&controls::version_tag(
                    package.version(),
                )))
                .description(controls::UPDATE_CONFIRM)
                .confirm()
                .ok_text(crate::i18n::workspace::UPDATE)
                .centered()
                .on_ok(move |_, window, cx| {
                    let _ = owner.update(cx, |this, cx| this.start_update(package, window, cx));
                    true
                })
        });
    }

    fn start_update(&mut self, package: Package, window: &mut Window, cx: &mut Context<Self>) {
        if self.update_phase.is_some()
            || self.update != Some(Offer::Install(package))
            || !self.ready_for_update(cx)
        {
            return;
        }
        self.update_phase = Some(Phase::Downloading);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    Installation::detect()
                        .ok_or(PrepareError::Failed(controls::UPDATE_INSTALLATION_CHANGED))?
                        .prepare_confirmed(package, current())
                })
                .await;
            let Ok(Some((prepared, project))) = this.update_in(cx, |this, window, cx| {
                this.update_phase = None;
                cx.notify();
                match result {
                    Ok(_) if window.has_active_dialog(cx) => {
                        this.notice = Some(controls::UPDATE_BUSY.to_owned().into());
                        None
                    }
                    Ok(prepared) if this.ready_for_update(cx) => {
                        this.update_phase = Some(Phase::Installing);
                        this.operations.close();
                        Some((prepared, this.project.root().map(std::path::Path::to_owned)))
                    }
                    Ok(_) => None,
                    Err(PrepareError::ReleaseChanged(latest)) => {
                        this.update = latest.map(Offer::Install);
                        // Batalkan pemeriksaan lama yang bisa mengembalikan penanda usang.
                        this._updates =
                            watch_after(cx, if latest.is_some() { INTERVAL } else { RETRY });
                        let message = if latest.is_some() {
                            controls::UPDATE_RECONFIRM
                        } else {
                            controls::UPDATE_WITHDRAWN
                        };
                        this.notice = Some(message.to_owned().into());
                        None
                    }
                    Err(PrepareError::Failed(error)) => {
                        this.notice = Some(error.to_owned().into());
                        None
                    }
                }
            }) else {
                return;
            };
            let installed = cx
                .background_spawn(async move { prepared.install(project.as_deref()) })
                .await;
            let _ = this.update(cx, |this, cx| match installed {
                Ok(()) => cx.quit(),
                Err(error) => {
                    this.update_phase = None;
                    this.operations.keep_open();
                    this.notice = Some(error.to_owned().into());
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
