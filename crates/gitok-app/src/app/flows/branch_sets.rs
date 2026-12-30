use super::*;

pub(super) async fn activate(flow: &mut Flow<'_>, repos: &Repos, a: &Path, b: &Path) {
    git(b, &["switch", "main"]);
    flow.reload().await;
    let view = flow.with(|app, w, cx| app.workspace_branch(w, cx).unwrap());
    flow.with_window(|w, cx| view.update(cx, |v, cx| v.save_task(w, cx)));
    flow.draw();
    flow.with_window(|w, cx| w.close_dialog(cx));
    let dialog = flow.with(|app, w, cx| app.sessions(w, cx).unwrap());
    dialog
        .update_in(flow.cx, |v, w, cx| {
            v.name
                .update(cx, |input, cx| input.set_value("Login session", w, cx));
            v.edit(super::super::sessions::Edit::New, cx);
        })
        .unwrap();
    flow.with_window(|w, cx| w.close_dialog(cx));
    flow.open_project(&repos.root).await;
    git(a, &["switch", "main"]);
    git(b, &["switch", "topic"]);
    git(b, &["branch", "-d", "main"]);
    let dialog = flow.with(|app, w, cx| app.sessions(w, cx).unwrap());
    dialog
        .update_in(flow.cx, |v, w, cx| v.restore(0, false, w, cx))
        .unwrap();
    flow.idle().await;
    let head = |repo: &Path| git(repo, &["branch", "--show-current"]);
    flow.check(
        "restoring a session never activates a saved task",
        head(a) == "main" && head(b) == "topic",
        head(a),
    );
    let view = flow.with(|app, w, cx| app.workspace_branch(w, cx).unwrap());
    for retry in [false, true] {
        if retry {
            git(b, &["branch", "main"]);
            flow.with_window(|_, cx| view.update(cx, |v, cx| v.review(cx)));
        } else {
            flow.with_window(|_, cx| view.update(cx, |v, cx| v.review_set("Login", cx)));
        }
        let start = Instant::now();
        while flow.with_window(|_, cx| view.read(cx).ready_count()) == 0
            && start.elapsed() < PATIENCE
        {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        let (ready, blocked) =
            flow.with_window(|_, cx| (view.read(cx).ready_count(), view.read(cx).blocked(b)));
        flow.check(
            "review flags a missing target and retries only that repository",
            ready == 1
                && blocked != retry
                && head(a) == if retry { "topic" } else { "main" }
                && head(b) == "topic",
            format_args!("ready={ready}, blocked={blocked}"),
        );
        flow.with_window(|w, cx| view.update(cx, |v, cx| v.submit(w, cx)));
        flow.idle().await;
        flow.check(
            "activation uses per-repository branches and keeps local edits",
            head(a) == "topic"
                && head(b) == if retry { "main" } else { "topic" }
                && fs::read(b.join("a.txt")).unwrap() == b"local",
            head(b),
        );
    }
    flow.with_window(|w, cx| w.close_dialog(cx));

    let saved = flow.with(|app, _, _| app.project.saved.clone().unwrap());
    flow.open_project(&repos.root).await;
    let moved = repos.beside("branch-relocated");
    fs::rename(b, &moved).unwrap();
    git(&moved, &["switch", "topic"]);
    // A different repository now occupies the old location.
    fs::create_dir(b).unwrap();
    git(b, &["init", "-qb", "topic"]);
    save(b, "a.txt", "unrelated");
    git(b, &["branch", "main"]);
    flow.with(|app, w, cx| {
        let saved = app
            .chooser
            .projects
            .save_workspace(Some(&saved), &saved.name, &[a.to_owned(), moved.clone()])
            .unwrap();
        app.open_workspace(saved, w, cx);
    });
    flow.idle().await;
    let view = flow.with(|app, w, cx| app.workspace_branch(w, cx).unwrap());
    flow.with_window(|_, cx| view.update(cx, |v, cx| v.review_set("Login", cx)));
    let start = Instant::now();
    while flow.with_window(|_, cx| view.read(cx).ready_count()) == 0 && start.elapsed() < PATIENCE {
        flow.pause(PAUSE).await;
    }
    let blocked =
        flow.with_window(|_, cx| view.read(cx).blocked(b) && view.read(cx).ready_count() == 1);
    flow.with_window(|w, cx| view.update(cx, |v, cx| v.submit(w, cx)));
    flow.idle().await;
    flow.check("activation never guesses a moved repository or switches its replacement outside the workspace",
        blocked && head(b) == "topic" && head(&moved) == "topic", blocked);
    flow.with_window(|w, cx| w.close_dialog(cx));
}
