//! Tab Worktrees: folder kerja tambahan milik repo terpilih.

use crate::i18n::controls;
use crate::i18n::workspace as workspace_text;
use std::path::PathBuf;

use gitok_core::{RepoNode, Worktree};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    assets::IconName,
    component::{ActiveTheme as _, v_flex},
    div,
    prelude::FluentBuilder as _,
};

use super::{
    Gitok,
    dialog::Question,
    listing::Listing,
    operations::typed,
    queue::{Action, Kind},
    repositories::short_path,
    rules,
};
use crate::{
    components::{self, blank, button, hint, icon_button, primary_button, row_hint},
    theme,
};

impl Gitok {
    pub(super) fn new_worktree(&self, cx: &App) -> Option<Action> {
        let Some(Ok(Listing::Worktrees(all))) = &self.navigation.tab().listing else {
            return None;
        };
        let branch = typed(&self.worktree_name, cx);
        Some(Action::AddWorktree {
            path: all.path_for(&branch),
            branch,
        })
    }

    pub(super) fn create_worktree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.act_here(self.new_worktree(cx), window, cx);
    }

    /// Buka worktree sebagai proyek. Bila itu sebuah submodule, yang dibuka
    /// adalah proyek yang memuatnya.
    pub(super) fn open_worktree(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opening = cx.spawn_in(window, async move |this, cx| {
            let target = path.clone();
            let project = cx
                .background_spawn(async move { gitok_core::outermost(&target) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.open(project, Some(path), window, cx)
            });
        });
        self.navigation.open_project_later(opening);
    }

    /// Folder-nya benar-benar terhapus, jadi tanyakan dulu.
    fn confirm_removal(
        &mut self,
        worktree: &Worktree,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let folder = short_path(&worktree.path);
        let description = if worktree.is_missing {
            format!(
                "{folder} cannot be found. Git will forget this worktree. If the folder is on a \
                 disk that is not connected, keep it instead."
            )
        } else {
            format!(
                "{folder} will be deleted and cannot be brought back, including files that Git \
                 ignores, such as .env and build output. Its branch and commits are kept."
            )
        };
        let question = Question {
            title: workspace_text::CONFIRM_REMOVE_WORKTREE.into(),
            description,
            button: crate::i18n::review::REMOVE,
        };
        let action = Action::RemoveWorktree(worktree.path.clone());
        self.confirm(question, repo, action, window, cx);
    }

    pub(super) fn render_worktrees(&self, repo: &RepoNode, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.navigation.tab();
        let all = match &tab.listing {
            Some(Ok(Listing::Worktrees(all))) => all.clone(),
            Some(Err(error)) => return blank(error.to_string(), cx).into_any_element(),
            _ => return div().into_any_element(),
        };
        let branch = typed(&self.worktree_name, cx);
        let blocked = self.refusal(&repo.path, Kind::Worktree);
        let refusal = self
            .new_worktree(cx)
            .and_then(|action| self.refusal_of(&repo.path, &action));
        let enabled = refusal.is_none();
        let create = primary_button(
            "create",
            crate::i18n::navigation::CREATE_WORKTREE,
            enabled,
            cx,
        )
        .when(enabled, |this| {
            this.on_click(cx.listener(|this, _, window, cx| this.create_worktree(window, cx)))
        });
        let explanation = if branch.is_empty() {
            workspace_text::WORKTREE_HINT.into()
        } else {
            format!("Creates {}", short_path(&all.path_for(&branch)))
        };
        let owner = cx.entity().downgrade();
        let count = all.entries.len();
        let list = components::list(
            "worktrees",
            count,
            &tab.listing_place.scroll,
            move |ix, cx| render_row(ix, &all.entries[ix], blocked.is_some(), &owner, cx),
        );
        v_flex()
            .size_full()
            .child(components::entry(
                &self.worktree_name,
                workspace_text::BRANCH_FOR_THE_NEW_WORKTREE,
                hint(
                    create,
                    refusal.unwrap_or(workspace_text::WORKTREE_BRANCH_HINT),
                ),
            ))
            .child(
                div()
                    .flex_none()
                    .px_6()
                    .pt_1()
                    .pb_3()
                    .truncate()
                    .text_size(theme::SMALL)
                    .text_color(cx.theme().muted_foreground)
                    .child(explanation),
            )
            .child(div().flex_1().min_h_0().child(list))
            .into_any_element()
    }
}

fn render_row(
    ix: usize,
    worktree: &Worktree,
    busy: bool,
    owner: &WeakEntity<Gitok>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let dim = theme.muted_foreground;
    let note = [
        (worktree.is_missing, "folder not found"),
        (worktree.is_locked, "locked"),
        (worktree.is_main, "main folder"),
        (worktree.is_current, "open now"),
    ]
    .into_iter()
    .filter(|(applies, _)| *applies)
    .map(|(_, text)| text)
    .collect::<Vec<_>>()
    .join(", ");
    let name = worktree
        .path
        .file_name()
        .unwrap_or(worktree.path.as_os_str());
    let (icon, color) = match worktree.is_current {
        true => (IconName::Check, theme.info),
        false => (IconName::Folder, dim),
    };
    let head = match &worktree.branch {
        Some(branch) => format!("on {branch}"),
        None => format!("detached at {}", worktree.oid.get(..7).unwrap_or_default()),
    };
    components::row(ix, cx)
        .child(row_hint(worktree.path.display().to_string()))
        .child(components::row_icon(icon, color))
        .child(components::row_name(name.display().to_string()))
        .child(components::row_facts(head, cx))
        .when(!note.is_empty(), |this| {
            this.child(
                div()
                    .flex_none()
                    .text_size(theme::SMALL)
                    .text_color(if worktree.is_missing {
                        theme.warning
                    } else {
                        dim
                    })
                    .child(note),
            )
        })
        .when(!worktree.is_current && !worktree.is_missing, |this| {
            let (owner, path) = (owner.clone(), worktree.path.clone());
            let target = path.clone();
            let app = owner.clone();
            this.child(
                button("worktree-window", controls::NEW_WINDOW, true, cx).on_click(
                    move |_, _, cx| {
                        let _ =
                            app.update(cx, |this, cx| this.open_repo_window(target.clone(), cx));
                    },
                ),
            )
            .child(button("open-worktree", controls::OPEN, true, cx).on_click(
                move |_, window, cx| {
                    let _ =
                        owner.update(cx, |this, cx| this.open_worktree(path.clone(), window, cx));
                },
            ))
        })
        .when(
            !busy
                && !worktree.is_current
                && !worktree.is_main
                && !worktree.is_locked
                && !worktree.is_missing
                && worktree.branch.is_some(),
            |this| {
                let (owner, target) = (owner.clone(), worktree.clone());
                this.child(
                    button("agent-worktree", controls::AGENT_TASK, true, cx).on_click(
                        move |_, window, cx| {
                            let _ =
                                owner.update(cx, |app, cx| app.assign(target.clone(), window, cx));
                        },
                    ),
                )
            },
        )
        .when(rules::kept(worktree).is_none() && !busy, |this| {
            let (owner, target) = (owner.clone(), worktree.clone());
            this.child(
                icon_button(
                    "remove",
                    IconName::Trash,
                    workspace_text::REMOVE_THIS_WORKTREE,
                    cx,
                )
                .on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        this.confirm_removal(&target, window, cx);
                    });
                }),
            )
        })
        .into_any_element()
}
