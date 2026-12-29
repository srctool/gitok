use super::{CommitFormat, CommitTemplate, Guide, TemplateId, navigation, text};
use crate::components::{button, choice, choice_with_id, primary_button};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window,
    component::{
        ActiveTheme as _, h_flex,
        input::{Input, Textarea},
        v_flex,
    },
    div,
};

impl TemplateId {
    fn label(&self) -> &str {
        match self {
            Self::Czg => text::CZG,
            Self::Gitmoji => text::GITMOJI,
            Self::Plain => crate::i18n::operations::PLAIN,
            Self::Named(name) => name,
        }
    }
}

impl CommitTemplate {
    pub(super) fn options(&self) -> [&String; 5] {
        [
            &self.types,
            &self.scopes,
            &self.aliases,
            &self.prefix,
            &self.branch_pattern,
        ]
    }
}

impl Guide {
    // Keep the message fields, even when a format temporarily hides one.
    pub(in crate::app) fn select_template(
        &mut self,
        id: TemplateId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.templates.selected = id;
        self.template = self.templates.current().clone();
        self.ticket = self.template.ticket(&self.branch);
        // A plain draft may already have the target template's prefix. Only
        // split an untouched title, never replace an edited summary or scope.
        let summary = self.fields[1].read(cx).value();
        if self.kind == "chore"
            && !self.bang
            && self.fields[0].read(cx).value().is_empty()
            && self.original.trim().lines().next() == Some(summary.as_ref())
            && self.template.parse(&summary).summary != summary.as_ref()
        {
            self.alias(&summary, window, cx);
        }
        for (field, value) in self.options.iter().zip(self.template.options()) {
            field.update(cx, |state, cx| state.set_value(value.clone(), window, cx));
        }
        self.editing = false;
        self.error = None;
        cx.notify();
    }

    pub(in crate::app) fn begin_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.copy_name
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.editing = true;
        self.error = None;
        cx.notify();
    }

    pub(in crate::app) fn toggle_auto_template(&mut self, cx: &mut Context<Self>) {
        self.templates.use_for_auto_commit = !self.templates.use_for_auto_commit;
        cx.notify();
    }

    pub(in crate::app) fn configure(&mut self, cx: &mut Context<Self>) {
        let [types, scopes, aliases, prefix, branch_pattern] = self
            .options
            .each_ref()
            .map(|f| f.read(cx).value().trim().to_string());
        let next = CommitTemplate {
            types,
            scopes,
            aliases,
            prefix,
            branch_pattern,
            ..self.template
        };
        let input = self.copy_name.read(cx).value();
        let name = input.trim();
        if let Err(error) = next.validate() {
            self.error = Some(error.into());
        } else if !input.is_empty()
            && (name.is_empty()
                || name.chars().any(char::is_control)
                || self
                    .templates
                    .ids()
                    .any(|id| id.label().to_lowercase() == name.to_lowercase()))
        {
            self.error = Some(text::BAD_NAME.into());
        } else {
            if !name.is_empty() {
                self.templates.selected = TemplateId::Named(name.into());
            }
            self.ticket = next.ticket(&self.branch);
            self.templates.update(next.clone());
            self.template = next;
            self.editing = false;
            self.error = None;
        }
        cx.notify()
    }

    pub(super) fn template_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .flex_wrap()
            .gap_1()
            .children(self.templates.ids().enumerate().map(|(i, id)| {
                choice_with_id(
                    ("guide-template", i),
                    id.label().to_owned(),
                    self.templates.selected == id,
                    cx,
                )
                .max_w_full()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.select_template(id.clone(), window, cx)
                }))
            }))
            .child(
                button("guide-options", text::TEMPLATE, true, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.begin_edit(window, cx))),
            )
            .child(
                choice(text::AUTO_TEMPLATE, self.templates.use_for_auto_commit, cx)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_auto_template(cx))),
            )
    }

    pub(super) fn edit_template(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let plain = self.template.format == CommitFormat::Plain;
        let mut body = v_flex()
            .id("guide-options-fields")
            .max_h(window.viewport_size().height * 0.57)
            .overflow_y_scroll()
            .gap_1()
            .child(self.templates.selected.label().to_owned())
            .child(text::COPY_NAME)
            .child(Input::new(&self.copy_name).aria_label(text::COPY_NAME));
        let mut labels = text::TEMPLATE_FIELDS;
        match self.template.format {
            CommitFormat::Plain => labels[2] = text::PLAIN_ALIAS,
            CommitFormat::Gitmoji => labels[2] = text::GITMOJI_ALIAS,
            CommitFormat::Conventional => {}
        }
        for (label, field) in labels
            .into_iter()
            .zip(&self.options)
            .skip(if plain { 2 } else { 0 })
        {
            body = body
                .child(label)
                .child(Textarea::new(field).aria_label(label).text_sm());
        }
        if !plain {
            body =
                body.child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .child(choice(text::CUSTOM, self.template.custom, cx).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.template.custom = !this.template.custom;
                                cx.notify()
                            }),
                        ))
                        .child(choice(text::MULTIPLE, self.template.multiple, cx).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.template.multiple = !this.template.multiple;
                                cx.notify()
                            }),
                        )),
                );
        }
        v_flex()
            .text_sm()
            .gap_2()
            .child(body)
            .child(text::SAVE_HINT)
            .children(
                self.error
                    .clone()
                    .map(|e| div().text_color(cx.theme().danger).child(e)),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .children(
                        matches!(self.templates.selected, TemplateId::Named(_)).then(|| {
                            button("remove-template", text::REMOVE_TEMPLATE, true, cx).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.templates.remove_selected();
                                    this.select_template(TemplateId::Czg, window, cx);
                                }),
                            )
                        }),
                    )
                    .child(
                        button("cancel-template", navigation::CANCEL, true, cx)
                            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                    )
                    .child(
                        primary_button("guide-back", text::BACK, true, cx)
                            .on_click(cx.listener(|this, _, _, cx| this.configure(cx))),
                    ),
            )
    }
}
