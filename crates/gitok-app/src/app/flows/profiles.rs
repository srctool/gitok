use super::super::profiles::{Choice, Panel};
use super::*;
use gpui_kit::Entity;

async fn save_review(flow: &mut Flow<'_>, panel: &Entity<Panel>) {
    flow.draw();
    flow.with_window(|_, cx| panel.update(cx, |p, cx| p.save(cx)));
    let start = Instant::now();
    while !flow.with_window(|_, cx| panel.read(cx).done()) {
        if start.elapsed() > PATIENCE {
            check::fail("Profile save timed out");
        }
        flow.pause(PAUSE).await;
    }
    flow.draw();
}

pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let a = &repos.root;
    let b = &repos.auth;
    let scope = flow.with(|app, _, _| app.settings_scope().unwrap());
    let original = git(b, &["config", "--local", "--list"]);
    let active = gitok_core::effective_identity(a).unwrap();
    flow.with(|app, _, _| {
        app.settings
            .set_expected_identity(
                scope.clone(),
                Some("Workspace <example@example.invalid>".into()),
            )
            .unwrap()
    });
    let panel = flow.with(|app, w, cx| app.profiles(w, cx).unwrap());
    flow.with_window(|w, cx| {
        panel.update(cx, |p, cx| {
            p.select(0, w, cx);
            p.sample("Work", w, cx);
            p.review(Choice::Create, cx);
        })
    });
    let before = flow.with(|app, _, _| {
        app.settings.profiles().active(a).is_none()
            && app.identity_difference(a, Some(&active)).is_some()
    });
    flow.check(
        "profile review leaves the original workspace expectation in place",
        before,
        a.display(),
    );
    save_review(flow, &panel).await;
    let applied = flow.with(|app, _, _| {
        app.identity_difference(a, Some(&active)).is_none()
            && app.identity_difference(b, Some(&active)).is_some()
    });
    flow.check(
        "profile overrides the workspace only for its repository",
        applied,
        a.display(),
    );
    let index = flow.with(|app, _, _| {
        app.project
            .workspace()
            .unwrap()
            .repos
            .iter()
            .position(|r| r.path == *b)
            .unwrap()
    });
    flow.with_window(|w, cx| {
        panel.update(cx, |p, cx| {
            p.select(index, w, cx);
            p.review(Choice::Use("Work".into()), cx);
        })
    });
    git(b, &["config", "user.email", "changed@example.invalid"]);
    save_review(flow, &panel).await;
    let refused = flow.with(|app, _, _| app.settings.profiles().active(b).is_none());
    flow.check(
        "an identity change after review blocks profile assignment",
        refused,
        b.display(),
    );
    git(b, &["config", "--unset", "user.email"]);
    flow.with_window(|w, cx| w.close_dialog(cx));
    let panel = flow.with(|app, w, cx| app.profiles(w, cx).unwrap());
    flow.with_window(|w, cx| {
        panel.update(cx, |p, cx| {
            p.select(0, w, cx);
            p.review(Choice::Default, cx);
        })
    });
    save_review(flow, &panel).await;
    let restored = flow.with(|app, _, _| {
        app.identity_difference(a, Some(&active)).is_some()
            && app.settings.profiles().active(a).is_none()
    });
    flow.check(
        "removing the override restores workspace checks and preserves Git config",
        restored && git(b, &["config", "--local", "--list"]) == original,
        b.display(),
    );
    flow.with(|app, w, cx| {
        w.close_dialog(cx);
        app.settings.set_expected_identity(scope, None).unwrap();
    });
    identity_warning(flow, repos).await;
}
