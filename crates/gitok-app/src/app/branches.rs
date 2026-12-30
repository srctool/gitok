//! Tab Branches: berpindah, membuat, menggabungkan, dan menghapus branch.

mod cleanup;
mod workspace;
use crate::i18n::review as review_text;
use crate::i18n::{controls, history as history_text};
use std::path::PathBuf;

use super::context_menu::Target as MenuTarget;
use gitok_core::{BranchEntry, RepoNode};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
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

use super::{
    Gitok,
    dialog::Question,
    listing::Listing,
    operations::typed,
    queue::{Action, Kind},
};
use crate::{
    components::{self, blank, button, hint, icon_button, primary_button},
    theme,
};

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Group(&'static str, usize),
    Branch(BranchEntry),
}

/// Branch yang namanya memuat `filter`, dikelompokkan menurut letaknya.
fn rows(all: &[BranchEntry], filter: &str) -> Vec<Row> {
    let filter = filter.to_lowercase();
    let mut rows = Vec::new();
    for (title, is_remote) in [
        (review_text::LOCAL, false),
        (review_text::ONLY_ON_THE_REMOTE, true),
    ] {
        let found = all
            .iter()
            .filter(|branch| branch.is_remote == is_remote)
            .filter(|branch| branch.name.to_lowercase().contains(&filter))
            .collect::<Vec<_>>();
        if !found.is_empty() {
            rows.push(Row::Group(title, found.len()));
            rows.extend(found.into_iter().cloned().map(Row::Branch));
        }
    }
    rows
}

impl Gitok {
    pub(super) fn new_branch(&self, cx: &App) -> Action {
        Action::CreateBranch(typed(&self.branch_name, cx))
    }

    pub(super) fn create_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.act_here(Some(self.new_branch(cx)), window, cx);
    }

    /// Buka dialog untuk mengganti nama satu branch.
    pub(super) fn open_rename(
        &mut self,
        branch: &BranchEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.selected_repo().map(|repo| repo.path.clone()) else {
            return;
        };
        if self.is_covered()
            || self.refusal(&repo, Kind::Checkout).is_some()
            || self.rename.as_ref().and_then(WeakEntity::upgrade).is_some()
        {
            return;
        }
        let owner = cx.entity();
        let old = branch.name.clone();
        let view = cx.new(|cx: &mut Context<Rename>| {
            cx.observe(&owner, |_, _, cx| cx.notify()).detach();
            let name = cx.new(|cx| InputState::new(window, cx).placeholder(controls::NEW_NAME));
            name.update(cx, |input, cx| input.set_value(old, window, cx));
            cx.observe(&name, |_, _, cx| cx.notify()).detach();
            cx.subscribe_in(&name, window, |this, _, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.submit(window, cx);
                }
            })
            .detach();
            Rename {
                owner: owner.downgrade(),
                repo,
                branch: branch.clone(),
                name,
                dialog: None,
            }
        });
        let content = view.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .width(px(420.))
                .centered()
                .title(controls::RENAME_BRANCH)
                .child(content.clone())
        });
        self.rename = Some(view.downgrade());
        view.update(cx, |view, cx| {
            view.dialog = Some(id);
            window.focus(&view.name.focus_handle(cx), cx);
        });
    }

    pub(super) fn render_branches(&self, repo: &RepoNode, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.navigation.tab();
        let all = match &tab.listing {
            Some(Ok(Listing::Branches(all))) => all.clone(),
            Some(Err(error)) => return blank(error.to_string(), cx).into_any_element(),
            _ => return div().into_any_element(),
        };
        let name = typed(&self.branch_name, cx);
        let blocked = self.refusal(&repo.path, Kind::Checkout);
        let refusal = self.refusal_of(&repo.path, &self.new_branch(cx));
        let enabled = refusal.is_none();
        let create = primary_button(
            "create",
            crate::i18n::navigation::CREATE_BRANCH,
            enabled,
            cx,
        )
        .when(enabled, |this| {
            this.on_click(cx.listener(|this, _, window, cx| this.create_branch(window, cx)))
        });
        let rows = rows(&all, &name);
        let into = all
            .iter()
            .find(|branch| branch.is_current)
            .map(|branch| branch.name.clone());
        let owner = cx.entity().downgrade();
        let list = if rows.is_empty() {
            let text = if name.is_empty() {
                review_text::EMPTY_BRANCHES
            } else {
                review_text::NO_BRANCH_MATCH
            };
            blank(text, cx).into_any_element()
        } else {
            components::list(
                "branches",
                rows.len(),
                &tab.listing_place.scroll,
                move |ix, cx| render_row(ix, &rows[ix], blocked, into.as_deref(), &owner, cx),
            )
        };
        v_flex()
            .size_full()
            .child(
                components::entry(
                    &self.branch_name,
                    review_text::BRANCH_NAME,
                    hint(create, refusal.unwrap_or(review_text::NEW_BRANCH_HINT)),
                )
                .pb_1(),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        button(
                            "workspace-branch",
                            crate::i18n::workspace_branch::TITLE,
                            true,
                            cx,
                        )
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.workspace_branch(window, cx);
                        })),
                    )
                    .child(
                        button("protection", crate::i18n::protection::TITLE, true, cx).on_click(
                            cx.listener(|app, _, window, cx| {
                                app.manage_protection(window, cx);
                            }),
                        ),
                    )
                    .child(
                        button("cleanup", crate::i18n::cleanup::TITLE, true, cx).on_click(
                            cx.listener(|app, _, window, cx| {
                                app.cleanup(window, cx);
                            }),
                        ),
                    ),
            )
            .child(div().flex_1().min_h_0().child(list))
            .into_any_element()
    }
}

