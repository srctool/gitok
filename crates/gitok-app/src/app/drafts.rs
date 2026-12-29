//! Pesan commit yang sedang ditulis. Disimpan per repo, jadi berpindah ke
//! submodule lain tidak menghilangkan atau mencampur isinya.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui_kit::{
    App, AppContext as _, Context, Entity, SharedString, Subscription, Window,
    component::input::{InputEvent, TextareaState},
};

use super::Gitok;
use crate::platform::shortcuts;

#[derive(Default)]
pub(super) struct Drafts(HashMap<PathBuf, Draft>);

struct Draft {
    input: Entity<TextareaState>,
    _subscription: Subscription,
}

impl Drafts {
    pub(super) fn has_text(&self, cx: &App) -> bool {
        self.0
            .values()
            .any(|draft| !draft.input.read(cx).value().is_empty())
    }

    /// Yang tertulis untuk `repo` saat ini.
    pub(super) fn message(&self, repo: &Path, cx: &App) -> SharedString {
        let draft = self.0.get(repo);
        draft.map_or_else(SharedString::default, |draft| draft.input.read(cx).value())
    }

    /// Ganti `replaces` dengan pesan yang baru disusun. Pengguna bisa
    /// mengembalikannya dengan Undo. `false` bila isinya sudah bukan itu lagi.
    pub(super) fn fill(
        &self,
        repo: &Path,
        replaces: &str,
        message: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let Some(draft) = self.0.get(repo) else {
            return false;
        };
        let written = draft.input.read(cx).value();
        if written != message && written == replaces {
            let message = message.to_owned();
            draft
                .input
                .update(cx, |input, cx| input.replace_all(message, window, cx));
        }
        written == replaces
    }

    /// Kosongkan pesan yang baru saja di-commit di `repo`. Yang sudah diganti
    /// dengan tulisan lain dibiarkan.
    pub(super) fn committed(&self, repo: &Path, message: &str, window: &mut Window, cx: &mut App) {
        self.replace(repo, |written| written == message, "", window, cx);
    }

    /// Tawarkan pesan untuk `repo`, kecuali pengguna sudah menulis sendiri.
    pub(super) fn suggest(&self, repo: &Path, message: &str, window: &mut Window, cx: &mut App) {
        self.replace(
            repo,
            |written| written.trim().is_empty(),
            message,
            window,
            cx,
        );
    }

    fn replace(
        &self,
        repo: &Path,
        may: impl Fn(&str) -> bool,
        text: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(draft) = self.0.get(repo)
            && may(&draft.input.read(cx).value())
        {
            let text = text.to_owned();
            draft
                .input
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }
}

impl Gitok {
    /// Kotak pesan milik `repo`, dibuat saat pertama kali dibutuhkan.
    pub(super) fn draft(
        &mut self,
        repo: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        if let Some(draft) = self.drafts.0.get(repo) {
            return draft.input.clone();
        }
        let key = shortcuts::label(&shortcuts::Commit, cx);
        let placeholder = crate::i18n::navigation::commit_placeholder(key.as_deref());
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 6)
                .placeholder(placeholder)
        });
        let subscription = cx.subscribe(&input, |app, _, event, cx| {
            // Tombol Commit bergantung pada isinya.
            if let InputEvent::Change = event {
                app.checkpoint_operations(cx);
                cx.notify();
            }
        });
        let draft = Draft {
            input: input.clone(),
            _subscription: subscription,
        };
        self.drafts.0.insert(repo.to_owned(), draft);
        input
    }
}
