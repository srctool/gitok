//! Independent of the Git patch. Never derive hunks from tool output.
use super::*;
use gitok_core::{
    Cancel,
    git_tools::{
        DIFFTASTIC,
        structural::{self as tool, Error, Preview},
    },
};
use gpui_kit::{HighlightStyle, StyledText};
use std::path::PathBuf;

pub(super) struct View {
    cancel: Cancel,
    preview: Option<Preview>,
}

impl Drop for View {
    fn drop(&mut self) {
        self.cancel.request();
    }
}

impl Gitok {
    pub(super) fn structural_program(&self, file: &OpenedFile) -> Option<PathBuf> {
        if !file.full_screen
            || file.change.is_submodule
            || file.structural.is_some()
            || !matches!(file.shown, Some(Shown::Text(Ok(Patch::Patch(_)))))
        {
            return None;
        }
        self.settings
            .tool(self.navigation.repo()?, DIFFTASTIC)
            .map(PathBuf::from)
    }

    pub(in crate::app) fn structural_diff(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.navigation.tab().file.as_ref() else {
            return;
        };
        let Some(program) = self.structural_program(file) else {
            return;
        };
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let Some(file) = self.navigation.file_mut() else {
            return;
        };
        let source = file.source.clone();
        let change = file.change.clone();
        let view = file.view.downgrade();
        let cancel = Cancel::default();
        file.anchor.set(file.reading_position(cx));
        file.parts.clear();
        file.find = None;
        file.structural = Some(View {
            cancel: cancel.clone(),
            preview: None,
        });
        file.load = cx.spawn(async move |this, cx| {
            let approved = program.clone();
            let root = repo.clone();
            let stop = cancel.clone();
            let result = cx
                .background_spawn(async move {
                    let pair = source.versions(&root, &change);
                    if stop.is_requested() {
                        return Err(review_text::STRUCTURAL_INVALID.to_owned());
                    }
                    let before = change.original.as_deref().unwrap_or(&change.path);
                    let (_dir, [left, right]) = external::copies([before, &change.path], pair)?;
                    tool::compare(&root, &approved, [&left, &right], &stop).map_err(|error| {
                        match error {
                            Error::Unsupported => review_text::STRUCTURAL_UNSUPPORTED,
                            Error::TooLarge => review_text::STRUCTURAL_LIMIT,
                            Error::Missing => review_text::STRUCTURAL_MISSING,
                            Error::Timeout => review_text::STRUCTURAL_TIMEOUT,
                            Error::Invalid => review_text::STRUCTURAL_INVALID,
                        }
                        .to_owned()
                    })
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if cancel.is_requested() || app.navigation.repo() != Some(&repo) {
                    return;
                }
                let enabled = app.settings.tool(&repo, DIFFTASTIC) == Some(program.as_path());
                let Some(file) = app.navigation.file_mut() else {
                    return;
                };
                if file.view.downgrade() != view {
                    return;
                }
                let Some(state) = file.structural.as_mut() else {
                    return;
                };
                match result {
                    Ok(preview) if enabled => state.preview = Some(preview),
                    other => {
                        if let Err(message) = other {
                            app.notice = Some(message.into());
                        }
                        app.display_diff(DiffOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        });
        cx.notify();
    }
}

#[cfg(not(feature = "production"))]
impl OpenedFile {
    pub(in crate::app) fn syntax_preview(&self) -> Option<&Preview> {
        self.structural.as_ref()?.preview.as_ref()
    }
}

impl View {
    pub(super) fn render(&self, file: &OpenedFile, cx: &Context<Gitok>) -> AnyElement {
        let label = match &self.preview {
            Some(p) => format!("{} · {}", review_text::STRUCTURAL, p.language),
            None => review_text::STRUCTURAL_LOADING.to_owned(),
        };
        let panel = v_flex()
            .size_full()
            .gap_2()
            .p_3()
            .text_sm()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(label)
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .child(file.change.path.display().to_string()),
                    )
                    .child(
                        components::button(
                            "restore-patch",
                            controls::RESTORE_ORIGINAL_DIFF,
                            true,
                            cx,
                        )
                        .on_click(
                            cx.listener(|app, _, _, cx| {
                                app.display_diff(DiffOptions::default(), cx)
                            }),
                        ),
                    )
                    .child(
                        components::button("focus-diff", review_text::EXIT_FULL_SCREEN, true, cx)
                            .on_click(cx.listener(|app, _, _, cx| app.toggle_full_screen(cx))),
                    ),
            )
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(controls::READ_ONLY_DIFF),
            );
        let Some(preview) = &self.preview else {
            return panel.into_any_element();
        };
        if preview.rows.is_empty() {
            return panel.child(review_text::STRUCTURAL_SAME).into_any_element();
        }
        let mut lines = v_flex()
            .id("syntax-changes")
            .flex_1()
            .min_h_0()
            .font_family(cx.theme().mono_font_family.clone())
            .overflow_y_scroll();
        for line in &preview.rows {
            let (sign, color) = if line.added {
                ("+", cx.theme().success)
            } else {
                ("−", cx.theme().danger)
            };
            let highlight = HighlightStyle {
                background_color: Some(color.opacity(0.27)),
                ..Default::default()
            };
            let code = StyledText::new(line.text.clone())
                .with_highlights(line.changes.iter().cloned().map(|range| (range, highlight)));
            lines = lines.child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .bg(color.opacity(0.07))
                    .child(
                        div()
                            .w(px(86.))
                            .text_color(color)
                            .child(format!("{sign} {:>6}", line.number)),
                    )
                    .child(div().min_w_0().flex_1().child(code)),
            );
        }
        panel.child(lines).into_any_element()
    }
}
