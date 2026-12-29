//! The dialog owns a copy. Only an explicit apply can replace the original draft.
mod coauthors;
mod presets;
mod references;
mod template;
use super::Gitok;
use crate::{
    components::{button, choice, choice_with_id, primary_button},
    i18n::{guided as text, navigation},
    settings::{CommitFormat, CommitTemplate, CommitTemplates, TemplateId},
};
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{
        ActiveTheme as _, WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{InputState, Textarea, TextareaState},
        v_flex,
    },
    div, px,
};
use std::path::{Path, PathBuf};

#[cfg(test)]
const TYPES: [&str; 11] = [
    "feat", "fix", "docs", "style", "refactor", "perf", "test", "build", "ci", "chore", "revert",
];

#[derive(Debug, PartialEq)]
struct Message<'a> {
    kind: &'a str,
    bang: bool,
    scope: &'a str,
    summary: &'a str,
    body: &'a str,
    breaking: &'a str,
    footer: &'a str,
}

impl<'a> Message<'a> {
    #[cfg(test)]
    fn parse(draft: &'a str) -> Self {
        Self::parse_with(draft, &CommitTemplate::default())
    }

    fn parse_with(draft: &'a str, template: &CommitTemplate) -> Self {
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
        if template.format != CommitFormat::Plain
            && let Some((prefix, summary)) = title.split_once(": ")
        {
            let header = prefix.trim_end_matches('!');
            let parts = header.split_once('(');
            let (kind, scope) = match parts {
                Some((kind, raw)) if raw.ends_with(')') => (kind, &raw[..raw.len() - 1]),
                _ => (header, ""),
            };
            if template.kinds().any(|(k, _)| k == kind) {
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

    #[cfg(test)]
    fn compose(&self) -> Result<String, &'static str> {
        self.compose_with(&CommitTemplate::default())
    }

    fn compose_with(&self, template: &CommitTemplate) -> Result<String, &'static str> {
        if self.summary.is_empty() {
            return Err(text::REQUIRED);
        }
        if self.summary.contains(['\n', '\r'])
            || (template.format != CommitFormat::Plain
                && self.scope.contains(['(', ')', '\n', '\r']))
        {
            return Err(text::SINGLE);
        }
        if template.format != CommitFormat::Conventional && self.bang && self.breaking.is_empty() {
            return Err(text::BREAKING_REQUIRED);
        }
        let mut result = String::new();
        if template.format != CommitFormat::Plain {
            template.check_scope(self.scope)?;
            let (_, emoji) = template
                .kinds()
                .find(|(kind, _)| *kind == self.kind)
                .ok_or(text::PICK_TYPE)?;
            if template.format == CommitFormat::Conventional {
                result.push_str(self.kind);
                if !self.scope.is_empty() {
                    result.push_str(&format!("({})", self.scope));
                }
                if self.bang || !self.breaking.is_empty() {
                    result.push('!');
                }
                result.push_str(": ");
            }
            if !emoji.is_empty() {
                result.push_str(emoji);
                result.push(' ');
            }
            if template.format == CommitFormat::Gitmoji && !self.scope.is_empty() {
                result.push_str(&format!("({}): ", self.scope));
            }
        }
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
    kind: String,
    templates: CommitTemplates,
    pub(super) copy_name: Entity<InputState>,
    pub(super) template: CommitTemplate,
    pub(super) options: [Entity<TextareaState>; 5],
    editing: bool,
    branch: String,
    linked: Option<String>,
    ticket: Option<String>,
    lookup: references::Lookup,
    authors: coauthors::Form,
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
        let templates = self.settings.commit_templates(repo);
        let template = templates.current().clone();
        let branch = self
            .project
            .workspace()?
            .find(repo)?
            .status()?
            .branch
            .clone();
        let branch = if branch.is_detached() {
            String::new()
        } else {
            branch.label()
        };
        let owner = cx.entity().downgrade();
        let source = self.settings.github_source(repo).cloned();
        let cli = self.settings.github_cli().map(Path::to_owned);
        let view = cx.new(|cx: &mut Context<Guide>| {
            let lookup = references::Lookup::new(source, cli, window, cx);
            let msg = template.parse(&original);
            let kind =
                if original.trim().is_empty() && !template.kinds().any(|(k, _)| k == "chore") {
                    template.kinds().next().map_or("chore", |(k, _)| k)
                } else {
                    msg.kind
                }
                .to_owned();
            let options = template.options().map(|value| {
                let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 5));
                input.update(cx, |state, cx| state.set_value(value.clone(), window, cx));
                input
            });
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
                kind,
                options,
                copy_name: cx.new(|cx| InputState::new(window, cx)),
                editing: false,
                lookup,
                authors: coauthors::Form::new(window, cx),
                linked: self.settings.linked_issue(repo, &branch),
                ticket: template.ticket(&branch),
                branch,
                bang: msg.bang,
                fields,
                templates,
                template,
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
    pub(super) fn alias(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let msg = self.template.parse(value);
        self.kind = msg.kind.to_owned();
        self.bang = msg.bang;
        for (field, value) in self.fields.iter().zip([msg.scope, msg.summary]) {
            field.update(cx, |input, cx| {
                input.set_value(value.to_owned(), window, cx)
            });
        }
        cx.notify();
    }
    fn preview(&self, cx: &App) -> Result<(String, usize), &'static str> {
        let values = self.fields.each_ref().map(|f| f.read(cx).value());
        let [scope, summary, body, breaking, footer, limit] = values.each_ref().map(|s| s.trim());
        let limit = limit
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or(text::LIMIT)?;
        let message = Message {
            kind: &self.kind,
            bang: self.bang,
            scope,
            summary,
            body,
            breaking,
            footer,
        }
        .compose_with(&self.template)?;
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
        if self.editing || title_len(&message) > limit || self.dialog.is_none() {
            return;
        }
        let result = self.owner.update(cx, |app, cx| {
            if app.navigation.repo() != Some(&self.repo)
                || app.is_committing(&self.repo)
                || app.drafts.message(&self.repo, cx).as_ref() != self.original
            {
                return Err(text::CHANGED.to_owned());
            }
            app.settings
                .save_guide(&self.repo, limit, &self.templates)?;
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
        if self.editing {
            return self.edit_template(window, cx).into_any_element();
        }
        let mut body = v_flex()
            .id("guided-fields")
            .max_h(window.viewport_size().height * 0.57)
            .overflow_y_scroll()
            .gap_1()
            .child(self.template_picker(cx));
        let plain = self.template.format == CommitFormat::Plain;
        if !plain {
            body = body
                .child(text::TYPE)
                .child(h_flex().flex_wrap().gap_1().children(
                    self.template.kinds().enumerate().map(|(i, (kind, emoji))| {
                        let key = kind.to_owned();
                        choice_with_id(
                            ("guide-type", i),
                            format!("{kind} {emoji}").trim().to_owned(),
                            self.kind == kind,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.kind = key.clone();
                            cx.notify()
                        }))
                    }),
                ));
            let current = self.fields[0].read(cx).value();
            body = body.child(h_flex().flex_wrap().gap_1().children(
                self.template.choices().enumerate().map(|(i, name)| {
                    let key = name.to_owned();
                    choice_with_id(
                        ("guide-scope", i),
                        key.clone(),
                        current.split(',').any(|s| s.trim() == name),
                        cx,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let value = this.template.toggle(&this.fields[0].read(cx).value(), &key);
                        this.fields[0].update(cx, |state, cx| state.set_value(value, window, cx));
                    }))
                }),
            ));
        }
        body = body.child(
            h_flex()
                .flex_wrap()
                .gap_1()
                .children(
                    self.template
                        .shortcuts()
                        .enumerate()
                        .map(|(i, (name, value))| {
                            let value = value.to_owned();
                            choice_with_id(("guide-alias", i), name.to_owned(), false, cx).on_click(
                                cx.listener(move |this, _, window, cx| {
                                    this.alias(&value, window, cx);
                                }),
                            )
                        }),
                ),
        );
        for (i, (label, field)) in text::FIELDS.into_iter().zip(&self.fields).enumerate() {
            if i == 4 {
                body = body
                    .child(self.reference_picker(cx))
                    .child(self.author_form(cx));
            }
            if i == 4
                && let Some(ticket) = self.linked.clone().or_else(|| self.ticket.clone())
                && !self.fields[4]
                    .read(cx)
                    .value()
                    .split(|c: char| c.is_whitespace() || c == ',')
                    .any(|t| t == ticket)
            {
                body = body.child(
                    button("guide-ticket", text::insert(&ticket), true, cx).on_click(cx.listener(
                        move |this, _, window, cx| {
                            let footer = this.fields[4].read(cx).value();
                            let value = format!("{}\nRefs: {}", footer.trim_end(), ticket)
                                .trim()
                                .to_owned();
                            this.fields[4]
                                .update(cx, |state, cx| state.set_value(value, window, cx));
                        },
                    )),
                );
            }
            if i == 0 && plain {
                continue;
            }
            let conventional = self.template.format == CommitFormat::Conventional;
            let label = if i == 3 && !conventional {
                text::DESCRIPTION
            } else {
                label
            };
            if i == 3 && (conventional || self.bang) {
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
            .into_any_element()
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
