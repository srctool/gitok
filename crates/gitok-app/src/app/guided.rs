//! The dialog owns a copy. Only an explicit apply can replace the original draft.
use super::Gitok;
use crate::{
    components::{button, choice, primary_button},
    i18n::{guided as text, navigation},
};
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{
        ActiveTheme as _, WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Textarea, TextareaState},
        v_flex,
    },
    div, px,
};
use std::path::{Path, PathBuf};

const TYPES: [&str; 11] = [
    "feat", "fix", "docs", "style", "refactor", "perf", "test", "build", "ci", "chore", "revert",
];

#[derive(Debug, PartialEq)]
struct Message<'a> {
    kind: &'static str,
    bang: bool,
    scope: &'a str,
    summary: &'a str,
    body: &'a str,
    breaking: &'a str,
    footer: &'a str,
}

impl<'a> Message<'a> {
    fn parse(draft: &'a str) -> Self {
        let (title, rest) = draft.trim().split_once('\n').unwrap_or((draft.trim(), ""));
        let mut message = Self {
            kind: "chore",
            bang: false,
            scope: "",
            summary: title.trim(),
            body: rest.trim(),
            breaking: "",
            footer: "",
        };
        if let Some((prefix, summary)) = title.split_once(": ") {
            let header = prefix.trim_end_matches('!');
            let parts = header.split_once('(');
            let (kind, scope) = match parts {
                Some((kind, raw)) if raw.ends_with(')') => (kind, &raw[..raw.len() - 1]),
                _ => (header, ""),
            };
            if let Some(kind) = TYPES.iter().find(|&&k| k == kind) {
                message.kind = kind;
                message.scope = scope;
                message.bang = prefix.ends_with('!');
                message.summary = summary.trim();
            }
        }
        // Leave unfamiliar trailers in the body so opening the guide never drops them.
        let (body, last) = message
            .body
            .rsplit_once("\n\n")
            .unwrap_or(("", message.body));
        if let Some(description) = last.strip_prefix("BREAKING CHANGE: ") {
            message.body = body;
            (message.breaking, message.footer) =
                description.split_once('\n').unwrap_or((description, ""));
        } else if last.lines().next().is_some_and(|line| {
            line.split_once(": ").is_some_and(|(key, _)| {
                !key.is_empty() && key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
        }) {
            message.body = body;
            message.footer = last;
        }
        message
    }

    fn compose(&self) -> Result<String, &'static str> {
        if self.summary.is_empty() {
            return Err(text::REQUIRED);
        }
        if self.scope.contains(['(', ')', '\n', '\r']) || self.summary.contains(['\n', '\r']) {
            return Err(text::SINGLE);
        }
        let mut result = self.kind.to_owned();
        if !self.scope.is_empty() {
            result.push_str(&format!("({})", self.scope))
        }
        if self.bang || !self.breaking.is_empty() {
            result.push('!')
        }
        result.push_str(": ");
        result.push_str(self.summary);
        if !self.body.is_empty() {
            result.push_str("\n\n");
            result.push_str(self.body)
        }
        if !self.breaking.is_empty() {
            result.push_str("\n\nBREAKING CHANGE: ");
            result.push_str(self.breaking)
        }
        if !self.footer.is_empty() {
            result.push_str(if self.breaking.is_empty() {
                "\n\n"
            } else {
                "\n"
            });
            result.push_str(self.footer)
        }
        Ok(result)
    }
}

pub(super) struct Guide {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    original: String,
    dialog: Option<DialogId>,
    kind: &'static str,
    bang: bool,
    pub(super) fields: [Entity<TextareaState>; 6],
    error: Option<String>,
}

impl Gitok {
    pub(super) fn guide(
        &mut self,
        repo: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Guide>> {
        if window.has_active_dialog(cx)
            || self.is_committing(repo)
            || self.navigation.repo().is_none_or(|path| path != repo)
        {
            return None;
        }
        let original = self.drafts.message(repo, cx).to_string();
        let limit = self.settings.title_limit(repo).to_string();
        let owner = cx.entity().downgrade();
        let view = cx.new(|cx: &mut Context<Guide>| {
            let msg = Message::parse(&original);
            let fields = [
                msg.scope,
                msg.summary,
                msg.body,
                msg.breaking,
                msg.footer,
                &limit,
            ]
            .map(|value| {
                let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 4));
                input.update(cx, |state, cx| {
                    state.set_value(value.to_owned(), window, cx)
                });
                cx.observe(&input, |_, _, cx| cx.notify()).detach();
                input
            });
            Guide {
                owner,
                repo: repo.to_owned(),
                kind: msg.kind,
                bang: msg.bang,
                fields,
                original,
                dialog: None,
                error: None,
            }
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(text::TITLE)
                .centered()
                .width(px(550.))
                .child(content.clone())
        });
        view.update(cx, |v, _| v.dialog = Some(id));
        Some(view)
    }
}

