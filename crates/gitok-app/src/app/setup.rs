//! Clone dan init dari Projects. Sebelum Git berhasil, tujuan belum menjadi
//! proyek aktif dan belum boleh masuk daftar proyek terakhir.

use crate::i18n::controls;
use crate::i18n::workspace as workspace_text;
use std::path::{Path, PathBuf};

use gitok_core::GitError;
use gpui_kit::{
    App, AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, StatefulInteractiveElement as _, Styled as _,
    WeakEntity, Window,
    component::{
        ActiveTheme as _, WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    Gitok,
    operations::typed,
    queue::{Action, Job, Kind},
};
use crate::{
    components::{button, hint, primary_button},
    theme,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Clone,
    Init,
}

impl Mode {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Clone => workspace_text::CLONE,
            Self::Init => crate::i18n::navigation::INITIALIZE,
        }
    }
}

pub(super) struct Setup {
    owner: WeakEntity<Gitok>,
    dialog: Option<DialogId>,
    mode: Mode,
    pub(super) url: Entity<InputState>,
    pub(super) name: Entity<InputState>,
    pub(super) folder: Option<PathBuf>,
    running: Option<PathBuf>,
    pub(super) problem: Option<String>,
}

impl Gitok {
    pub(super) fn open_setup(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if !self.git_ready() || self.operations.is_closing() || window.has_active_dialog(cx) {
            return;
        }
        let owner = cx.entity();
        let view = cx.new(|cx: &mut Context<Setup>| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            let url =
                cx.new(|cx| InputState::new(window, cx).placeholder("https://host/owner/repo.git"));
            let name =
                cx.new(|cx| InputState::new(window, cx).placeholder(controls::OPTIONAL_SUBFOLDER));
            for input in [&url, &name] {
                cx.subscribe_in(input, window, |this, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.submit(window, cx),
                    InputEvent::Change => {
                        this.problem = None;
                        cx.notify();
                    }
                    _ => {}
                })
                .detach();
            }
            Setup {
                owner: owner.downgrade(),
                dialog: None,
                mode,
                url,
                name,
                folder: None,
                running: None,
                problem: None,
            }
        });
        self.setup = Some(view.downgrade());
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, cx| {
            let idle = content.read(cx).running.is_none();
            dialog
                .width(px(480.))
                .centered()
                .title(format!("{} repository", mode.label()))
                .overlay_closable(false)
                .keyboard(idle)
                .close_button(idle)
                .child(content.clone())
        });
        view.update(cx, |view, cx| {
            view.dialog = Some(id);
            if mode == Mode::Clone {
                window.focus(&view.url.focus_handle(cx), cx);
            }
        });
    }

    pub(super) fn finish_setup(
        &mut self,
        repo: &Path,
        error: Option<GitError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = self.setup.as_ref().and_then(WeakEntity::upgrade);
        let view = view.filter(|view| view.read(cx).running.as_deref() == Some(repo));
        if let Some(view) = view {
            view.update(cx, |view, cx| {
                view.running = None;
                view.problem = error.as_ref().map(ToString::to_string);
                if error.is_none()
                    && let Some(id) = view.dialog.take()
                {
                    window.close_dialog_by_id(id, cx);
                }
                cx.notify();
            });
        } else if let Some(error) = &error {
            self.notice = Some(error.to_string().into());
        }
        if error.is_none() {
            self.open(repo.to_owned(), None, window, cx);
        }
    }
}

/// Ambil nama dari path saja, tanpa host, port, atau info login.
fn suggested_name(url: &str) -> Option<&str> {
    let path = if let Some((_, remote)) = url.split_once("://") {
        remote.split_once('/')?.1
    } else {
        url.rsplit_once([':', '/', '\\'])?.1
    };
    let base = path.trim_end_matches('/').rsplit('/').next()?;
    let name = base.strip_suffix(".git").unwrap_or(base).trim();
    if name.is_empty() || name.contains(['?', '#']) || name.chars().any(char::is_control) {
        return None;
    }
    destination(Path::new(""), name).ok()?;
    Some(name)
}

