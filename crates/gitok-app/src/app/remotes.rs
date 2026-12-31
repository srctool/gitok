//! Tab Remotes. Tindakan ubah dan hapus membawa alamat yang dilihat pengguna,
//! supaya tidak menimpa perubahan dari terminal saat menunggu persetujuan.

use crate::i18n::controls;
use crate::i18n::operations as operations_text;
use crate::i18n::remotes as messages;
use gitok_core::{RemoteEntry, RepoNode, repository_url};
use gpui_kit::{
    AnyElement, App, Context, Focusable as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    assets::IconName,
    component::{ActiveTheme as _, WindowExt as _, h_flex, input::Input, v_flex},
    div,
    prelude::FluentBuilder as _,
};

use super::{
    Gitok,
    dialog::Question,
    listing::Listing,
    navigation::Page,
    operations::typed,
    queue::{Action, Kind},
};
use crate::{
    components::{self, blank, button, hint, icon_button, primary_button, row_hint},
    theme,
};

/// Remote lama bisa berisi kata sandi atau token. Jangan teruskan alamat itu
/// ke label, tooltip, dialog konfirmasi, maupun isian untuk mengubahnya.
pub(super) fn visible(url: &str) -> &str {
    if url.contains("://") && repository_url(url).is_err() {
        operations_text::ADDRESS_HIDDEN
    } else {
        url
    }
}

fn addresses(remote: &RemoteEntry) -> String {
    let mut text = messages::route(&remote.name, visible(&remote.fetch));
    if let Some(push) = &remote.push {
        for url in push.lines() {
            text.push('\n');
            text.push_str(&messages::push_address(visible(url)));
        }
    }
    text
}

impl Gitok {
    fn new_remote(&self, cx: &App) -> Action {
        let url = typed(&self.remote_url, cx);
        match &self.remote_editing {
            Some(remote) => Action::SetRemoteUrl {
                remote: remote.clone(),
                url,
            },
            None => Action::AddRemote {
                name: typed(&self.remote_name, cx),
                url,
            },
        }
    }

    pub(super) fn save_remote(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        if self.navigation.page() != Page::Remotes || self.is_covered() {
            return;
        }
        let action = self.new_remote(cx);
        if let Action::SetRemoteUrl { remote, url } = &action
            && self.refusal_of(&repo, &action).is_none()
        {
            if let Err(error) = repository_url(url) {
                self.notice = Some(error.to_string().into());
                cx.notify();
                return;
            }
            let question = Question {
                title: messages::change_title(&remote.name),
                description: messages::change_description(visible(&remote.fetch), visible(url)),
                button: operations_text::CHANGE_ADDRESS,
            };
            self.confirm(question, repo, action, window, cx);
        } else {
            self.act(repo, action, window, cx);
        }
    }

    pub(super) fn edit_remote(
        &mut self,
        remote: &RemoteEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.remote_editing = Some(remote.clone());
        let url = visible(&remote.fetch);
        let url = if url == remote.fetch {
            url.to_owned()
        } else {
            String::new()
        };
        self.remote_url
            .update(cx, |input, cx| input.set_value(url, window, cx));
        window.focus(&self.remote_url.focus_handle(cx), cx);
        cx.notify();
    }

    pub(super) fn confirm_remote_removal(
        &self,
        remote: &RemoteEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.navigation.repo().cloned() else {
            return;
        };
        let question = Question {
            title: operations_text::CONFIRM_REMOVE_REMOTE.into(),
            description: messages::remove_description(&addresses(remote)),
            button: crate::i18n::review::REMOVE,
        };
        self.confirm(
            question,
            repo,
            Action::RemoveRemote(remote.clone()),
            window,
            cx,
        );
    }

