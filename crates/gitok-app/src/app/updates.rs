//! Cek berkala untuk tag `vX.Y.Z` yang lebih baru dari versi terpasang.

use crate::i18n::controls;
use std::time::Duration;

use gitok_core::update::{self, Version};
use gpui_kit::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Task,
    component::{ActiveTheme as _, h_flex},
    div, px,
};

use super::Gitok;
use crate::{
    channel,
    components::{Pressable as _, hint, ringed},
    motion::Glow,
    theme,
};

const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// Setelah gagal, biasanya karena sedang offline.
const RETRY: Duration = Duration::from_secs(10 * 60);

/// Cek saat aplikasi dibuka, lalu sekali sehari selama aplikasi hidup.
pub(super) fn watch(cx: &mut Context<Gitok>) -> Task<()> {
    let Some(repository) = repository() else {
        return Task::ready(());
    };
    let current: Version = env!("CARGO_PKG_VERSION")
        .parse()
        .expect("crate version must use the X.Y.Z format");
    cx.spawn(async move |this, cx| {
        loop {
            let repository = repository.clone();
            let result = cx
                .background_spawn(async move { update::check(&repository, current) })
                .await;
            let delay = match result {
                Ok(version) => {
                    let updated = this.update(cx, |this, cx| {
                        if this.update != version {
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
pub(super) fn marker(version: Version, cx: &mut Context<Gitok>) -> impl IntoElement {
    let theme = cx.theme();
    let tag = controls::version_tag(version);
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
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(controls::UPDATE_AVAILABLE),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(theme.muted_foreground)
                    .child(tag),
            )
            .on_click(move |_, _, cx| cx.open_url(&version.release_url())),
        crate::i18n::workspace::OPEN_THE_RELEASE_PAGE,
    )
}
