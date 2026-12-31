use super::super::workspace_pulls::{Destination, Panel};
use super::*;
use gitok_core::hosting::PullGroup;
use gpui_kit::Entity;

async fn ready(flow: &mut Flow<'_>, panel: &Entity<Panel>) {
    let start = Instant::now();
    while !flow.with_window(|_, cx| panel.read(cx).done()) {
        if start.elapsed() > PATIENCE {
            check::fail("Workspace pull requests timed out");
        }
        flow.pause(PAUSE).await;
    }
    flow.draw();
}

pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let paths = ["app", "api"].map(|name| repos.beside(name));
    for (path, name) in paths.iter().zip(["app", "api"]) {
        fs::create_dir(path).unwrap();
        git(path, &["init", "-qb", "main"]);
        save(path, "first", "text");
        git(
            path,
            &[
                "remote",
                "add",
                "origin",
                &format!("https://github.com/team/{name}.git"),
            ],
        );
    }
    let fake = PathBuf::from(env::var_os(FAKE_PROGRAMS).unwrap())
        .with_file_name(format!("guide-gh{}", env::consts::EXE_SUFFIX));
    let old = flow.with(|app, w, cx| {
        let old = app.settings.github_cli().map(Path::to_owned);
        app.settings.set_github_cli(Some(fake.clone())).unwrap();
        for path in &paths {
            let remote = gitok_core::remotes(path).unwrap().remove(0);
            app.settings.set_hosting_source(path, &remote).unwrap();
        }
        let saved = app
            .chooser
            .projects
            .save_workspace(None, "Pull tests", &paths)
            .unwrap();
        app.open_workspace(saved, w, cx);
        old
    });
    flow.idle().await;
    let panel = flow.with(|app, w, cx| app.workspace_pulls(w, cx).unwrap());
    ready(flow, &panel).await;
    let groups = flow.with_window(|_, cx| panel.read(cx).groups());
    let shared = PullGroup::Issue("team/common#42".into());
    flow.check(
        "two pull requests reference the same qualified issue",
        groups.get(&shared).is_some_and(|v| v.len() == 2),
        format_args!("{groups:?}"),
    );
    flow.with_window(|_, cx| panel.update(cx, |p, cx| p.more(0, cx)));
    ready(flow, &panel).await;
    let groups = flow.with_window(|_, cx| panel.read(cx).groups());
    flow.check(
        "pagination preserves separate issue scopes",
        groups.len() == 2 && groups.contains_key(&PullGroup::Issue("team/app#42".into())),
        format_args!("{groups:?}"),
    );
    flow.select(&paths[1]);
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.open(0, Destination::Actions(0), w, cx)));
    let opened =
        flow.with(|app, w, cx| app.navigation.repo() == Some(&paths[0]) && w.has_active_dialog(cx));
    flow.check(
        "Actions opens from the selected PR repository",
        opened,
        paths[0].display(),
    );
    flow.with_window(|w, cx| w.close_dialog(cx));
    let panel = flow.with(|app, w, cx| app.workspace_pulls(w, cx).unwrap());
    ready(flow, &panel).await;
    let switch = fake.with_file_name("switch-login");
    fs::write(&switch, b"").unwrap();
    flow.with_window(|_, cx| panel.update(cx, |p, cx| p.more(0, cx)));
    ready(flow, &panel).await;
    let cleared = flow.with_window(|_, cx| panel.read(cx).groups().is_empty());
    flow.check(
        "a change of GitHub account between pages removes all previous results",
        cleared,
        "stale results",
    );
    fs::remove_file(switch).unwrap();
    flow.with_window(|w, cx| w.close_dialog(cx));

    let panel = flow.with(|app, w, cx| app.workspace_pulls(w, cx).unwrap());
    ready(flow, &panel).await;
    let populated = flow.with_window(|_, cx| !panel.read(cx).groups().is_empty());
    git(
        &paths[0],
        &[
            "remote",
            "add",
            "second",
            "https://github.com/other/app.git",
        ],
    );
    let next = gitok_core::remotes(&paths[0])
        .unwrap()
        .into_iter()
        .find(|r| r.name == "second")
        .unwrap();
    flow.with(|app, _, cx| {
        app.settings.set_hosting_source(&paths[0], &next).unwrap();
        cx.notify();
    });
    flow.draw();
    let cleared = flow.with_window(|_, cx| panel.read(cx).groups().is_empty());
    flow.check(
        "a new GitHub source invalidates the loaded workspace PRs",
        populated && cleared,
        "stale source",
    );
    flow.with(|app, w, cx| {
        w.close_dialog(cx);
        app.settings.set_github_cli(old).unwrap();
    });
    flow.open_project(&repos.root).await;
}