    pub(super) fn choose_hosting_source(
        &mut self,
        path: &std::path::Path,
        target: &RemoteEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = target.hosting_repository() else {
            return;
        };
        if !source.is_gitlab() || source.host() == "gitlab.com" {
            self.select_hosting_source(path, target, cx);
            return;
        }
        let owner = cx.entity().downgrade();
        let (path, target) = (path.to_owned(), target.clone());
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (owner, path, target) = (owner.clone(), path.clone(), target.clone());
            alert
                .title(messages::GITLAB_TITLE)
                .description(messages::gitlab_description(&source.url()))
                .confirm()
                .ok_text(messages::USE_MRS)
                .centered()
                .on_ok(move |_, _, cx| {
                    let _ =
                        owner.update(cx, |app, cx| app.select_hosting_source(&path, &target, cx));
                    true
                })
        });
    }

    fn select_hosting_source(
        &mut self,
        repo: &std::path::Path,
        remote: &RemoteEntry,
        cx: &mut Context<Self>,
    ) {
        if self.navigation.repo().map(|p| p.as_path()) != Some(repo)
            || !matches!(&self.navigation.tab().listing, Some(Ok(Listing::Remotes(rows))) if rows.contains(remote))
        {
            return;
        }
        if let Err(error) = self.settings.set_hosting_source(repo, remote) {
            self.notice = Some(error.into());
        }
        cx.notify();
    }

    pub(super) fn render_remotes(&self, repo: &RepoNode, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.navigation.tab();
        let all = match &tab.listing {
            Some(Ok(Listing::Remotes(all))) => all.clone(),
            Some(Err(error)) => return blank(error.to_string(), cx).into_any_element(),
            _ => return div().into_any_element(),
        };
        let blocked = self.refusal(&repo.path, Kind::Config);
        let busy = self.operations.is_doing(&repo.path, Kind::Config);
        let editing = self.remote_editing.as_ref();
        let refusal = self.refusal_of(&repo.path, &self.new_remote(cx));
        let label = if editing.is_some() {
            operations_text::CHANGE_ADDRESS_MENU
        } else {
            operations_text::ADD_REMOTE
        };
        let save = primary_button("save-remote", label, refusal.is_none(), cx)
            .when(refusal.is_none(), |this| {
                this.on_click(cx.listener(|this, _, window, cx| this.save_remote(window, cx)))
            });
        let name = match editing {
            Some(remote) => {
                let cancel = button("cancel-remote", crate::i18n::navigation::CANCEL, !busy, cx)
                    .when(!busy, |item| {
                        item.on_click(
                            cx.listener(|this, _, window, cx| this.cancel_edit_remote(window, cx)),
                        )
                    });
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(messages::editing(&remote.name)),
                    )
                    .child(cancel)
            }
            None => h_flex().child(
                Input::new(&self.remote_name)
                    .disabled(busy)
                    .text_sm()
                    .aria_label(controls::REMOTE_NAME),
            ),
        };
        let owner = cx.entity().downgrade();
        let path = repo.path.clone();
        let selected = self.settings.hosting_source(&path).cloned();
        let has_source = selected.as_ref().is_some_and(|source| {
            all.iter()
                .any(|r| super::hosting::matches_source(r, source))
        });
        let gitlab = has_source && self.settings.github_source(&path).is_none();
        let list = if all.is_empty() {
            blank(controls::EMPTY_REMOTES, cx).into_any_element()
        } else {
            components::list(
                "remotes",
                all.len(),
                &tab.listing_place.scroll,
                move |ix, cx| {
                    render_row(
                        ix,
                        &all[ix],
                        blocked.is_some(),
                        &owner,
                        &path,
                        selected.as_ref(),
                        cx,
                    )
                },
            )
        };
        v_flex()
            .size_full()
            .when_some(repo.status(), |panel, status| {
                panel
                    .child(div().px_6().child(self.identity_row(status, cx)))
                    .when_some(
                        status
                            .branch
                            .push_config
                            .problem()
                            .filter(|_| status.branch.has_remote),
                        |panel, reason| {
                            let message = messages::push_problem(
                                &repo.name(),
                                &status.branch.label(),
                                reason,
                            );
                            panel.child(
                                div()
                                    .px_6()
                                    .pb_1()
                                    .text_sm()
                                    .text_color(cx.theme().warning)
                                    .child(message),
                            )
                        },
                    )
            })
            .when(has_source, |panel| {
                panel.child(
                    h_flex()
                        .px_6()
                        .pb_1()
                        .gap_2()
                        .when(!gitlab, |row| {
                            row.child(
                                button("actions", crate::i18n::dashboard::TITLE, true, cx)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.actions_dashboard(window, cx);
                                    })),
                            )
                        })
                        .child(
                            button(
                                "open-hosting",
                                if gitlab {
                                    messages::GITLAB
                                } else {
                                    controls::GITHUB_ISSUES_PRS
                                },
                                true,
                                cx,
                            )
                            .on_click(
                                cx.listener(|app, _, window, cx| {
                                    app.open_hosting(false, window, cx)
                                }),
                            ),
                        ),
                )
            })
            .child(
                v_flex()
                    .flex_none()
                    .px_6()
                    .pb_2()
                    .gap_1()
                    .text_sm()
                    .child(name)
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.remote_url)
                                        .disabled(busy)
                                        .text_sm()
                                        .aria_label(controls::REMOTE_ADDRESS),
                                ),
                            )
                            .child(hint(
                                save,
                                refusal.unwrap_or(operations_text::SAVE_REMOTE_HINT),
                            )),
                    ),
            )
            .child(div().flex_1().min_h_0().child(list))
            .into_any_element()
    }

    pub(super) fn cancel_edit_remote(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.remote_editing = None;
        for input in [&self.remote_name, &self.remote_url] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        cx.notify();
    }
}

