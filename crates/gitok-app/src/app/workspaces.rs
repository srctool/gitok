//! Dialog workspace di Projects. Pilihan tetap lokal sampai disimpan.

use crate::i18n::controls;
use crate::i18n::workspace as workspace_text;
use std::{collections::HashSet, path::PathBuf};

use gitok_core::{Cancel, RepositoryScan, repository_root, scan_repositories};
use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, StatefulInteractiveElement as _, Styled as _,
    WeakEntity, Window,
    assets::IconName,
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

use super::{Gitok, chooser::project_name, operations::typed, repositories::short_path};
use crate::{
    components::{
        self, ListPlace, button, open_row, primary_button, row_facts, row_hint, row_icon, row_name,
    },
    projects::SavedWorkspace,
    theme,
};

pub(super) fn repository_count(count: usize) -> String {
    crate::i18n::Count::Repository.label(count)
}

pub(super) struct WorkspaceEditor {
    owner: WeakEntity<Gitok>,
    dialog: Option<DialogId>,
    previous: Option<SavedWorkspace>,
    adding: bool,
    pub(super) name: Entity<InputState>,
    suggested: Option<(Vec<PathBuf>, String)>,
    choices: Vec<PathBuf>,
    selected: HashSet<PathBuf>,
    place: ListPlace,
    reading: Option<Cancel>,
    message: Option<String>,
    problem: Option<String>,
}

impl Drop for WorkspaceEditor {
    fn drop(&mut self) {
        if let Some(cancel) = self.reading.take() {
            cancel.request();
        }
    }
}

impl Gitok {
    pub(super) fn choose_workspace(
        &mut self,
        saved: SavedWorkspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project.saved.as_ref() == Some(&saved) {
            self.close_chooser(cx);
            return;
        }
        if let Err(error) = self.chooser.projects.opened_workspace(&saved) {
            self.chooser.projects.refresh_workspaces();
            self.notice = Some(error.into());
            cx.notify();
            return;
        }
        self.open_workspace(saved, window, cx);
    }

    pub(super) fn edit_workspace(
        &mut self,
        previous: Option<SavedWorkspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.workspace_dialog(previous, false, window, cx);
    }

    pub(super) fn add_repository(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.operations.is_closing() || window.has_active_dialog(cx) {
            return;
        }
        if self.project.saved.is_some() {
            self.review_repositories(window, cx);
        } else {
            self.choose_folder(None, window, cx);
        }
    }

    pub(super) fn review_repositories(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace_dialog(self.project.saved.clone(), true, window, cx);
    }

    fn workspace_dialog(
        &mut self,
        previous: Option<SavedWorkspace>,
        adding: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.operations.is_closing() || window.has_active_dialog(cx) {
            return;
        }
        let owner = cx.entity().downgrade();
        let current = self.project.roots.clone();
        let title = if adding {
            workspace_text::ADD_REPOSITORY
        } else if previous.is_some() {
            workspace_text::EDIT_WORKSPACE
        } else {
            workspace_text::NEW_WORKSPACE
        };
        let view = cx.new(|cx: &mut Context<WorkspaceEditor>| {
            let name =
                cx.new(|cx| InputState::new(window, cx).placeholder(controls::WORKSPACE_NAME));
            let mut choices = Vec::new();
            if let Some(saved) = &previous {
                name.update(cx, |input, cx| {
                    input.set_value(saved.name.clone(), window, cx)
                });
                choices.clone_from(&saved.roots);
            } else if adding {
                choices = current;
            }
            cx.subscribe_in(&name, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.submit(window, cx),
                InputEvent::Change => {
                    this.problem = None;
                    cx.notify();
                }
                _ => {}
            })
            .detach();
            WorkspaceEditor {
                owner,
                dialog: None,
                previous,
                adding,
                name,
                suggested: None,
                selected: choices.iter().cloned().collect(),
                choices,
                place: ListPlace::default(),
                reading: None,
                message: None,
                problem: None,
            }
        });
        self.workspace_editor = Some(view.downgrade());
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .width(px(540.))
                .centered()
                .title(title)
                .overlay_closable(false)
                .child(content.clone())
        });
        view.update(cx, |view, cx| {
            view.dialog = Some(id);
            if !(view.adding && view.previous.is_none()) {
                window.focus(&view.name.focus_handle(cx), cx);
            }
        });
    }
}

