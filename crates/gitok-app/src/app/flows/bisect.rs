use super::*;
pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("bisect-test");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "base", "one");
    let base = head(&repo);
    save(&repo, "middle", "two");
    let middle = head(&repo);
    save(&repo, "tip", "three");
    let tip = head(&repo);
    flow.open_project(&repo).await;
    for verdict in [None, Some(true), Some(false)] {
        let commit = gitok_core::commit_by_oid(&repo, &tip).unwrap();
        let panel = flow.with(|app, w, cx| {
            app.show_page(Page::History, cx);
            app.open_details(commit, None, cx);
            app.bisect(&tip, w, cx).unwrap()
        });
        flow.with_window(|w, cx| panel.update(cx, |p, cx| p.sample(&base, w, cx)));
        for finished in [false, true] {
            if finished {
                if verdict.is_none() {
                    break;
                }
                flow.with_window(|w, cx| panel.update(cx, |p, cx| p.advance(verdict, w, cx)));
            }
            let start = Instant::now();
            let state = loop {
                if let Some(ready) = flow.with_window(|_, cx| panel.read(cx).ready()) {
                    break ready;
                }
                if start.elapsed() > PATIENCE {
                    check::fail("Bisect timed out");
                }
                flow.pause(PAUSE).await;
            };
            flow.draw();
            let expected = if finished && verdict == Some(true) {
                &tip
            } else {
                &middle
            };
            flow.check(
                "bisect identifies the candidate or first bad commit",
                state.1 == finished && &state.0 == expected,
                format!("{state:?}"),
            );
        }
        flow.with_window(|w, cx| w.close_dialog(cx));
        flow.idle().await;
        flow.check(
            "ending bisect preserves the original branch and commit",
            head(&repo) == tip && git(&repo, &["branch", "--show-current"]) == "main",
            format!("{verdict:?}"),
        );
    }
    flow.open_project(&repos.root).await;
}
