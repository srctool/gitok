//! Repository-local profile editor. Saving never invokes a deployment tool.
use super::Gitok;
use crate::{
    components::{button, choice_with_id, primary_button},
    i18n::git_tools as text,
};
use gitok_core::git_tools::deployment::{Destination, Transport};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window,
    component::{
        WindowExt as _, h_flex,
        input::{Input, InputState},
        v_flex,
    },
    px,
};
use std::{path::PathBuf, sync::Arc};

pub(super) struct Editor {
    owner: WeakEntity<Gitok>,
    repo: PathBuf,
    session: Arc<()>,
    profiles: Vec<Destination>,
    selected: Option<usize>,
    fields: [Entity<InputState>; 4],
    transport: Transport,
    allow_ftp: bool,
    removing: bool,
    problem: Option<String>,
}

impl Gitok {
    pub(super) fn edit_destinations(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Editor>> {
        if window.has_active_dialog(cx) || self.operations.is_closing() {
            return None;
        }
        let repo = self.navigation.repo()?.clone();
        let profiles = self.settings.destinations(&repo).to_vec();
        let owner = cx.weak_entity();
        let fields = text::PROFILE_FIELDS
            .map(|label| cx.new(|cx| InputState::new(window, cx).placeholder(label)));
        let editor = cx.new(|_| Editor {
            owner,
            repo,
            session: self.project.session.clone(),
            profiles,
            selected: None,
            fields,
            transport: Transport::default(),
            allow_ftp: false,
            removing: false,
            problem: None,
        });
        let content = editor.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(text::PROFILES)
                .centered()
                .width(px(540.))
                .child(content.clone())
        });
        Some(editor)
    }
}

impl Editor {
    pub(super) fn choose_transport(&mut self, mode: Transport, cx: &mut Context<Self>) {
        self.allow_ftp = false;
        self.transport = mode;
        self.problem = None;
        self.removing = false;
        cx.notify();
    }
    pub(super) fn consent(&mut self, cx: &mut Context<Self>) {
        self.allow_ftp = !self.allow_ftp;
        self.problem = None;
        cx.notify();
    }
    #[cfg(not(feature = "production"))]
    pub(super) fn fill(&mut self, values: [&str; 4], w: &mut Window, cx: &mut Context<Self>) {
        for (input, value) in self.fields.iter().zip(values) {
            input.update(cx, |v, cx| v.set_value(value.to_owned(), w, cx));
        }
    }

    pub(super) fn select(
        &mut self,
        selected: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected = selected;
        let profile = selected.map(|i| &self.profiles[i]);
        self.transport = profile.map(Destination::transport).unwrap_or_default();
        self.allow_ftp = false;
        self.removing = false;
        self.problem = None;
        let values = profile
            .map(|p| {
                [
                    p.name().to_owned(),
                    p.host().to_owned(),
                    p.port().map(|n| n.to_string()).unwrap_or_default(),
                    p.folder().to_owned(),
                ]
            })
            .unwrap_or_default();
        for (input, value) in self.fields.iter().zip(values) {
            input.update(cx, |v, cx| v.set_value(value, window, cx));
        }
        cx.notify();
    }

    fn apply(
        &mut self,
        remove: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut next = self.profiles.clone();
        if remove {
            let Some(index) = self.selected else {
                return Ok(());
            };
            if !self.removing {
                self.removing = true;
                return Ok(());
            }
            next.remove(index);
        } else {
            if self.transport == Transport::PlainFtp && !self.allow_ftp {
                return Err(text::FTP_WARNING.into());
            }
            let [name, host, port, folder] = self
                .fields
                .each_ref()
                .map(|v| v.read(cx).value().to_string());
            let port = if port.trim().is_empty() {
                None
            } else {
                Some(port.trim().parse().map_err(|_| text::INVALID_PORT)?)
            };
            let profile = Destination::new(&name, self.transport, &host, port, &folder)?;
            if let Some(index) = self.selected {
                next[index] = profile;
            } else {
                next.push(profile);
            }
        }
        self.owner
            .update(cx, |app, cx| {
                if app.navigation.repo() != Some(&self.repo)
                    || !Arc::ptr_eq(&app.project.session, &self.session)
                {
                    return Err(text::STALE_PROFILES.to_owned());
                }
                app.settings
                    .save_destinations(&self.repo, &self.profiles, next.clone())?;
                app.project.deploy_logins.retain_profiles(&self.repo, &next);
                cx.notify();
                Ok(())
            })
            .map_err(|_| text::STALE_PROFILES)??;
        self.profiles = next;
        self.select(None, window, cx);
        Ok(())
    }
    pub(super) fn submit(&mut self, remove: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.problem = self.apply(remove, w, cx).err();
        cx.notify();
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tabs = h_flex().flex_wrap().gap_2().child(
            choice_with_id(
                "new-profile",
                text::NEW_PROFILE,
                self.selected.is_none(),
                cx,
            )
            .on_click(cx.listener(|v, _, w, cx| v.select(None, w, cx))),
        );
        for (i, p) in self.profiles.iter().enumerate() {
            tabs = tabs.child(
                button(
                    ("profile", i),
                    p.name().to_owned(),
                    self.selected != Some(i),
                    cx,
                )
                .on_click(cx.listener(move |v, _, w, cx| v.select(Some(i), w, cx))),
            );
        }
        let mut transports = h_flex().flex_wrap().gap_2();
        for (mode, label) in [
            (Transport::Sftp, "SFTP"),
            (Transport::Ftps, "FTPS"),
            (Transport::PlainFtp, "FTP"),
        ] {
            transports = transports.child(
                choice_with_id(label, label, self.transport == mode, cx).on_click(cx.listener(
                    move |v, _, _, cx| {
                        v.choose_transport(mode, cx);
                    },
                )),
            );
        }
        let mut body = v_flex()
            .id("profile-editor")
            .max_h(window.viewport_size().height * 0.72)
            .overflow_y_scroll()
            .gap_2()
            .text_sm()
            .child(self.repo.display().to_string())
            .child(text::LOCAL_ONLY)
            .child(tabs)
            .child(transports);
        if self.transport == Transport::PlainFtp {
            body = body.child(text::FTP_WARNING).child(
                choice_with_id(
                    "allow-ftp",
                    if self.allow_ftp {
                        text::FTP_ACCEPTED
                    } else {
                        text::ACCEPT_FTP
                    },
                    self.allow_ftp,
                    cx,
                )
                .on_click(cx.listener(|v, _, _, cx| {
                    v.consent(cx);
                })),
            );
        }
        for (label, input) in text::PROFILE_FIELDS.iter().zip(&self.fields) {
            body = body.child(v_flex().flex_none().child(*label).child(Input::new(input)));
        }
        let mut row = h_flex().gap_2().justify_end();
        if self.selected.is_some() {
            row = row.child(
                button(
                    "remove-profile",
                    if self.removing {
                        text::CONFIRM_REMOVE
                    } else {
                        text::REMOVE_PROFILE
                    },
                    true,
                    cx,
                )
                .on_click(cx.listener(|v, _, w, cx| v.submit(true, w, cx))),
            );
        }
        let ready = self.transport != Transport::PlainFtp || self.allow_ftp;
        body.children(self.problem.clone()).child(
            row.child(
                primary_button("save-profile", text::SAVE_PROFILE, ready, cx)
                    .on_click(cx.listener(|v, _, w, cx| v.submit(false, w, cx))),
            ),
        )
    }
}
