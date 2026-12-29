//! Pintasan keyboard, menu, dan petunjuknya di tombol. Semuanya memakai daftar
//! yang sama, supaya yang tertulis selalu yang berlaku.

use crate::i18n::platform as messages;
use gpui_kit::{Action, App, KeyBinding, Keymap, Keystroke, Menu, MenuItem, component::kbd::Kbd};

use crate::channel;

gpui_kit::actions!(
    gitok,
    [
        OpenPalette,
        FindDiff,
        OpenFolder,
        Refresh,
        Commit,
        Back,
        PreviousVisit,
        NextVisit,
        SelectNext,
        SelectPrevious,
        OpenSettings,
        Quit
    ]
);

/// Tempat pintasan selain Quit berlaku, yaitu di luar dialog.
pub(crate) const CONTEXT: &str = "Gitok";
/// Tombol panah milik kotak teks dan diff tetap untuk mereka.
const LISTS: &str = "Gitok && !Input && !Diff";

pub(crate) const FIND_DIFF: &str = key("cmd-f", "ctrl-f");
pub(crate) const PALETTE: &str = key("cmd-k", "ctrl-k");
pub(crate) const OPEN_FOLDER: &str = key("cmd-o", "ctrl-o");
pub(crate) const REFRESH: &str = key("cmd-r", "ctrl-r");
pub(crate) const COMMIT: &str = key("cmd-enter", "ctrl-enter");
pub(crate) const BACK: &str = "escape";
pub(crate) const SETTINGS: &str = key("cmd-,", "ctrl-,");

const fn key(mac: &'static str, other: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        other
    }
}

fn bindings() -> [KeyBinding; 13] {
    [
        KeyBinding::new(FIND_DIFF, FindDiff, Some(CONTEXT)),
        KeyBinding::new(PALETTE, OpenPalette, Some(CONTEXT)),
        KeyBinding::new(OPEN_FOLDER, OpenFolder, Some(CONTEXT)),
        KeyBinding::new(REFRESH, Refresh, Some(CONTEXT)),
        KeyBinding::new(COMMIT, Commit, Some(CONTEXT)),
        KeyBinding::new(BACK, Back, Some(CONTEXT)),
        KeyBinding::new("alt-left", PreviousVisit, Some(LISTS)),
        KeyBinding::new("alt-right", NextVisit, Some(LISTS)),
        KeyBinding::new("down", SelectNext, Some(LISTS)),
        KeyBinding::new("up", SelectPrevious, Some(LISTS)),
        KeyBinding::new(SETTINGS, OpenSettings, Some(CONTEXT)),
        KeyBinding::new(key("cmd-q", "ctrl-q"), Quit, None),
        KeyBinding::new(key("cmd-w", "ctrl-w"), Quit, None),
    ]
}

pub(crate) fn install(cx: &mut App) {
    cx.bind_keys(bindings());
    cx.set_menus([
        Menu::new(channel::NAME).items([
            MenuItem::action(messages::SETTINGS_MENU, OpenSettings),
            MenuItem::separator(),
            MenuItem::action(messages::quit(channel::NAME), Quit),
        ]),
        Menu::new(messages::FILE_MENU).items([
            MenuItem::action(messages::PALETTE_MENU, OpenPalette),
            MenuItem::action(messages::OPEN_MENU, OpenFolder),
            MenuItem::action(crate::i18n::navigation::REFRESH, Refresh),
        ]),
        Menu::new(crate::i18n::review::REPOSITORY)
            .items([MenuItem::action(crate::i18n::navigation::COMMIT, Commit)]),
    ]);
}

/// Baca pemetaan yang sudah dipasang, termasuk pengganti dan pintasan
/// yang dilepas. Palet menampilkan tindakan untuk konteks utama Gitok.
fn mapped_label(map: &Keymap, action: &dyn Action) -> Option<String> {
    let binding = map.bindings_for_action(action).next_back()?;
    let strokes = binding
        .keystrokes()
        .iter()
        .map(|key| {
            let stroke = Keystroke {
                modifiers: *key.modifiers(),
                key: key.key().into(),
                key_char: None,
            };
            if stroke.key == "escape" && stroke.modifiers == Default::default() {
                messages::ESCAPE.to_string()
            } else {
                Kbd::format(&stroke)
            }
        })
        .collect::<Vec<_>>();
    (!strokes.is_empty()).then(|| strokes.join(" "))
}

pub(crate) fn label(action: &dyn Action, cx: &App) -> Option<String> {
    mapped_label(&cx.key_bindings().borrow(), action)
}

pub(crate) fn with_key(text: &str, action: &dyn Action, cx: &App) -> String {
    match label(action, cx) {
        Some(key) => messages::shortcut(text, &key),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_named_as_on_this_system() {
        let map = Keymap::new(bindings().into());
        let (palette, refresh, commit) = if cfg!(target_os = "macos") {
            ("⌘K", "⌘R", "⌘⏎")
        } else {
            ("Ctrl+K", "Ctrl+R", "Ctrl+Enter")
        };
        assert_eq!(mapped_label(&map, &OpenPalette).as_deref(), Some(palette));
        assert_eq!(mapped_label(&map, &Refresh).as_deref(), Some(refresh));
        assert_eq!(mapped_label(&map, &Commit).as_deref(), Some(commit));
        assert_eq!(mapped_label(&map, &Back).as_deref(), Some("Esc"));
    }

    #[test]
    fn missing_or_replaced_shortcuts_do_not_advertise_the_default() {
        assert_eq!(mapped_label(&Keymap::default(), &Commit), None);
        let mut entries = bindings().to_vec();
        entries.push(KeyBinding::new("alt-x", Commit, Some(CONTEXT)));
        let map = Keymap::new(entries);
        assert_eq!(
            mapped_label(&map, &Commit),
            Some(Kbd::format(&Keystroke::parse("alt-x").unwrap()))
        );
    }
}
