//! Sesi bernama hanya menyimpan konteks tampilan dan draf lokal.
//! Tidak ada checkout, perintah tertunda, atau isi file yang diputar ulang.
use super::{
    Gitok,
    navigation::{Layout, Navigation},
    operations::typed,
};
use crate::i18n::controls;
use crate::i18n::operations as operations_text;
use crate::i18n::sessions as messages;
use crate::i18n::workspace as workspace_text;
use crate::{
    components::{button, primary_button},
    platform::folders,
    projects::SavedWorkspace,
    storage,
};
use gitok_core::Workspace;
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{
        WindowExt as _,
        dialog::DialogId,
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

mod recovery;
pub(super) use recovery::Recovery;

const FILE: &str = "sessions.json";

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Session {
    name: String,
    root: PathBuf,
    workspace: Option<SavedWorkspace>,
    #[serde(default)]
    roots: Vec<PathBuf>,
    active: PathBuf,
    tabs: Vec<PathBuf>,
    layouts: HashMap<PathBuf, Layout>,
    branches: HashMap<PathBuf, String>,
    drafts: HashMap<PathBuf, String>,
    busy: bool,
}

pub(super) struct Pending {
    session: Session,
    replace: HashMap<PathBuf, String>,
}

fn read(folder: &Path) -> Result<Vec<Session>, String> {
    storage::read(folder, FILE).map_err(messages::read_error)
}

fn write(
    folder: &Path,
    old: Option<&Session>,
    new: Option<Session>,
) -> Result<Vec<Session>, String> {
    let mut list = read(folder)?;
    if let Some(old) = old {
        let i = list
            .iter()
            .position(|s| s == old)
            .ok_or(workspace_text::SESSION_CHANGED)?;
        list.remove(i);
    }
    if let Some(new) = new {
        if new.name.trim().is_empty() || new.name.contains(char::is_control) {
            return Err(workspace_text::ENTER_A_SESSION_NAME.into());
        }
        if list
            .iter()
            .any(|s| s.name.to_lowercase() == new.name.to_lowercase())
        {
            return Err(workspace_text::SESSION_EXISTS.into());
        }
        list.insert(0, new);
    }
    storage::write(folder, FILE, &list).map_err(messages::save_error)?;
    Ok(list)
}

impl Gitok {
    fn capture_session(&self, name: String, cx: &App) -> Result<Session, String> {
        let ws = self
            .project
            .workspace()
            .ok_or(workspace_text::OPEN_A_PROJECT_FIRST)?;
        let active = self
            .navigation
            .repo()
            .cloned()
            .ok_or(workspace_text::SELECT_A_REPOSITORY_FIRST)?;
        let mut branches = HashMap::new();
        let mut drafts = HashMap::new();
        for repo in &ws.repos {
            if let Some(status) = repo.status() {
                branches.insert(repo.path.clone(), status.branch.label());
                let text = self.drafts.message(&repo.path, cx);
                if !text.is_empty() {
                    drafts.insert(repo.path.clone(), text.to_string());
                }
            }
        }
        Ok(Session {
            name,
            root: ws.root().path.clone(),
            workspace: self.project.saved.clone(),
            roots: self.project.roots.clone(),
            active,
            tabs: self.navigation.tabs.0.clone(),
            layouts: self.navigation.snapshots(cx),
            branches,
            drafts,
            busy: !self.operations.is_idle(),
        })
    }

    pub(super) fn resume_session(
        &mut self,
        pending: Pending,
        ws: &Workspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut s = pending.session;
        let mut notes = Vec::new();
        if s.busy {
            notes.push(workspace_text::SESSION_BUSY.to_owned());
        }
        let valid = |path: &Path| ws.find(path).and_then(|r| r.status()).is_some();
        s.layouts.retain(|p, _| valid(p));
        s.tabs.retain(|p| valid(p));
        for (path, branch) in &s.branches {
            let Some(status) = ws.find(path).and_then(|r| r.status()) else {
                notes.push(messages::unavailable(path));
                continue;
            };
            let actual = status.branch.label();
            if &actual != branch {
                notes.push(messages::changed_branch(path, &actual, branch));
                if let Some(layout) = s.layouts.get_mut(path) {
                    layout.branch_changed();
                }
            }
            if let Some(message) = s.drafts.get(path) {
                self.draft(path, window, cx);
                let expected = pending.replace.get(path).map_or("", String::as_str);
                if self.drafts.message(path, cx).as_ref() != message
                    && !self.drafts.fill(path, expected, message, window, cx)
                {
                    notes.push(messages::kept_draft(path));
                }
            }
        }
        let selected = if valid(&s.active) {
            s.active
        } else {
            ws.repos
                .iter()
                .find(|r| r.status().is_some())
                .unwrap_or_else(|| ws.root())
                .path
                .clone()
        };
        self.navigation = Navigation::from_session(selected, s.tabs, s.layouts);
        if !notes.is_empty() {
            self.notice = Some(notes.join("\n").into());
        }
    }

    pub(super) fn sessions(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Manager>> {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let owner = cx.weak_entity();
        let folder = folders::settings();
        let result = folder
            .as_deref()
            .ok_or_else(|| operations_text::SETTINGS_FOLDER_UNAVAILABLE.to_owned())
            .and_then(read);
        let (list, note) = match result {
            Ok(items) => (items, None),
            Err(reason) => (vec![], Some(reason)),
        };
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(controls::SESSION_NAME));
        let view = cx.new(|_| Manager {
            owner,
            folder,
            dialog: None,
            list,
            note,
            name,
            confirm: None,
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |d, _, _| {
            d.title(crate::i18n::navigation::WORKSPACE_SESSIONS)
                .centered()
                .width(px(620.))
                .child(content.clone())
        });
        view.update(cx, |v, _| v.dialog = Some(id));
        Some(view)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Edit {
    New,
    Update(usize),
    Delete(usize),
}

pub(super) struct Manager {
    owner: WeakEntity<Gitok>,
    folder: Option<PathBuf>,
    dialog: Option<DialogId>,
    list: Vec<Session>,
    pub(super) name: Entity<InputState>,
    pub(super) note: Option<String>,
    confirm: Option<Edit>,
}

impl Manager {
    pub(super) fn edit(&mut self, action: Edit, cx: &mut Context<Self>) {
        if action != Edit::New && self.confirm != Some(action) {
            self.confirm = Some(action);
            self.note = Some(workspace_text::CONFIRM_SESSION_CHANGE.into());
            cx.notify();
            return;
        }
        self.confirm = None;
        let result = (|| {
            let folder = self
                .folder
                .as_deref()
                .ok_or(operations_text::SETTINGS_FOLDER_UNAVAILABLE)?;
            let old = match action {
                Edit::New => None,
                Edit::Update(i) | Edit::Delete(i) => Some(
                    self.list
                        .get(i)
                        .ok_or(workspace_text::SESSION_UNAVAILABLE)?,
                ),
            };
            let new = if matches!(action, Edit::Delete(_)) {
                None
            } else {
                let name = old.map_or_else(|| typed(&self.name, cx), |s| s.name.clone());
                Some(
                    self.owner
                        .read_with(cx, |app, cx| app.capture_session(name, cx))
                        .map_err(|_| workspace_text::PROJECT_CLOSED)??,
                )
            };
            write(folder, old, new)
        })();
        self.note = Some(match result {
            Ok(list) => {
                self.list = list;
                workspace_text::SESSIONS_SAVED_LOCALLY.into()
            }
            Err(e) => e,
        });
        cx.notify();
    }

    pub(super) fn restore(
        &mut self,
        index: usize,
        replace: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.list.get(index).cloned() else {
            return;
        };
        let Some(id) = self.dialog.take() else { return };
        window.close_dialog_by_id(id, cx);
        let _ = self.owner.update(cx, |app, cx| {
            let mut expected = HashMap::new();
            if replace {
                for path in s.drafts.keys() {
                    expected.insert(path.clone(), app.drafts.message(path, cx).to_string());
                }
            }
            app.open_target(
                s.root.clone(),
                s.workspace.clone(),
                s.roots.clone(),
                Some(s.active.clone()),
                window,
                cx,
            );
            app.project.resuming = Some(Pending {
                session: s,
                replace: expected,
            });
        });
    }
}

impl Render for Manager {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let can_save = self
            .owner
            .read_with(cx, |app, _| app.project.workspace().is_some())
            .unwrap_or(false);
        let mut body = v_flex()
            .gap_2()
            .text_sm()
            .child(controls::SESSION_PRIVACY)
            .when(can_save, |body| {
                body.child(
                    h_flex()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .child(Input::new(&self.name).aria_label(controls::SESSION_NAME)),
                        )
                        .child(
                            primary_button("save-session", controls::SAVE_SESSION, true, cx)
                                .on_click(cx.listener(|v, _, _, cx| v.edit(Edit::New, cx))),
                        ),
                )
            });
        if let Some(note) = &self.note {
            body = body.child(note.clone());
        }
        if self.list.is_empty() {
            return body.child(controls::NO_SAVED_SESSIONS);
        }
        let mut rows = v_flex()
            .id("sessions-list")
            .max_h(px(340.))
            .overflow_y_scroll()
            .gap_3();
        for (i, s) in self.list.iter().enumerate() {
            let conflict = self
                .owner
                .read_with(cx, |app, cx| {
                    s.drafts.iter().any(|(p, m)| {
                        let current = app.drafts.message(p, cx);
                        !current.is_empty() && current.as_ref() != m
                    })
                })
                .unwrap_or(false);
            let actions = h_flex()
                .gap_1()
                .flex_wrap()
                .child(
                    button(
                        ("restore-session", i),
                        if conflict {
                            workspace_text::OPEN_KEEP_DRAFTS
                        } else {
                            crate::i18n::controls::OPEN
                        },
                        true,
                        cx,
                    )
                    .on_click(cx.listener(move |v, _, w, cx| v.restore(i, false, w, cx))),
                )
                .when(conflict, |a| {
                    a.child(
                        button(
                            ("replace-drafts", i),
                            workspace_text::OPEN_REPLACE_DRAFTS,
                            true,
                            cx,
                        )
                        .on_click(cx.listener(move |v, _, w, cx| v.restore(i, true, w, cx))),
                    )
                })
                .when(can_save, |a| {
                    a.child(
                        button(
                            ("update-session", i),
                            if self.confirm == Some(Edit::Update(i)) {
                                workspace_text::CONFIRM_UPDATE
                            } else {
                                workspace_text::UPDATE
                            },
                            true,
                            cx,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| v.edit(Edit::Update(i), cx))),
                    )
                })
                .child(
                    button(
                        ("delete-session", i),
                        if self.confirm == Some(Edit::Delete(i)) {
                            workspace_text::CONFIRM_DELETE
                        } else {
                            workspace_text::DELETE
                        },
                        true,
                        cx,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| v.edit(Edit::Delete(i), cx))),
                );
            rows = rows.child(
                v_flex()
                    .flex_none()
                    .gap_1()
                    .child(s.name.clone())
                    .child(s.active.display().to_string())
                    .child(actions),
            );
        }
        body.child(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn sample(root: &Path, name: &str) -> Session {
        Session {
            name: name.into(),
            root: root.into(),
            workspace: None,
            roots: vec![],
            active: root.into(),
            tabs: vec![],
            layouts: HashMap::new(),
            branches: HashMap::from([(root.to_owned(), "main".into())]),
            drafts: HashMap::from([(root.to_owned(), "draft".into())]),
            busy: true,
        }
    }

    #[test]
    fn stale_updates_and_duplicate_names_preserve_other_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        let old = sample(folder, "Kantor");
        write(folder, None, Some(old.clone())).unwrap();
        assert!(read(folder).unwrap()[0].busy);
        for name in [" ", "kanTOR", "two\nlines"] {
            assert!(write(folder, None, Some(sample(folder, name))).is_err());
        }
        write(folder, None, Some(sample(folder, "Klien"))).unwrap();
        let mut updated = old.clone();
        updated.busy = false;
        updated.drafts.clear();
        write(folder, Some(&old), Some(updated.clone())).unwrap();
        assert!(write(folder, Some(&old), None).is_err());
        assert!(write(folder, Some(&old), Some(old.clone())).is_err());
        let all = read(folder).unwrap();
        assert!(all.len() == 2 && all[0] == updated);
        let left = write(folder, Some(&updated), None).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].name, "Klien");
    }

    #[test]
    fn corrupt_session_data_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        std::fs::write(&path, "broken").unwrap();
        assert!(write(dir.path(), None, Some(sample(dir.path(), "Home"))).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "broken");
    }
}