fn render_row(
    ix: usize,
    row: &Row,
    blocked: Option<&'static str>,
    into: Option<&str>,
    owner: &WeakEntity<Gitok>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let dim = theme.muted_foreground;
    let branch = match row {
        Row::Group(title, count) => {
            return components::counted_group(title, *count, None, cx).into_any_element();
        }
        Row::Branch(branch) => branch,
    };
    let elsewhere = branch.worktree.as_ref().map(|path| {
        let folder = path.file_name().unwrap_or(path.as_os_str());
        (
            review_text::worktree_folder(folder.display()),
            review_text::worktree_in_use(path.display()),
        )
    });
    let note = |text: String| {
        div()
            .id("note")
            .flex_none()
            .max_w(px(150.))
            .truncate()
            .text_size(theme::SMALL)
            .text_color(dim)
            .child(text)
    };
    let enabled = blocked.is_none();
    let end: AnyElement = if branch.is_current {
        note(history_text::CURRENT_BRANCH.into()).into_any_element()
    } else {
        // Saat HEAD terlepas tidak ada branch tujuan.
        let merge = into.map(|into| {
            let (merger, source) = (owner.clone(), branch.clone());
            let target = into.to_owned();
            let merge = button("merge", crate::i18n::preferences::MERGE, enabled, cx).when(
                enabled,
                |this| {
                    this.on_click(move |_, window, cx| {
                        let _ = merger.update(cx, |this, cx| {
                            this.preview_merge(source.clone(), target.clone(), window, cx);
                        });
                    })
                },
            );
            let tip = crate::i18n::operations::merge_title(&branch.name, into);
            hint(merge, blocked.unwrap_or(&tip))
        });
        let first = if let Some((text, tip)) = elsewhere {
            hint(note(text), tip)
        } else {
            let (switcher, target) = (owner.clone(), branch.clone());
            let switch = button("switch", controls::SWITCH, enabled, cx).when(enabled, |this| {
                this.on_click(move |_, window, cx| {
                    let _ = switcher.update(cx, |this, cx| {
                        this.act_here(Some(Action::Switch(target.clone())), window, cx);
                    });
                })
            });
            #[cfg(not(feature = "production"))]
            let switch = if !branch.is_remote {
                super::flows::measure(switch, super::flows::SWITCH_LOCAL)
            } else {
                switch
            };
            let tip = if branch.is_remote {
                review_text::TRACK_BRANCH_HINT
            } else {
                review_text::SWITCH_HINT
            };
            hint(switch, blocked.unwrap_or(tip))
        };
        let mut end = h_flex()
            .flex_none()
            .gap(px(6.))
            .child(first)
            .children(merge);
        // Nama dan penghapusan hanya milik branch lokal.
        if !branch.is_remote {
            let (renamer, target) = (owner.clone(), branch.clone());
            let rename = icon_button(
                "rename",
                IconName::Pencil,
                review_text::RENAME_THIS_BRANCH,
                cx,
            )
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                let _ = renamer.update(cx, |this, cx| {
                    this.open_rename(&target, window, cx);
                });
            });
            let (deleter, target) = (owner.clone(), branch.clone());
            let delete = icon_button(
                "delete",
                IconName::Trash,
                review_text::DELETE_THIS_BRANCH,
                cx,
            )
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                let _ = deleter.update(cx, |this, cx| {
                    if let Some(repo) = this.selected_repo().map(|repo| repo.path.clone()) {
                        let question = Question {
                            title: review_text::delete_branch_title(&target.name),
                            description: review_text::delete_branch_description(&target.name),
                            button: review_text::DELETE_BRANCH,
                        };
                        this.confirm(
                            question,
                            repo,
                            Action::DeleteBranch(target.clone()),
                            window,
                            cx,
                        );
                    }
                });
            });
            end = end.child(rename).child(delete);
        }
        end.into_any_element()
    };
    let (icon, color) = match branch.is_current {
        true => (IconName::Check, theme.info),
        false => (IconName::GitBranch, dim),
    };
    let name = branch.name.clone();
    let copy = icon_button(
        "copy-branch",
        IconName::Copy,
        review_text::COPY_BRANCH_NAME,
        cx,
    )
    .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(name.clone())));
    components::row(ix, cx)
        .tab_index(0)
        .focus_visible(move |s| s.border_color(color))
        .child(components::row_icon(icon, color))
        .child(
            components::row_name(branch.name.clone())
                .flex_shrink(1.)
                .min_w_0(),
        )
        .child(copy)
        .child(components::row_facts(
            history_text::branch_facts(&branch.updated, &branch.subject),
            cx,
        ))
        .child(end)
        .context_menu(MenuTarget::Branch(branch.clone(), into.map(str::to_owned)).menu(owner))
        .into_any_element()
}