impl WorkspaceEditor {
    pub(super) fn suggest(
        &mut self,
        found: Vec<PathBuf>,
        group: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.message = Some(workspace_text::select_new(group.as_deref()));
        for path in &found {
            if !self.choices.contains(path) {
                self.choices.push(path.clone());
            }
        }
        self.suggested = group.map(|name| (found, name));
        cx.notify();
    }

    pub(super) fn is_reading(&self) -> bool {
        self.reading.is_some()
    }

    fn choose(&mut self, scan: bool, cx: &mut Context<Self>) {
        let choice = cx.prompt_for_paths(PathPromptOptions {
            directories: true,
            files: false,
            multiple: !scan,
            prompt: Some(
                if scan {
                    workspace_text::SCAN
                } else {
                    crate::i18n::review::ADD
                }
                .into(),
            ),
        });
        cx.spawn(async move |this, cx| {
            let Ok(result) = choice.await else { return };
            let _ = this.update(cx, |this, cx| match result {
                Ok(Some(paths)) => this.read_folders(paths, scan, cx),
                Ok(None) => (),
                Err(error) => {
                    this.problem = Some(error.to_string());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Masukan manual langsung dicentang. Hasil pemindaian menunggu pilihan
    /// eksplisit, termasuk bila hanya ditemukan satu repo.
    pub(super) fn read_folders(
        &mut self,
        folders: Vec<PathBuf>,
        scan: bool,
        cx: &mut Context<Self>,
    ) {
        if self.is_reading() || folders.is_empty() {
            return;
        }
        let cancel = Cancel::default();
        self.reading = Some(cancel.clone());
        self.problem = None;
        self.message = None;
        let task = cx.background_spawn(async move {
            if scan {
                return scan_repositories(&folders[0], &cancel);
            }
            let mut result = RepositoryScan::default();
            for folder in folders {
                if cancel.is_requested() {
                    break;
                }
                result.roots.push(repository_root(&folder)?);
            }
            Ok(result)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.reading = None;
                match result {
                    Ok(result) => {
                        let mut known = this.choices.iter().cloned().collect::<HashSet<_>>();
                        let before = this.choices.len();
                        for path in result.roots {
                            if !scan {
                                this.selected.insert(path.clone());
                            }
                            if known.insert(path.clone()) {
                                this.choices.push(path);
                            }
                        }
                        let added = this.choices.len() - before;
                        this.message = Some(workspace_text::selection_result(
                            added,
                            scan,
                            result.skipped,
                        ));
                    }
                    Err(error) => this.problem = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn toggle(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(path) = self.choices.get(ix) {
            if !self.selected.remove(path) {
                self.selected.insert(path.clone());
            }
            self.problem = None;
            cx.notify();
        }
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() || self.is_reading() {
            return;
        }
        let name = typed(&self.name, cx);
        let roots = self
            .choices
            .iter()
            .filter(|path| self.selected.contains(*path))
            .cloned()
            .collect::<Vec<_>>();
        let result = self.owner.update(cx, |app, cx| {
            if self.adding
                && app.project.workspace().is_none_or(|ws| {
                    ws.repos
                        .iter()
                        .any(|r| r.depth == 0 && !roots.contains(&r.path))
                })
            {
                return Err(workspace_text::KEEP_EXISTING.into());
            }
            let standalone = self.adding && self.previous.is_none();
            let saved = if standalone {
                None
            } else {
                Some(
                    app.chooser
                        .projects
                        .save_workspace(self.previous.as_ref(), &name, &roots)?,
                )
            };
            if self.adding {
                if let Some((found, group)) = &self.suggested {
                    for path in found.iter().filter(|p| roots.contains(p)) {
                        app.group_repo(path, group, cx);
                    }
                }
                if let Some(saved) = saved {
                    app.project.saved = Some(saved);
                    app.clear_repo_filters(window, cx);
                    app.reload(window, cx);
                } else {
                    let added = roots
                        .into_iter()
                        .filter(|p| !app.project.contains(p))
                        .collect();
                    app.open_folders(added, window, cx);
                }
            } else if let Some(saved) = saved {
                app.open_workspace(saved, window, cx);
            }
            Ok::<_, String>(())
        });
        match result {
            Ok(Ok(())) => {
                if let Some(id) = self.dialog.take() {
                    window.close_dialog_by_id(id, cx);
                }
            }
            Ok(Err(error)) => self.problem = Some(error),
            Err(_) => return,
        }
        cx.notify();
    }
}

impl Render for WorkspaceEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.is_reading();
        let standalone = self.adding && self.previous.is_none();
        let enabled =
            !busy && !self.selected.is_empty() && (standalone || !typed(&self.name, cx).is_empty());
        let actions = [
            ("add-repos", workspace_text::ADD_REPOSITORIES, false),
            ("scan-repos", workspace_text::SCAN_FOLDER, true),
        ]
        .map(|(id, title, scan)| {
            button(id, title, !busy, cx).when(!busy, |item| {
                item.on_click(cx.listener(move |this, _, _, cx| this.choose(scan, cx)))
            })
        });
        let owner = cx.entity().downgrade();
        let place = self.place.clone();
        let choices = self.choices.clone();
        let selected = self.selected.clone();
        let count = choices.len();
        let dim = cx.theme().muted_foreground;
        let message = if busy {
            workspace_text::LOOKING_FOR_REPOSITORIES.to_owned()
        } else {
            self.message
                .clone()
                .unwrap_or_else(|| workspace_text::WORKSPACE_SELECTION_HINT.into())
        };
        v_flex()
            .gap_3()
            .text_sm()
            .when(!standalone, |form| {
                form.child(
                    Input::new(&self.name)
                        .text_sm()
                        .aria_label(controls::WORKSPACE_NAME),
                )
            })
            .child(h_flex().gap_2().flex_wrap().children(actions))
            .child(div().text_size(theme::SMALL).text_color(dim).child(message))
            .when(count > 0, |form| {
                let list = components::list(
                    "workspace-members",
                    count,
                    &self.place.scroll,
                    move |ix, cx| {
                        let path = &choices[ix];
                        let checked = selected.contains(path);
                        let icon = if checked {
                            IconName::Check
                        } else {
                            IconName::FolderGit2
                        };
                        let color = if checked { cx.theme().info } else { dim };
                        let owner = owner.clone();
                        let label = if checked {
                            workspace_text::EXCLUDE
                        } else {
                            workspace_text::INCLUDE
                        };
                        open_row(ix, checked, workspace_text::member_action(label, path), cx)
                            .track_focus(&place.rows.of(ix, cx))
                            .aria_selected(checked)
                            .child(row_hint(path.display().to_string()))
                            .child(row_icon(icon, color))
                            .child(row_name(project_name(path)))
                            .child(row_facts(
                                path.parent().map(short_path).unwrap_or_default(),
                                cx,
                            ))
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |this, cx| this.toggle(ix, cx));
                            })
                            .into_any_element()
                    },
                );
                form.child(
                    div()
                        .h(px((count.min(6) as f32) * components::ROW))
                        .child(list),
                )
            })
            .children(self.problem.as_ref().map(|problem| {
                div()
                    .id("workspace-error")
                    .max_h(px(72.))
                    .overflow_y_scroll()
                    .text_color(cx.theme().danger)
                    .child(problem.clone())
            }))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_color(dim)
                            .child(workspace_text::selected(self.selected.len())),
                    )
                    .child(
                        button(
                            "cancel-workspace",
                            crate::i18n::navigation::CANCEL,
                            true,
                            cx,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(id) = this.dialog.take() {
                                window.close_dialog_by_id(id, cx);
                            }
                        })),
                    )
                    .child(
                        primary_button(
                            "save-workspace",
                            if standalone {
                                crate::i18n::review::ADD
                            } else {
                                controls::SAVE_AND_OPEN
                            },
                            enabled,
                            cx,
                        )
                        .when(enabled, |item| {
                            item.on_click(
                                cx.listener(|this, _, window, cx| this.submit(window, cx)),
                            )
                        }),
                    ),
            )
    }
}
