use super::super::snapshots::Panel;
use super::*;
use gpui_kit::Entity;

async fn ready(flow: &mut Flow<'_>, panel: &Entity<Panel>) -> (usize, bool) {
    let start = Instant::now();
    loop {
        if let Some(value) = flow.with_window(|_, cx| panel.read(cx).state()) {
            flow.draw();
            return value;
        }
        if start.elapsed() > PATIENCE {
            check::fail("Workspace snapshot review timed out");
        }
        flow.pause(PAUSE).await;
    }
}

pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let paths = ["snapshot-one", "snapshot-two"].map(|name| repos.beside(name));
    for repo in &paths {
        fs::create_dir(repo).unwrap();
        git(repo, &["init", "-qb", "main"]);
        save(repo, "file", "base\n");
        fs::write(repo.join("file"), "staging\n").unwrap();
        git(repo, &["add", "file"]);
        fs::write(repo.join("file"), "work\n").unwrap();
    }
    let [a, b] = &paths;
    fs::write(a.join(".env"), "excluded").unwrap();
    flow.with(|app, w, cx| {
        let saved = app
            .chooser
            .projects
            .save_workspace(None, "Snapshot tests", &paths)
            .unwrap();
        app.open_workspace(saved, w, cx);
    });
    flow.idle().await;
    let panel = flow.with(|app, w, cx| app.snapshots(w, cx).unwrap());
    ready(flow, &panel).await;
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.sample(w, cx)));
    let result = ready(flow, &panel).await;
    flow.check(
        "snapshot review precedes save",
        result == (0, true),
        format_args!("{result:?}"),
    );
    fs::write(b.join("file"), "newer\n").unwrap();
    flow.with_window(|_, cx| panel.update(cx, |p, cx| p.load(true, cx)));
    let result = ready(flow, &panel).await;
    flow.check(
        "changed workspace cancels stale snapshot",
        result == (0, false),
        format_args!("{result:?}"),
    );
    flow.with_window(|_, cx| panel.update(cx, |p, cx| p.review(cx)));
    ready(flow, &panel).await;
    flow.with_window(|_, cx| panel.update(cx, |p, cx| p.load(true, cx)));
    let result = ready(flow, &panel).await;
    flow.check(
        "snapshot saves two repositories without changing the index",
        result == (1, false) && git(b, &["show", ":file"]) == "staging",
        format_args!("{result:?}"),
    );
    flow.with_window(|w, cx| w.close_dialog(cx));
    let panel = flow.with(|app, w, cx| app.snapshots(w, cx).unwrap());
    let result = ready(flow, &panel).await;
    flow.check(
        "named snapshot is listed after reopening",
        result == (1, false),
        format_args!("{result:?}"),
    );
    flow.with_window(|w, cx| w.close_dialog(cx));
    flow.open_project(&repos.root).await;
}
