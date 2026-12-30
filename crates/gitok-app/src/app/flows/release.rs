use super::*;

pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("release-test");
    let remote = repos.beside("release-remote");
    for path in [&repo, &remote] {
        fs::create_dir(path).unwrap();
    }
    git(&repo, &["init", "-qb", "main"]);
    git(&remote, &["init", "--bare", "-q"]);
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    save(&repo, "base", "one");
    git(&repo, &["tag", "v1"]);
    save(&repo, "feature", "two");
    let oid = head(&repo);
    save(&repo, "later", "three");
    let tip = head(&repo);
    flow.open_project(&repo).await;
    for publish in [false, true] {
        let commit = gitok_core::commit_by_oid(&repo, &oid).unwrap();
        let panel = flow.with(|app, w, cx| {
            app.show_page(Page::History, cx);
            app.open_details(commit, None, cx);
            app.release(&oid, w, cx).unwrap()
        });
        flow.with_window(|w, cx| panel.update(cx, |p, cx| p.sample(w, cx)));
        let start = Instant::now();
        let draft = loop {
            if let Some(ready) = flow.with_window(|_, cx| panel.read(cx).ready(cx)) {
                break ready;
            }
            if start.elapsed() > PATIENCE {
                check::fail("Tag review timed out");
            }
            flow.pause(PAUSE).await;
        };
        flow.draw();
        flow.check(
            "release draft includes the selected range and review never publishes",
            draft && git(&remote, &["tag"]).is_empty(),
            publish,
        );
        if publish {
            flow.with_window(|_, cx| panel.update(cx, |p, cx| p.choose(0, cx)));
            flow.draw();
            flow.check(
                "selecting the destination only previews tag publication",
                git(&remote, &["tag"]).is_empty(),
                "unexpected push",
            );
        }
        flow.with_window(|w, cx| panel.update(cx, |p, cx| p.submit(w, cx)));
        flow.idle().await;
        let error = flow.error();
        flow.check(
            "local creation and publication are separate actions on the selected commit",
            git(&repo, &["tag", "--points-at", &oid]) == "v2"
                && head(&repo) == tip
                && git(&remote, &["tag"]) == if publish { "v2" } else { "" },
            error,
        );
    }
    flow.open_project(&repos.root).await;
}