/// Nama ini hanya boleh menambah satu komponen pada folder dari dialog OS.
fn destination(folder: &Path, name: &str) -> Result<PathBuf, &'static str> {
    if name.is_empty() {
        return Ok(folder.to_owned());
    }
    if name.contains(['/', '\\', ':', '\0'])
        || matches!(name, "." | "..")
        || name.eq_ignore_ascii_case(".git")
    {
        return Err(workspace_text::SUBFOLDER_HINT);
    }
    Ok(folder.join(name))
}

impl Setup {
    fn clone_destination(&self, cx: &App) -> Result<PathBuf, &'static str> {
        let folder = self
            .folder
            .as_deref()
            .ok_or(workspace_text::CHOOSE_A_FOLDER_FIRST)?;
        destination(folder, &typed(&self.name, cx))
    }

    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        let choice = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(workspace_text::CHOOSE.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(result) = choice.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.running.is_some() {
                    return;
                }
                match result {
                    Ok(Some(mut paths)) => {
                        this.folder = paths.pop();
                        this.problem = None;
                    }
                    Ok(None) => return,
                    Err(error) => this.problem = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn request(&self, cx: &App) -> Result<(PathBuf, Action), &'static str> {
        let folder = self
            .folder
            .as_ref()
            .ok_or(workspace_text::CHOOSE_A_FOLDER_FIRST)?;
        let (path, action) = match self.mode {
            Mode::Init => (folder.clone(), Action::Init),
            Mode::Clone => {
                let url = typed(&self.url, cx);
                if url.is_empty() {
                    return Err(workspace_text::URL_REQUIRED);
                }
                (self.clone_destination(cx)?, Action::Clone(url))
            }
        };
        let refusal = self
            .owner
            .read_with(cx, |app, _| app.operations.refusal(&path, Kind::Create))
            .map_err(|_| workspace_text::WINDOW_CLOSED)?;
        if let Some(reason) = refusal {
            return Err(reason);
        }
        Ok((path, action))
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() || self.running.is_some() {
            return;
        }
        let (path, action) = match self.request(cx) {
            Ok(request) => request,
            Err(reason) => {
                self.problem = Some(reason.into());
                cx.notify();
                return;
            }
        };
        self.problem = None;
        if !self
            .owner
            .read_with(cx, |app, _| app.git_ready())
            .unwrap_or(false)
        {
            self.problem = Some(workspace_text::CHECK_GIT_FIRST.into());
            cx.notify();
            return;
        }
        self.running = Some(path.clone());
        let _ = self.owner.update(cx, |app, cx| {
            let job = Job::new(&path, path.clone(), action);
            let lane = app.operations.enqueue(job);
            app.work(lane, window, cx);
        });
        cx.notify();
    }
}