/// Dialog untuk mengganti nama satu branch. Aturannya sama dengan tombol dan
/// pintasan, karena membaca [`Gitok::refusal_of`] yang sama.
pub(super) struct Rename {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    branch: BranchEntry,
    pub(super) name: Entity<InputState>,
    dialog: Option<DialogId>,
}

impl Rename {
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn action(&self, cx: &App) -> Action {
        let to = self.name.read(cx).value().trim().to_owned();
        Action::RenameBranch {
            branch: self.branch.clone(),
            to,
        }
    }

    fn refusal(&self, cx: &App) -> Option<&'static str> {
        self.owner
            .read_with(cx, |app, _| app.refusal_of(&self.repo, &self.action(cx)))
            .unwrap_or(Some(review_text::REPOSITORY_UNAVAILABLE))
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() || self.refusal(cx).is_some() {
            return;
        }
        let action = self.action(cx);
        // ponytail: dialog ditutup saat dikirim; bila git menolak belakangan,
        // alasannya tampil di halaman Branches. Tahan dialog terbuka bila galat
        // mulai sering, seperti hook yang menolak di dialog Amend.
        self.close(window, cx);
        let _ = self
            .owner
            .update(cx, |app, cx| app.act(self.repo.clone(), action, window, cx));
    }
}

impl Render for Rename {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let refusal = self.refusal(cx);
        let enabled = refusal.is_none();
        let rename = primary_button("rename-branch", controls::RENAME_BRANCH, enabled, cx)
            .when(enabled, |this| {
                this.on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
            });
        let old = self.branch.name.clone();
        v_flex()
            .gap_2()
            .text_sm()
            .child(
                Input::new(&self.name)
                    .cleanable(true)
                    .text_sm()
                    .aria_label(controls::NEW_NAME),
            )
            .child(hint(
                rename,
                refusal.unwrap_or(review_text::RENAME_BRANCH_HINT),
            ))
            .child(
                div()
                    .text_size(theme::SMALL)
                    .text_color(cx.theme().muted_foreground)
                    .child(review_text::rename_description(&old)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn branch(name: &str, is_remote: bool) -> BranchEntry {
        BranchEntry {
            name: name.into(),
            is_remote,
            is_current: false,
            worktree: None,
            updated: String::new(),
            subject: String::new(),
        }
    }

    #[test]
    fn the_name_filters_the_list() {
        let all = [
            branch("main", false),
            branch("Feature/a", false),
            branch("origin/feature/b", true),
        ];
        assert_eq!(rows(&all, "").len(), 5);
        assert_eq!(
            rows(&all, "feature"),
            [
                Row::Group("Local", 1),
                Row::Branch(all[1].clone()),
                Row::Group("Only on the remote", 1),
                Row::Branch(all[2].clone()),
            ]
        );
    }
}
