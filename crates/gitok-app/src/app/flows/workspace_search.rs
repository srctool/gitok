use super::super::workspace_search::Panel;
use super::*;
use gpui_kit::Entity;

async fn find(
    flow: &mut Flow<'_>,
    panel: &Entity<Panel>,
    query: &str,
) -> Vec<(PathBuf, Option<usize>)> {
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.sample(query, w, cx)));
    flow.with_window(|_, cx| panel.update(cx, |p, cx| p.search(cx)));
    let start = Instant::now();
    loop {
        if let Some(value) = flow.with_window(|_, cx| panel.read(cx).results()) {
            flow.draw();
            return value;
        }
        if start.elapsed() > PATIENCE {
            check::fail("Workspace history search timed out");
        }
        flow.pause(PAUSE).await;
    }
}

pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let paths = ["search-one", "search-two", "search-empty"].map(|name| repos.beside(name));
    for path in &paths {
        fs::create_dir(path).unwrap();
        git(path, &["init", "-qb", "main"]);
    }
    let [a, b, _] = &paths;
    save(a, "first", "alpha");
    save(b, "target", "needle");
    git(b, &["commit", "--amend", "-qm", "Edit target for #57"]);
    for (path, date) in [
        (a, "2024-04-10T10:12:00+00:00"),
        (b, "2024-04-14T10:12:00+00:00"),
    ] {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(path)
                .args(["commit", "-q", "--amend", "--no-edit"])
                .env("GIT_COMMITTER_DATE", date)
                .status()
                .unwrap()
                .success()
        );
    }
    flow.with(|app, w, cx| {
        let saved = app
            .chooser
            .projects
            .save_workspace(None, "Search tests", &paths)
            .unwrap();
        app.open_workspace(saved, w, cx);
    });
    flow.idle().await;
    flow.select(a);
    let panel = flow.with(|app, w, cx| app.workspace_search(w, cx).unwrap());
    let result = find(flow, &panel, "Edit").await;
    flow.check(
        "message matches are grouped even with a failed repository",
        result.iter().map(|r| r.1).eq([Some(1), Some(1), None]),
        format_args!("{result:?}"),
    );
    flow.with_window(|_, cx| {
        panel.update(cx, |p, cx| {
            p.select(None, false, cx);
            p.select(Some(1), true, cx);
        })
    });
    let result = find(flow, &panel, "#57").await;
    flow.check(
        "issue search only reads the selected repository",
        result == [(b.clone(), Some(1))],
        format_args!("{result:?}"),
    );
    let result = find(flow, &panel, "-Sneedle").await;
    flow.check(
        "code search returns the matching commit",
        result == [(b.clone(), Some(1))],
        format_args!("{result:?}"),
    );
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.open(1, 0, w, cx)));
    flow.until("workspace search diff", |app| {
        app.navigation.tab().file.is_some()
    })
    .await;
    let opened = flow.with(|app, _, _| {
        app.navigation.repo() == Some(b)
            && app
                .navigation
                .tab()
                .file
                .as_ref()
                .is_some_and(|f| f.change.path == Path::new("target"))
    });
    flow.check(
        "workspace search opens the matching diff in its repository",
        opened,
        b.display(),
    );
    let panel = flow.with(|app, w, cx| app.workspace_timeline(w, cx).unwrap());
    find(flow, &panel, "").await;
    let order = flow.with_window(|_, cx| panel.read(cx).timeline());
    flow.check(
        "timeline orders commits by committer time across repositories",
        order == [(1, 0), (0, 0)],
        format_args!("{order:?}"),
    );
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.through("2024-04-12", w, cx)));
    find(flow, &panel, "2024-04-09").await;
    let period = flow.with_window(|_, cx| panel.read(cx).timeline());
    flow.check(
        "timeline includes only commits in the selected local date range",
        period == [(0, 0)],
        format_args!("{period:?}"),
    );
    flow.with_window(|w, cx| {
        panel.update(cx, |p, cx| {
            p.select(Some(1), false, cx);
            p.through("", w, cx);
        })
    });
    find(flow, &panel, "").await;
    let selected = flow.with_window(|_, cx| panel.read(cx).timeline());
    flow.check(
        "timeline repository filter excludes the other repository",
        selected == [(0, 0)],
        format_args!("{selected:?}"),
    );
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.open(0, 0, w, cx)));
    let oid = head(a);
    flow.until("source commit details", |app| {
        app.navigation.repo() == Some(a)
            && app
                .navigation
                .tab()
                .commit
                .as_ref()
                .is_some_and(|c| c.commit.oid == oid && c.details.is_some())
    })
    .await;
    let opened = flow.with(|app, _, _| {
        app.navigation
            .tab()
            .commit
            .as_ref()
            .unwrap()
            .details
            .as_ref()
            .unwrap()
            .is_ok()
    });
    flow.check(
        "timeline opens commit details in the source repository",
        opened,
        oid,
    );
    flow.open_project(&repos.root).await;
}
