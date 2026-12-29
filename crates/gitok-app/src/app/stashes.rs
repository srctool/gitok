//! Tab Stashes: perubahan yang disisihkan di repo terpilih.

use crate::i18n::workspace as workspace_text;
use gitok_core::{RepoNode, RepoStatus, Stash};
use gpui_kit::{
    AnyElement, App, Context, Div, FontWeight, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    assets::IconName,
    component::{ActiveTheme as _, h_flex, v_flex},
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
    rules,
};
use crate::components::{self, blank, button, counted_button, hint, icon_button};

pub(super) fn title(stash: &Stash) -> String {
    match &stash.message {
        Some(message) => message.clone(),
        None => crate::i18n::operations::NO_MESSAGE.into(),
    }
}

/// Tempat stash dibuat.
pub(super) fn origin(stash: &Stash) -> String {
    match &stash.branch {
        Some(branch) => format!("on {branch}"),
        None => "on a detached HEAD".into(),
    }
}

impl Gitok {
    pub(super) fn new_stash(&self, cx: &App) -> Action {
        Action::Stash(typed(&self.stash_message, cx))
    }

    pub(super) fn create_stash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.act_here(Some(self.new_stash(cx)), window, cx);
    }

    fn confirm_drop(&mut self, stash: &Stash, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let name = match &stash.message {
            Some(message) => format!("\"{message}\""),
            None => format!("The stash from {} {}", stash.commit.day, stash.commit.time),
        };
        let question = Question {
            title: workspace_text::CONFIRM_DELETE_STASH.into(),
            description: format!(
                "{name} and the changes in it will be deleted and cannot be brought back."
            ),
            button: workspace_text::DELETE,
        };
        let action = Action::DropStash(stash.clone());
        self.confirm(question, repo, action, window, cx);
    }

    pub(super) fn render_stashes(
        &self,
        repo: &RepoNode,
        status: &RepoStatus,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tab = self.navigation.tab();
        if let Some(opened) = &tab.commit {
            return self.render_commit(opened, cx);
        }
        let all = match &tab.listing {
            Some(Ok(Listing::Stashes(all))) => all.clone(),
            Some(Err(error)) => return blank(error.to_string(), cx).into_any_element(),
            _ => return div().into_any_element(),
        };
        let refusal = self.refusal_of(&repo.path, &self.new_stash(cx));
        let enabled = refusal.is_none();
        let count = rules::stashable(status);
        let create = counted_button(
            "create",
            crate::i18n::navigation::STASH_CHANGES,
            count,
            enabled,
            cx,
        )
        .when(enabled, |this| {
            this.on_click(cx.listener(|this, _, window, cx| this.create_stash(window, cx)))
        });
        let blocked = self.refusal(&repo.path, Kind::Stash);
        let owner = cx.entity().downgrade();
        let list = if all.is_empty() {
            blank(workspace_text::EMPTY_STASHES, cx).into_any_element()
        } else {
            components::list(
                "stashes",
                all.len(),
                &tab.listing_place.scroll,
                move |ix, cx| render_row(ix, &all[ix], blocked, &owner, cx),
            )
        };
        v_flex()
            .size_full()
            .child(
                components::entry(
                    &self.stash_message,
                    workspace_text::MESSAGE_FOR_THE_NEW_STASH,
                    hint(create, refusal.unwrap_or(workspace_text::STASH_HINT)),
                )
                .pb_2(),
            )
            .child(div().flex_1().min_h_0().child(list))
            .into_any_element()
    }

    /// Tombol untuk stash yang sedang dibuka.
    pub(super) fn render_stash_buttons(&self, stash: &Stash, cx: &mut Context<Self>) -> Div {
        let selected = self.navigation.repo();
        let blocked = selected.and_then(|repo| self.refusal(repo, Kind::Stash));
        stash_buttons(stash, blocked, &cx.entity().downgrade(), cx)
    }
}

fn stash_buttons(
    stash: &Stash,
    blocked: Option<&'static str>,
    owner: &WeakEntity<Gitok>,
    cx: &App,
) -> Div {
    let enabled = blocked.is_none();
    let restore =
        |id: &'static str, label: &'static str, tip: &'static str, action: fn(Stash) -> Action| {
            let (owner, stash) = (owner.clone(), stash.clone());
            let button = button(id, label, enabled, cx).when(enabled, |this| {
                this.on_click(move |_, window, cx| {
                    // Barisnya sendiri juga bisa ditekan.
                    cx.stop_propagation();
                    let _ = owner.update(cx, |this, cx| {
                        this.act_here(Some(action(stash.clone())), window, cx);
                    });
                })
            });
            hint(button, blocked.unwrap_or(tip))
        };
    let (remover, target) = (owner.clone(), stash.clone());
    h_flex()
        .flex_none()
        .gap(px(6.))
        .child(restore(
            "pop",
            workspace_text::POP,
            workspace_text::POP_HINT,
            Action::PopStash,
        ))
        .child(restore(
            "apply",
            workspace_text::APPLY,
            workspace_text::APPLY_HINT,
            Action::ApplyStash,
        ))
        .child(
            icon_button(
                "drop",
                IconName::Trash,
                workspace_text::DELETE_THIS_STASH,
                cx,
            )
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                let _ = remover.update(cx, |this, cx| this.confirm_drop(&target, window, cx));
            }),
        )
}

fn render_row(
    ix: usize,
    stash: &Stash,
    blocked: Option<&'static str>,
    owner: &WeakEntity<Gitok>,
    cx: &App,
) -> AnyElement {
    let dim = cx.theme().muted_foreground;
    let (day, time) = (&stash.commit.day, &stash.commit.time);
    let facts = format!("{}  ·  {day} {time}", origin(stash));
    let (opener, target) = (owner.clone(), stash.clone());
    components::open_row(ix, false, format!("{}, {facts}", title(stash)), cx)
        .child(components::row_icon(IconName::Archive, dim))
        .child(
            components::row_name(title(stash)).when(stash.message.is_none(), |this| {
                this.font_weight(FontWeight::NORMAL).text_color(dim)
            }),
        )
        .child(components::row_facts(facts, cx))
        .child(stash_buttons(stash, blocked, owner, cx))
        .on_click(move |_, _, cx| {
            let _ = opener.update(cx, |this, cx| this.open_stash(target.clone(), cx));
        })
        .into_any_element()
}
