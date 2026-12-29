//! Keluar dari aplikasi selagi masih ada yang dikerjakan.

use crate::i18n::controls;
use std::collections::BTreeMap;

use gpui_kit::{
    AnyElement, Context, IntoElement as _, StatefulInteractiveElement as _, Window,
    assets::IconName,
    component::{ActiveTheme as _, Icon, Sizable as _, WindowExt as _},
};

use super::Gitok;
use crate::components::{button, message_with};

impl Gitok {
    /// Dipanggil saat pengguna menutup jendela atau memilih Quit. `true` bila
    /// boleh langsung keluar. Bila tidak, yang sudah diterima diselesaikan
    /// dulu, yang baru ditolak, dan aplikasi keluar sendiri sesudahnya.
    pub(crate) fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.operations.is_idle() {
            return true;
        }
        self.operations.close();
        // Menekan Quit berkali-kali tidak menumpuk dialog.
        if self.closing_dialog.is_none() {
            self.ask_to_wait(window, cx);
        }
        cx.notify();
        false
    }

    fn ask_to_wait(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Quit dari Dock tidak membawa jendelanya ke depan.
        window.activate_window();
        let owner = cx.entity().downgrade();
        let id = window.open_alert_dialog(cx, move |alert, _, cx| {
            let (opener, closer) = (owner.clone(), owner.clone());
            let running = owner.read_with(cx, |this, _| this.running());
            alert
                .title(controls::STILL_WORKING)
                .description(format!(
                    "{}\nGitok will quit when this is done.",
                    running.unwrap_or_default()
                ))
                .confirm()
                .ok_text(controls::WAIT_AND_QUIT)
                .cancel_text(controls::KEEP_GITOK_OPEN)
                .centered()
                .on_cancel(move |_, _, cx| {
                    let _ = opener.update(cx, |this, cx| this.keep_open(cx));
                    true
                })
                .on_close(move |_, _, cx| {
                    let _ = closer.update(cx, |this, _| this.closing_dialog = None);
                })
        });
        self.closing_dialog = Some(id);
    }

    fn keep_open(&mut self, cx: &mut Context<Self>) {
        self.operations.keep_open();
        cx.notify();
    }

    /// Yang sedang dikerjakan, satu baris untuk setiap repo.
    fn running(&self) -> String {
        let mut repos = BTreeMap::<_, Vec<_>>::new();
        for job in self.operations.active() {
            let name = self.repo_name(&job.repo);
            repos.entry(name).or_default().push(job.action.name());
        }
        let mut lines = repos
            .into_iter()
            .map(|(repo, names)| format!("{repo}: {}", names.join(", ")))
            .collect::<Vec<_>>();
        match self.operations.waiting() {
            0 => {}
            count => lines.push(format!("{count} more waiting")),
        }
        lines.join("\n")
    }

    /// Dipanggil setiap kali sebuah tindakan selesai.
    pub(super) fn quit_when_done(
        &mut self,
        has_failed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.operations.is_closing() {
            return;
        }
        if has_failed {
            // Jangan keluar sebelum pengguna tahu bahwa ini gagal.
            self.operations.keep_open();
            if let Some(dialog) = self.closing_dialog.take() {
                window.close_dialog_by_id(dialog, cx);
            }
        } else if self.operations.is_idle() {
            cx.quit();
        }
    }

    pub(super) fn render_closing(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.operations.is_closing() || self.closing_dialog.is_some() {
            return None;
        }
        let stay = button("keep-open", controls::KEEP_GITOK_OPEN, true, cx)
            .on_click(cx.listener(|this, _, _, cx| this.keep_open(cx)));
        Some(message_with(
            "closing",
            Icon::new(IconName::Info).xsmall(),
            format!(
                "Gitok will quit when this is done. {}",
                self.running().replace('\n', ". ")
            ),
            cx.theme().muted_foreground,
            Some(stay.into_any_element()),
            cx,
        ))
    }
}
