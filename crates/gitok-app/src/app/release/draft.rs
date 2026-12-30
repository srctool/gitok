//! The editable text stays local. Tag operations use only the reviewed plan.
use super::{Gitok, Release, button, text};
use gitok_core::git_tools::CLIFF;
use gpui_kit::{
    App, AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Task, WeakEntity,
    Window,
    component::{
        h_flex,
        input::{Textarea, TextareaState},
        v_flex,
    },
};
use std::{
    io::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
};

pub(in crate::app) struct Draft {
    owner: WeakEntity<Gitok>,
    session: Arc<()>,
    repo: PathBuf,
    plan: Arc<Release>,
    editor: Entity<TextareaState>,
    generated: Option<String>,
    task: Option<Task<()>>,
    message: Option<String>,
}

impl Draft {
    pub(in crate::app) fn bind(
        previous: &mut Option<Entity<Self>>,
        owner: &WeakEntity<Gitok>,
        session: &Arc<()>,
        repo: &Path,
        plan: Arc<Release>,
        w: &mut Window,
        cx: &mut App,
    ) {
        if let Some(draft) = previous
            && draft.read(cx).plan.same_draft(&plan)
        {
            draft.update(cx, |draft, cx| {
                draft.plan = plan;
                cx.notify();
            });
            return;
        }
        let editor = cx.new(|cx| TextareaState::new(w, cx).auto_grow(3, 6));
        editor.update(cx, |field, cx| {
            field.set_value(plan.notes().to_owned(), w, cx)
        });
        *previous = Some(cx.new(|cx| {
            if let Some(app) = owner.upgrade() {
                cx.observe(&app, |_, _, cx| cx.notify()).detach();
            }
            Self {
                owner: owner.clone(),
                session: session.clone(),
                repo: repo.into(),
                plan,
                editor,
                generated: None,
                task: None,
                message: None,
            }
        }));
    }

    fn enabled(&self, cx: &App) -> Option<PathBuf> {
        let owner = self.owner.upgrade()?;
        let app = owner.read(cx);
        if !Arc::ptr_eq(&self.session, &app.project.session) || !app.project.contains(&self.repo) {
            return None;
        }
        app.settings.tool(&self.repo, CLIFF).map(PathBuf::from)
    }

    pub(in crate::app) fn value(&self, cx: &App) -> String {
        self.editor.read(cx).value().to_string()
    }

    fn generate(&mut self, cx: &mut Context<Self>) {
        let Some(program) = self.enabled(cx) else {
            return;
        };
        if self.task.is_some() || self.generated.is_some() {
            return;
        }
        self.message = None;
        let plan = self.plan.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let path = program.clone();
            let result = cx
                .background_spawn(async move { plan.cliff_draft(&path) })
                .await;
            let _ = this.update(cx, |draft, cx| {
                draft.task = None;
                if draft.enabled(cx) == Some(program) {
                    match result {
                        Ok(notes) => draft.generated = Some(notes),
                        Err(err) => draft.message = Some(err.to_string()),
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(in crate::app) fn apply(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(value) = self.generated.take()
            && self.enabled(cx).is_some()
        {
            self.editor.update(cx, |f, cx| f.set_value(value, w, cx));
        }
        cx.notify();
    }

    #[cfg(not(feature = "production"))]
    pub(in crate::app) fn edit_sample(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |f, cx| f.set_value("Manual edit", w, cx));
        self.generate(cx);
    }
    #[cfg(not(feature = "production"))]
    pub(in crate::app) fn preview_ready(&self) -> Option<bool> {
        self.task.is_none().then(|| self.generated.is_some())
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.task.is_some() {
            return;
        }
        let notes = self.value(cx);
        let home = std::env::home_dir().unwrap_or_else(std::env::temp_dir);
        let picker = cx.prompt_for_new_path(&home, Some("CHANGELOG.md"));
        self.message = None;
        self.task = Some(cx.spawn(async move |this, cx| {
            let message = match picker.await {
                Ok(Ok(Some(path))) => {
                    let result = cx
                        .background_spawn(async move { save_new(&path, &notes) })
                        .await;
                    Some(match result {
                        Ok(()) => text::SAVED.to_owned(),
                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                            text::EXISTS.to_owned()
                        }
                        Err(e) => e.to_string(),
                    })
                }
                Ok(Err(e)) => Some(e.to_string()),
                _ => None,
            };
            let _ = this.update(cx, |draft, cx| {
                draft.task = None;
                draft.message = message;
                cx.notify();
            });
        }));
        cx.notify();
    }
}

fn save_new(path: &Path, notes: &str) -> std::io::Result<()> {
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().ok_or(std::io::ErrorKind::InvalidInput)?)?;
    file.write_all(notes.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path)?;
    Ok(())
}

impl Render for Draft {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut view = v_flex()
            .gap_1()
            .child(Textarea::new(&self.editor).aria_label(text::NOTE));
        let enabled = self.enabled(cx).is_some();
        if !enabled {
            self.generated = None;
        }
        if let Some(notes) = self.generated.clone() {
            return view
                .child(text::PREVIEW)
                .child(
                    gpui_kit::div()
                        .id("draft-preview")
                        .max_h(gpui_kit::px(128.))
                        .overflow_y_scroll()
                        .child(notes),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            button("apply-draft", text::APPLY, true, cx).on_click(cx.listener(
                                |d, _, w, cx| {
                                    d.apply(w, cx);
                                },
                            )),
                        )
                        .child(
                            button("keep-draft", text::KEEP, true, cx).on_click(cx.listener(
                                |d, _, _, cx| {
                                    d.generated = None;
                                    cx.notify();
                                },
                            )),
                        ),
                );
        }
        let mut tools = h_flex()
            .gap_2()
            .flex_wrap()
            .child(
                button("copy-draft", text::COPY, true, cx).on_click(cx.listener(|d, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(d.value(cx)));
                    d.message = Some(text::COPIED.into());
                    cx.notify();
                })),
            )
            .child(
                button("save-draft", text::SAVE, self.task.is_none(), cx)
                    .on_click(cx.listener(|d, _, _, cx| d.save(cx))),
            );
        if enabled {
            tools = tools.child(
                button("git-cliff", text::GENERATE, self.task.is_none(), cx)
                    .on_click(cx.listener(|d, _, _, cx| d.generate(cx))),
            );
        }
        if self.task.is_some() {
            view = view.child(crate::i18n::controls::LOADING);
        }
        view.child(tools).children(self.message.clone())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn saving_never_replaces_existing_notes() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("notes.md");
        super::save_new(&path, "# Edited ✓\n").unwrap();
        assert_eq!(
            super::save_new(&path, "replacement").unwrap_err().kind(),
            std::io::ErrorKind::AlreadyExists
        );
        assert_eq!(std::fs::read_to_string(path).unwrap(), "# Edited ✓\n");
    }
}
