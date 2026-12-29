//! Preferensi pesan lokal dan agent. Simpan semua masukan sekaligus.
use super::Gitok;
use crate::i18n::controls;
use crate::i18n::operations as operations_text;
use crate::{
    components::{button, choice, primary_button},
    settings::MessageStyle,
};
use gitok_core::Agent;
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{
        ActiveTheme as _, WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Textarea, TextareaState},
        v_flex,
    },
    div, px,
};

pub(super) struct Options {
    owner: WeakEntity<Gitok>,
    dialog: Option<DialogId>,
    pub(super) style: MessageStyle,
    agent: Option<Agent>,
    pub(super) instructions: Entity<TextareaState>,
    program: Entity<TextareaState>,
    problem: Option<String>,
}

impl Gitok {
    pub(super) fn message_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        let style = self.settings.messages().clone();
        let agent = self.settings.agent();
        let owner = cx.entity().downgrade();
        let view = cx.new(|cx: &mut Context<Options>| {
            let mut field = |text: String| {
                let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 3));
                input.update(cx, |state, cx| state.set_value(text, window, cx));
                input
            };
            let program = agent
                .and_then(|a| style.program(a))
                .map(|path| path.display().to_string())
                .unwrap_or_default();
            Options {
                owner,
                dialog: None,
                agent,
                instructions: field(style.instructions.clone()),
                program: field(program),
                style,
                problem: None,
            }
        });
        self.message_dialog = Some(view.downgrade());
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(controls::MESSAGE_OPTIONS_TITLE)
                .centered()
                .width(px(520.))
                .child(content.clone())
        });
        view.update(cx, |v, _| v.dialog = Some(id));
    }
}

impl Options {
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.style.instructions = self.instructions.read(cx).value().trim().to_string();
        if let Some(agent) = self.agent
            && let Err(error) = self
                .style
                .set_program(agent, self.program.read(cx).value().trim())
        {
            self.problem = Some(error);
            cx.notify();
            return;
        }
        let saved = self.owner.update(cx, |app, cx| {
            let saved = app.settings.set_messages(self.style.clone());
            cx.notify();
            saved
        });
        if let Ok(Err(error)) = saved {
            self.problem = Some(error);
            cx.notify();
        } else {
            self.close(window, cx);
        }
    }
}

impl Render for Options {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .text_sm()
            .gap_2()
            .child(controls::LANGUAGE)
            .child(
                h_flex().gap_1().children(
                    [
                        (operations_text::ENGLISH, false),
                        (operations_text::INDONESIAN, true),
                    ]
                    .map(|(name, on)| {
                        choice(name, self.style.indonesian == on, cx).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.style.indonesian = on;
                                cx.notify();
                            },
                        ))
                    }),
                ),
            )
            .child(controls::FORMAT)
            .child(
                h_flex().gap_1().children(
                    [
                        (operations_text::PLAIN, false),
                        (operations_text::CONVENTIONAL_COMMITS, true),
                    ]
                    .map(|(name, on)| {
                        choice(name, self.style.conventional == on, cx).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.style.conventional = on;
                                cx.notify();
                            },
                        ))
                    }),
                ),
            )
            .child(controls::INSTRUCTIONS_HINT)
            .child(
                Textarea::new(&self.instructions)
                    .aria_label(controls::AGENT_INSTRUCTIONS)
                    .text_sm(),
            );
        if let Some(agent) = self.agent {
            body = body
                .child(format!(
                    "{} executable · leave blank to use PATH",
                    agent.name()
                ))
                .child(
                    Textarea::new(&self.program)
                        .aria_label(controls::AGENT_EXECUTABLE)
                        .text_sm(),
                );
        } else {
            body = body.child(controls::CHOOSE_AGENT_HINT);
        }
        body.children(
            self.problem
                .clone()
                .map(|error| div().text_color(cx.theme().danger).child(error)),
        )
        .child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(
                    button("cancel-options", crate::i18n::navigation::CANCEL, true, cx)
                        .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                )
                .child(
                    primary_button("save-options", controls::SAVE, true, cx)
                        .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                ),
        )
    }
}
