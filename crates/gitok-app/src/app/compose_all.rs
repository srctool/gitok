//! Dialog Auto Commit all di sidebar. Pratinjau repo dan pilihannya sebelum
//! pesannya disusun satu per satu.

use crate::i18n::{controls, workspace as workspace_text};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use gpui_kit::{
    AppContext as _, Context, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, WeakEntity, Window,
    assets::IconName,
    component::{ActiveTheme as _, WindowExt as _, dialog::DialogId, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{Gitok, queue::Action};
use crate::components::{
    self, button, open_row, primary_button, row_facts, row_hint, row_icon, row_name,
};

/// Satu baris pratinjau: repo, keterangan cakupannya, dan alasannya bila
/// belum bisa dipilih.
#[derive(Clone)]
struct Row {
    repo: PathBuf,
    label: String,
    detail: String,
    blocked: Option<&'static str>,
    action: Option<Action>,
}

pub(super) struct ComposeAll {
    owner: WeakEntity<Gitok>,
    dialog: Option<DialogId>,
    project: PathBuf,
    rows: Vec<Row>,
    selected: HashSet<usize>,
    scroll: UniformListScrollHandle,
}

impl Gitok {
    pub(super) fn edit_compose_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.operations.is_closing() || window.has_active_dialog(cx) {
            return;
        }
        let agent = self.settings.agent();
        let rows = self
            .project
            .workspace()
            .into_iter()
            .flat_map(|all| all.repos.iter())
            .map(|repo| {
                let action = self.new_auto_commit(&repo.path, agent, cx);
                let blocked = action
                    .as_ref()
                    .and_then(|action| self.refusal_of(&repo.path, action));
                Row {
                    label: repo.name(),
                    detail: self.compose_detail(&repo.path),
                    repo: repo.path.clone(),
                    blocked,
                    action,
                }
            })
            .collect::<Vec<_>>();
        let Some(project) = self.project.root().map(Path::to_owned) else {
            return;
        };
        let owner = cx.entity().downgrade();
        let view = cx.new(|_: &mut Context<ComposeAll>| {
            let selected = rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row.blocked.is_none() && row.action.is_some())
                .map(|(ix, _)| ix)
                .collect();
            ComposeAll {
                owner,
                dialog: None,
                project,
                rows,
                selected,
                scroll: UniformListScrollHandle::new(),
            }
        });
        self.compose_all_editor = Some(view.downgrade());
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .width(px(560.))
                .centered()
                .title(crate::i18n::navigation::AUTO_COMMIT_ALL)
                .overlay_closable(false)
                .child(content.clone())
        });
        view.update(cx, |view, _| view.dialog = Some(id));
    }
}

impl ComposeAll {
    /// Boleh dipilih dari tes: urutannya harus tetap urutan workspace.
    pub(super) fn toggle(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.rows.get(ix).is_some_and(|row| row.blocked.is_none()) {
            if !self.selected.remove(&ix) {
                self.selected.insert(ix);
            }
            cx.notify();
        }
    }

    /// Berapa repo dalam pratinjau, dan berapa yang terpilih.
    #[cfg(not(feature = "production"))]
    pub(super) fn preview(&self) -> (usize, usize) {
        (self.rows.len(), self.selected.len())
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog else { return };
        // HashSet tidak berurutan: jalan sesuai urutan workspace supaya
        // laporan dan antreannya bisa dibaca.
        let requests = (0..self.rows.len())
            .filter(|ix| self.selected.contains(ix))
            .filter_map(|ix| {
                let row = self.rows.get(ix)?;
                Some((row.repo.clone(), row.action.clone()?))
            })
            .collect::<Vec<_>>();
        let project = self.project.clone();
        let _ = self.owner.update(cx, |app, cx| {
            app.compose_all(&project, requests, window, cx);
        });
        window.close_dialog_by_id(dialog, cx);
        cx.notify();
    }
}

impl Render for ComposeAll {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let enabled = !self.selected.is_empty();
        let owner = cx.entity().downgrade();
        let rows = self.rows.clone();
        let selected = self.selected.clone();
        let count = rows.len();
        let dim = cx.theme().muted_foreground;
        v_flex()
            .gap_3()
            .text_sm()
            .child(div().text_color(dim).child(controls::FILL_MESSAGES_HELP))
            .when(count > 0, |form| {
                let scroll = self.scroll.clone();
                let list =
                    components::list("compose-all-members", count, &scroll, move |ix, cx| {
                        let row = &rows[ix];
                        let checked = selected.contains(&ix);
                        let blocked = row.blocked.is_some();
                        let icon = if checked {
                            IconName::Check
                        } else {
                            IconName::MessageSquareText
                        };
                        let color = if checked { cx.theme().info } else { dim };
                        let owner = owner.clone();
                        let detail = row
                            .blocked
                            .map_or_else(|| row.detail.clone(), str::to_owned);
                        let label = workspace_text::compose_row(&detail, &row.label);
                        let item = open_row(ix, checked, label.clone(), cx)
                            .aria_selected(checked)
                            .child(row_hint(label))
                            .child(row_icon(icon, color))
                            .child(row_name(row.label.clone()))
                            .child(row_facts(detail, cx));
                        if blocked {
                            item.into_any_element()
                        } else {
                            item.on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |this, cx| this.toggle(ix, cx));
                            })
                            .into_any_element()
                        }
                    });
                form.child(
                    div()
                        .h(px((count.min(6) as f32) * components::ROW))
                        .child(list),
                )
            })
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
                            "cancel-compose-all",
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
                        primary_button("fill-messages", controls::FILL_MESSAGES, enabled, cx).when(
                            enabled,
                            |item| {
                                item.on_click(
                                    cx.listener(|this, _, window, cx| this.submit(window, cx)),
                                )
                            },
                        ),
                    ),
            )
    }
}
