use super::*;
pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let file = repos.beside("changes.patch");
    for (name, export, conflict) in [
        ("source", true, false),
        ("conflict", false, true),
        ("clean", false, false),
    ] {
        let repo = repos.beside(name);
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-qb", "main"]);
        save(&repo, "example", if conflict { "other" } else { "base" });
        if export {
            fs::write(repo.join("example"), "edited").unwrap();
            fs::write(repo.join("ignored"), "unselected").unwrap();
        }
        flow.open_project(&repo).await;
        let index = git(&repo, &["write-tree"]);
        let before = fs::read(repo.join("example")).unwrap();
        let panel = flow.with(|app, w, cx| app.patch(w, cx).unwrap());
        flow.draw();
        flow.with_window(|_, cx| {
            panel.update(cx, |p, cx| {
                if export {
                    p.toggle(0, cx);
                }
                p.preview((!export).then(|| file.clone()), cx);
            })
        });
        let start = Instant::now();
        let ready = loop {
            if let Some(result) = flow.with_window(|_, cx| panel.read(cx).sample(&file)) {
                break result;
            }
            if start.elapsed() > PATIENCE {
                check::fail("Patch preview timed out");
            }
            flow.pause(PAUSE).await;
        };
        flow.draw();
        flow.check(
            "preview checks conflicts without editing the worktree or index",
            ready != conflict
                && fs::read(repo.join("example")).unwrap() == before
                && git(&repo, &["write-tree"]) == index,
            name,
        );
        if !export {
            flow.with_window(|w, cx| panel.update(cx, |p, cx| p.apply(w, cx)));
            flow.idle().await;
            let expected = if conflict { "other" } else { "edited" };
            let error = flow.error();
            flow.check(
                "only an applicable patch updates selected files and stays unstaged",
                fs::read_to_string(repo.join("example")).unwrap() == expected
                    && !repo.join("ignored").exists()
                    && git(&repo, &["write-tree"]) == index,
                error,
            );
        }
        if export || conflict {
            flow.with_window(|w, cx| w.close_dialog(cx));
        }
        flow.idle().await;
    }
    flow.open_project(&repos.root).await;
}
