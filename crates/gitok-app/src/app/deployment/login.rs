use super::{Destination, Preview, button, choice_with_id, text};
use gitok_core::git_tools::deployment::Credentials;
use gpui_kit::{
    AppContext as _, Context, Entity, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, Window,
    component::{
        h_flex,
        input::{Input, InputContentType, InputState},
        v_flex,
    },
};
use std::path::{Path, PathBuf};

/// Owned by Project, never by persisted settings. Match all profile fields,
/// including the protocol, port and folder, even for profiles on the same host.
#[derive(Default)]
pub(in crate::app) struct Logins(Vec<(PathBuf, Destination, Credentials)>);

impl Logins {
    pub(in crate::app) fn get(&self, repo: &Path, dest: &Destination) -> Option<&Credentials> {
        self.0
            .iter()
            .find(|(path, target, _)| path == repo && target == dest)
            .map(|(_, _, creds)| creds)
    }
    pub(in crate::app) fn forget(&mut self, repo: &Path, dest: &Destination) {
        self.0
            .retain(|(path, target, _)| path != repo || target != dest);
    }
    pub(in crate::app) fn remember(&mut self, repo: &Path, dest: &Destination, creds: Credentials) {
        self.forget(repo, dest);
        self.0.push((repo.to_owned(), dest.clone(), creds));
    }
    pub(in crate::app) fn clear_repo(&mut self, repo: &Path) {
        self.0.retain(|(path, _, _)| !path.starts_with(repo));
    }
    pub(in crate::app) fn retain_profiles(&mut self, repo: &Path, profiles: &[Destination]) {
        self.0
            .retain(|(path, target, _)| path != repo || profiles.contains(target));
    }
}

#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub(super) enum Mode {
    #[default]
    Once,
    Remember,
    Netrc,
}

#[derive(Default)]
pub(super) struct Login {
    pub(super) mode: Mode,
    inputs: Option<[Entity<InputState>; 2]>,
    pub(super) error: Option<String>,
}

impl Preview {
    pub(super) fn remembered(&self, cx: &Context<Self>) -> Option<Credentials> {
        self.owner
            .read_with(cx, |app, _| {
                app.project
                    .deploy_logins
                    .get(&self.repo, &self.profiles[self.selected])
                    .cloned()
            })
            .ok()
            .flatten()
    }

    fn select_login(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if mode == Mode::Netrc {
            self.login.inputs = None;
        }
        self.login.mode = mode;
        self.login.error = None;
        cx.notify();
    }

    pub(in crate::app) fn forget_login(&mut self, cx: &mut Context<Self>) {
        if !self.valid(cx) || self.sending {
            return;
        }
        let _ = self.owner.update(cx, |app, cx| {
            app.project
                .deploy_logins
                .forget(&self.repo, &self.profiles[self.selected]);
            cx.notify();
        });
        self.login = Login::default();
        cx.notify();
    }

    pub(super) fn login_for_send(&self, cx: &Context<Self>) -> Result<(Credentials, bool), String> {
        if let Some(login) = self.remembered(cx) {
            return Ok((login, false));
        }
        if self.login.mode == Mode::Netrc {
            let file = std::env::home_dir()
                .map(|home| home.join(".netrc"))
                .filter(|p| p.is_file())
                .ok_or(text::MISSING_NETRC)?;
            return Ok((Credentials::netrc(file), false));
        }
        let [username, password] = self.login.inputs.as_ref().ok_or(text::LOGIN_USERNAME)?;
        let login = Credentials::password(&username.read(cx).value(), &password.read(cx).value())
            .map_err(|e| e.to_string())?;
        Ok((login, self.login.mode == Mode::Remember))
    }