impl Render for Setup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dim = cx.theme().muted_foreground;
        let busy = self.running.is_some();
        let folder = self
            .folder
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| workspace_text::NO_FOLDER_SELECTED.to_owned());
        let choose = button("destination", controls::CHOOSE_FOLDER, !busy, cx)
            .when(!busy, |item| {
                item.on_click(cx.listener(|this, _, window, cx| this.choose(window, cx)))
            });
        let help = match self.mode {
            Mode::Clone => match self.clone_destination(cx) {
                Ok(path) => format!("Clone into {}", path.display()),
                Err(_) => workspace_text::EMPTY_FOLDER_HINT.to_owned(),
            },
            Mode::Init => workspace_text::CREATE_REPOSITORY_HINT.to_owned(),
        };
        let mut form = v_flex()
            .gap_3()
            .text_sm()
            .when(self.mode == Mode::Clone, |form| {
                form.child(
                    v_flex().gap_1().child(controls::REPOSITORY_URL).child(
                        Input::new(&self.url)
                            .disabled(busy)
                            .text_sm()
                            .aria_label(controls::REPOSITORY_URL),
                    ),
                )
            })
            .child(
                h_flex().gap_2().child(choose).child(hint(
                    div()
                        .id("folder")
                        .min_w_0()
                        .truncate()
                        .child(folder.clone()),
                    folder,
                )),
            )
            .when(self.mode == Mode::Clone, |form| {
                let url = typed(&self.url, cx);
                let suggestion = suggested_name(&url).map(str::to_owned);
                let enabled = !busy && suggestion.is_some();
                let use_name = button("use-repo-name", controls::USE_REPO_NAME, enabled, cx)
                    .when_some(suggestion.filter(|_| !busy), |item, name| {
                        hint(item, name.clone()).on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.name.update(cx, |input, cx| {
                                    input.set_value(name.clone(), window, cx)
                                });
                            },
                        ))
                    });
                form.child(
                    h_flex()
                        .gap_2()
                        .child(
                            div().flex_1().min_w_0().child(
                                Input::new(&self.name)
                                    .disabled(busy)
                                    .text_sm()
                                    .aria_label(controls::NEW_SUBFOLDER_NAME),
                            ),
                        )
                        .child(use_name),
                )
            })
            .child(hint(
                div()
                    .id("setup-help")
                    .text_size(theme::SMALL)
                    .text_color(dim)
                    .child(help.clone()),
                help,
            ))
            .children(self.problem.as_ref().map(|problem| {
                div()
                    .id("setup-error")
                    .max_h(px(96.))
                    .overflow_y_scroll()
                    .text_size(theme::MEDIUM)
                    .text_color(cx.theme().danger)
                    .child(problem.clone())
            }));
        if let Some(path) = self.running.clone() {
            let job = self
                .owner
                .read_with(cx, |app, _| {
                    let (job, _) = app.operations.shown(&path)?;
                    Some((job.progress(), job.can_cancel()))
                })
                .ok()
                .flatten();
            let (progress, can_cancel) = job.unwrap_or_default();
            form = form.child(h_flex().gap_2().child(progress).when(can_cancel, |row| {
                row.child(
                    button("cancel-clone", controls::CANCEL_CLONE, true, cx).on_click(cx.listener(
                        move |this, _, _, cx| {
                            let _ = this.owner.update(cx, |app, cx| {
                                app.operations.cancel(&path);
                                cx.notify();
                            });
                        },
                    )),
                )
            }));
        } else {
            let refusal = self.request(cx).err();
            let submit = primary_button("create-project", self.mode.label(), refusal.is_none(), cx)
                .when(refusal.is_none(), |item| {
                    item.on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
                });
            form = form.child(h_flex().justify_end().child(hint(
                submit,
                refusal.unwrap_or(workspace_text::OPEN_THE_REPOSITORY_WHEN_READY),
            )));
        }
        form
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_suggests_only_the_repository_name() {
        for url in [
            "https://example.org/team/my.repo.git/",
            "ssh://git@example.org:22/team/my.repo.git",
            "git@example.org:my.repo.git",
            "git@example.org:team/my.repo",
        ] {
            assert_eq!(suggested_name(url), Some("my.repo"));
        }
        for url in [
            "https://example.org",
            "https://example.org/",
            "host:..",
            "host:.git",
            "host:a?token=secret",
        ] {
            assert_eq!(suggested_name(url), None);
        }
    }

    #[test]
    fn a_clone_stays_in_the_chosen_folder() {
        let parent = Path::new("folder");
        for bad in ["..", ".", "../other", "C:\\other", "/tmp", "a/b", ".GiT"] {
            assert!(destination(parent, bad).is_err(), "{bad}");
        }
        assert_eq!(destination(parent, ""), Ok(parent.to_owned()));
        assert_eq!(destination(parent, "r é"), Ok(parent.join("r é")));
    }
}
