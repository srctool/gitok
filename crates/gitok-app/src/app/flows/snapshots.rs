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
    git(
        a,
        &["restore", "--source=HEAD", "--staged", "--worktree", "file"],
    );
    fs::write(b.join("file"), "later\n").unwrap();
    flow.with_window(|_, cx| panel.update(cx, |p, cx| p.compare(0, cx)));
    ready(flow, &panel).await;
    let (first, second) =
        flow.with_window(|_, cx| (panel.read(cx).ready_row(a), panel.read(cx).ready_row(b)));
    flow.check(
        "snapshot compare distinguishes a clean target and a conflicting repository",
        first.is_some() && second.is_none(),
        format_args!("{first:?} {second:?}"),
    );
    if let Some(row) = first {
        for staged in [true, false] {
            flow.with_window(|_, cx| panel.update(cx, |p, cx| p.inspect(row, 0, staged, cx)));
            ready(flow, &panel).await;
            flow.check(
                "staging and working previews leave HEAD and files untouched",
                git(a, &["show", ":file"]) == "base"
                    && fs::read(a.join("file")).unwrap() == b"base\n",
                staged,
            );
        }
        flow.with_window(|w, cx| panel.update(cx, |p, cx| p.restore(row, w, cx)));
        flow.idle().await;
        let error = flow.error();
        flow.check(
            "restore applies only the selected repository and preserves newer work",
            git(a, &["show", ":file"]) == "staging"
                && fs::read(a.join("file")).unwrap() == b"work\n"
                && fs::read(b.join("file")).unwrap() == b"later\n"
                && fs::read(a.join(".env")).unwrap() == b"excluded",
            error,
        );
    } else {
        flow.with_window(|w, cx| w.close_dialog(cx));
    }
    let panel = flow.with(|app, w, cx| app.snapshots(w, cx).unwrap());
    ready(flow, &panel).await;
    let limits = gitok_core::snapshots::Limits { days: 7, mib: 16 };
    flow.with_window(|_, cx| {
        panel.update(cx, |p, cx| {
            p.editing = Some(limits);
            cx.notify();
        })
    });
    flow.draw();
    flow.with_window(|_, cx| panel.update(cx, |p, cx| p.apply(cx)));
    ready(flow, &panel).await;
    let saved = flow.with_window(|_, cx| panel.read(cx).limits);
    flow.check(
        "snapshot limits are reloaded from storage",
        saved == limits,
        format_args!("{saved:?}"),
    );
    for expected in [1, 0] {
        flow.with_window(|_, cx| panel.update(cx, |p, cx| p.remove(0, cx)));
        let result = ready(flow, &panel).await;
        flow.check(
            "only a confirmed deletion removes the saved snapshot",
            result == (expected, false) && fs::read(a.join("file")).unwrap() == b"work\n",
            format_args!("{result:?}"),
        );
    }
    flow.with_window(|w, cx| w.close_dialog(cx));
    flow.open_project(&repos.root).await;
}