    #[cfg(not(feature = "production"))]
    pub(in crate::app) fn check_login_options(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.login.mode != Mode::Once || self.login_for_send(cx).is_ok() {
            return false;
        }
        let Some([user, pass]) = &self.login.inputs else {
            return false;
        };
        user.update(cx, |v, cx| v.set_value("preview", w, cx));
        pass.update(cx, |v, cx| v.set_value("fixture", w, cx));
        let once = matches!(self.login_for_send(cx), Ok((_, false)));
        self.select_login(Mode::Remember, cx);
        let remember = matches!(self.login_for_send(cx), Ok((_, true)));
        self.select_login(Mode::Netrc, cx);
        let cleared = self.login.inputs.is_none();
        self.select_login(Mode::Once, cx);
        once && remember && cleared
    }

    pub(super) fn render_login(&mut self, w: &mut Window, cx: &mut Context<Self>) -> gpui_kit::Div {
        let mut body = v_flex().gap_2();
        if self.remembered(cx).is_some() {
            return body.child(text::SESSION_LOGIN).child(
                button("forget-login", text::FORGET_LOGIN, true, cx)
                    .on_click(cx.listener(|v, _, _, cx| v.forget_login(cx))),
            );
        }
        let mut choices = h_flex().gap_2().flex_wrap();
        for (mode, label) in [
            (Mode::Once, text::LOGIN_ONCE),
            (Mode::Remember, text::LOGIN_SESSION),
            (Mode::Netrc, text::LOGIN_NETRC),
        ] {
            choices = choices.child(
                choice_with_id(label, label, self.login.mode == mode, cx)
                    .on_click(cx.listener(move |v, _, _, cx| v.select_login(mode, cx))),
            );
        }
        body = body.child(choices);
        if self.login.mode == Mode::Netrc {
            body = body.child(text::NETRC_HINT);
        } else {
            let [username, password] = self.login.inputs.get_or_insert_with(|| {
                [
                    cx.new(|cx| InputState::new(w, cx).placeholder(text::LOGIN_USERNAME)),
                    cx.new(|cx| {
                        InputState::new(w, cx)
                            .masked(true)
                            .placeholder(text::LOGIN_PASSWORD)
                    }),
                ]
            });
            body = body
                .child(if self.login.mode == Mode::Remember {
                    text::SESSION_HINT
                } else {
                    text::ONCE_HINT
                })
                .child(Input::new(username))
                .child(Input::new(password).content_type(InputContentType::Password));
        }
        body.children(self.login.error.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gitok_core::git_tools::deployment::Transport;

    #[test]
    fn logins_are_scoped_to_a_project_repo_and_exact_profile() {
        let root = Path::new("repo");
        let child = root.join("sub");
        let profile = |name: &str, folder: &str, protocol| {
            Destination::new(name, protocol, "example.org", None, folder).unwrap()
        };
        let stage = profile("Staging", "/stage", Transport::Sftp);
        let prod = profile("Prod", "/prod", Transport::Sftp);
        let login = Credentials::password("viewer", "fixture").unwrap();
        let mut cache = Logins::default();
        assert!(matches!(Login::default().mode, Mode::Once));
        cache.remember(root, &stage, login.clone());
        assert!(cache.get(root, &stage).is_some());
        assert!(cache.get(&child, &stage).is_none());
        assert!(cache.get(root, &prod).is_none());
        assert!(
            cache
                .get(root, &profile("Staging", "/stage", Transport::PlainFtp))
                .is_none()
        );
        assert!(
            cache
                .get(root, &profile("Staging", "/different", Transport::Sftp))
                .is_none()
        );
        cache.remember(root, &prod, login.clone());
        cache.retain_profiles(root, std::slice::from_ref(&prod));
        assert!(cache.get(root, &stage).is_none());
        assert!(cache.get(root, &prod).is_some());
        cache.forget(root, &prod);
        assert!(cache.get(root, &prod).is_none());
        cache.remember(&child, &stage, login);
        cache.clear_repo(root);
        assert!(cache.get(&child, &stage).is_none());
    }
}
