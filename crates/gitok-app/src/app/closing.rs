//! Keluar dari aplikasi selagi masih ada yang dikerjakan.

use crate::i18n::{controls, navigation as messages};
use std::collections::BTreeMap;

use gpui_kit::{
    AnyElement, Context, IntoElement as _, StatefulInteractiveElement as _, Window,
    assets::IconName,
    component::{ActiveTheme as _, Icon, Sizable as _, WindowExt as _},
};

use super::Gitok;
use crate::components::{button, message_with};

impl Gitok {
    fn remember_active_repository(&mut self) {
        if self.project.saved.is_none()
            && self.project.roots.len() > 1
            && let Some(repo) = self.navigation.repo()
            && self.project.contains(repo)
        {
            self.chooser
                .projects
                .remember_active(&self.project.roots, repo);
        }
    }

    /// Dipanggil saat pengguna menutup jendela atau memilih Quit. `true` bila
    /// boleh langsung keluar. Bila tidak, yang sudah diterima diselesaikan
    /// dulu, yang baru ditolak, dan aplikasi keluar sendiri sesudahnya.
    pub(crate) fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.update_phase == Some(super::updates::Phase::Installing) {
            return false;
        }
        if self.operations.is_idle() {
            self.remember_active_repository();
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
                .description(messages::quit_dialog(&running.unwrap_or_default()))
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
    fn running(&self) -> Vec<String> {
        let mut repos = BTreeMap::<_, Vec<_>>::new();
        for job in self.operations.active() {
            let name = self.repo_name(&job.repo);
            repos.entry(name).or_default().push(job.action.label());
        }
        let mut lines = repos
            .into_iter()
            .map(|(repo, names)| messages::active_jobs(&repo, &names))
            .collect::<Vec<_>>();
        match self.operations.waiting() {
            0 => {}
            count => lines.push(messages::more_waiting(count)),
        }
        lines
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
            self.remember_active_repository();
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
            messages::quit_banner(&self.running()),
            cx.theme().muted_foreground,
            Some(stay.into_any_element()),
            cx,
        ))
    }
}