impl Guide {
    fn preview(&self, cx: &App) -> Result<(String, usize), &'static str> {
        let values = self.fields.each_ref().map(|f| f.read(cx).value());
        let [scope, summary, body, breaking, footer, limit] = values.each_ref().map(|s| s.trim());
        let limit = limit
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or(text::LIMIT)?;
        let message = Message {
            kind: self.kind,
            bang: self.bang,
            scope,
            summary,
            body,
            breaking,
            footer,
        }
        .compose()?;
        Ok((message, limit))
    }
    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx)
        }
    }
    pub(super) fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok((message, limit)) = self.preview(cx) else {
            return;
        };
        if title_len(&message) > limit || self.dialog.is_none() {
            return;
        }
        let result = self.owner.update(cx, |app, cx| {
            if app.navigation.repo() != Some(&self.repo)
                || app.is_committing(&self.repo)
                || app.drafts.message(&self.repo, cx).as_ref() != self.original
            {
                return Err(text::CHANGED.to_owned());
            }
            app.settings.set_title_limit(&self.repo, limit)?;
            if !app
                .drafts
                .fill(&self.repo, &self.original, &message, window, cx)
            {
                return Err(text::CHANGED.to_owned());
            }
            cx.notify();
            Ok(())
        });
        match result {
            Ok(Ok(())) => self.close(window, cx),
            Ok(Err(error)) => {
                self.error = Some(error);
                cx.notify()
            }
            Err(_) => self.close(window, cx),
        }
    }
}

fn title_len(message: &str) -> usize {
    message.lines().next().unwrap_or_default().chars().count()
}

impl Render for Guide {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .id("guided-fields")
            .max_h(window.viewport_size().height * 0.57)
            .overflow_y_scroll()
            .gap_1()
            .child(text::TYPE)
            .child(h_flex().flex_wrap().gap_1().children(TYPES.map(|kind| {
                choice(kind, self.kind == kind, cx).on_click(cx.listener(move |this, _, _, cx| {
                    this.kind = kind;
                    cx.notify()
                }))
            })));
        for (i, (label, field)) in text::FIELDS.into_iter().zip(&self.fields).enumerate() {
            if i == 3 {
                body = body.child(choice(text::BREAKING, self.bang, cx).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.bang = !this.bang;
                        cx.notify()
                    },
                )));
            }
            body = body
                .child(label)
                .child(Textarea::new(field).aria_label(label).text_sm());
        }
        let preview = self.preview(cx);
        let valid = preview.as_ref().is_ok_and(|(s, n)| title_len(s) <= *n);
        let color = if valid {
            cx.theme().foreground
        } else {
            cx.theme().danger
        };
        let mut panel = v_flex().gap_2().text_sm().child(body);
        panel = match preview {
            Ok((message, limit)) => panel
                .child(
                    div()
                        .text_color(color)
                        .child(text::preview(title_len(&message), limit)),
                )
                .child(
                    div()
                        .id("guided-preview")
                        .max_h(window.viewport_size().height * 0.13)
                        .overflow_y_scroll()
                        .child(message),
                ),
            Err(error) => panel.child(div().text_color(color).child(error)),
        };
        panel
            .children(
                self.error
                    .clone()
                    .map(|e| div().text_color(cx.theme().danger).child(e)),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        button("cancel-guide", navigation::CANCEL, true, cx)
                            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                    )
                    .child(
                        primary_button("apply-guide", text::APPLY, valid, cx)
                            .on_click(cx.listener(|this, _, window, cx| this.apply(window, cx))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_conventional_drafts_and_mixed_trailers() {
        for draft in [
            "fix: save",
            "feat(app,core)!: update\n\nfirst\nsecond\n\nBREAKING CHANGE: remove option\nRefs: #2\nFixes: #3",
            "docs: clarify\n\nRefs: org/r#2, PROJ-5\nCloses: #3",
            "refactor!: simplify\n\nbody\n\nmore",
        ] {
            assert_eq!(Message::parse(draft).compose().unwrap(), draft);
        }
        for kind in TYPES {
            let draft = format!("{kind}: save");
            assert_eq!(Message::parse(&draft).kind, kind);
        }
    }

    #[test]
    fn supports_plain_drafts_and_counts_characters_including_prefix() {
        let mut msg = Message::parse("café\n\nsecond line");
        msg.kind = "fix";
        let result = msg.compose().unwrap();
        assert_eq!(result, "fix: café\n\nsecond line");
        assert_eq!(title_len(&result), 9);
        msg.breaking = "remove flag";
        assert_eq!(
            msg.compose().unwrap(),
            "fix!: café\n\nsecond line\n\nBREAKING CHANGE: remove flag"
        );
    }

    #[test]
    fn requires_single_line_title_fields() {
        assert_eq!(Message::parse("").compose(), Err(text::REQUIRED));
        let mut msg = Message::parse("summary");
        msg.scope = "bad)";
        assert_eq!(msg.compose(), Err(text::SINGLE));
        msg.scope = "";
        msg.summary = "two\nlines";
        assert_eq!(msg.compose(), Err(text::SINGLE));
    }
}