fn render_row(
    ix: usize,
    remote: &RemoteEntry,
    busy: bool,
    owner: &WeakEntity<Gitok>,
    repo: &std::path::Path,
    selected: Option<&(String, String)>,
    cx: &App,
) -> AnyElement {
    let mut row = components::row(ix, cx)
        .child(row_hint(addresses(remote)))
        .child(components::row_icon(
            IconName::Cloud,
            cx.theme().muted_foreground,
        ))
        .child(
            components::row_name(remote.name.clone())
                .flex_shrink(1.)
                .min_w_0(),
        )
        .child(components::row_facts(visible(&remote.fetch).to_owned(), cx));
    if let Some(push) = &remote.push {
        let urls = push.lines().map(visible).collect::<Vec<_>>().join(", ");
        row = row.child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(theme::SMALL)
                .text_color(cx.theme().muted_foreground)
                .child(messages::push_address(&urls)),
        );
    }
    if busy {
        return row.into_any_element();
    }
    if let Some(source_repo) = remote.hosting_repository() {
        let active = selected.is_some_and(|source| super::hosting::matches_source(remote, source));
        let owner = owner.clone();
        let target = remote.clone();
        let path = repo.to_owned();
        let label = match (source_repo.is_gitlab(), active) {
            (false, true) => messages::ACTIVE_SOURCE,
            (false, false) => operations_text::USE_FOR_ISSUES_PRS,
            (true, true) => messages::ACTIVE_GITLAB,
            (true, false) if source_repo.host() == "gitlab.com" => messages::USE_MRS,
            (true, false) => messages::USE_GITLAB,
        };
        let hint = messages::hosting_source(&source_repo);
        let source = components::choice(label, active, cx).on_click(move |_, window, cx| {
            if active {
                return;
            }
            let _ = owner.update(cx, |app, cx| {
                app.choose_hosting_source(&path, &target, window, cx)
            });
        });
        row = row.child(components::hint(source, hint));
    }
    let sender = owner.clone();
    let destination = remote.clone();
    let path = repo.to_owned();
    row = row.child(button("push-to", controls::PUSH_TO, true, cx).on_click(
        move |_, window, cx| {
            let _ = sender.update(cx, |app, cx| {
                app.push_to(path.clone(), destination.clone(), window, cx);
            });
        },
    ));
    let (changer, changed) = (owner.clone(), remote.clone());
    let (remover, removed) = (owner.clone(), remote.clone());
    row.child(
        button("edit-remote", controls::EDIT, true, cx).on_click(move |_, window, cx| {
            let _ = changer.update(cx, |this, cx| this.edit_remote(&changed, window, cx));
        }),
    )
    .child(
        icon_button(
            "remove-remote",
            IconName::Trash,
            operations_text::REMOVE_THIS_REMOTE,
            cx,
        )
        .on_click(move |_, window, cx| {
            let _ = remover.update(cx, |this, cx| {
                this.confirm_remote_removal(&removed, window, cx)
            });
        }),
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_credentials_are_hidden_in_both_directions() {
        let entry = RemoteEntry {
            name: "origin".into(),
            fetch: "https://user:secret@host/x".into(),
            push: Some("https://host/x?token=secret\ngit@host:x.git".into()),
        };
        let text = addresses(&entry);
        assert!(!text.contains("secret"));
        assert!(text.starts_with(&messages::route("origin", operations_text::ADDRESS_HIDDEN)));
        assert!(text.contains("git@host:x.git"));
        assert_eq!(text.lines().count(), 3);
        let new = "https://example.org/next.git";
        let change = messages::change_description(visible(&entry.fetch), visible(new));
        assert!(change.contains(new));
        assert!(!change.contains("secret"));
        assert!(!messages::remove_description(&text).contains("secret"));
    }
}
