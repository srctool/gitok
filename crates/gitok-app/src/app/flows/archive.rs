use super::*;

pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("zip-history");
    let zip = repos.beside("source.zip");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "first", "base");
    let revision = head(&repo);
    save(&repo, "later", "second");
    let tip = head(&repo);
    fs::write(repo.join("first"), "local").unwrap();
    flow.open_project(&repo).await;
    let commit = gitok_core::commit_by_oid(&repo, &revision).unwrap();
    let panel = flow.with(|app, w, cx| {
        app.show_page(Page::History, cx);
        app.open_details(commit, None, cx);
        app.archive(&revision, w, cx).unwrap()
    });
    for stage in 0..3 {
        if stage > 0 {
            flow.with_window(|_, cx| panel.update(cx, |p, cx| p.save(zip.clone(), cx)));
        }
        let start = Instant::now();
        let ok = loop {
            if let Some(ok) = flow.with_window(|_, cx| panel.read(cx).ready()) {
                break ok;
            }
            if start.elapsed() > PATIENCE {
                check::fail("ZIP review timed out");
            }
            flow.pause(PAUSE).await;
        };
        flow.draw();
        if stage == 0 {
            flow.check(
                "ZIP preview leaves the destination empty",
                ok && !zip.exists(),
                ok,
            );
        } else {
            let bytes = fs::read(&zip).unwrap();
            flow.check(
                "export uses the reviewed commit and refuses to overwrite an existing ZIP",
                ok == (stage == 1)
                    && bytes.ends_with(revision.as_bytes())
                    && !String::from_utf8_lossy(&bytes).contains("later")
                    && head(&repo) == tip
                    && fs::read(repo.join("first")).unwrap() == b"local",
                stage,
            );
        }
    }
    flow.with_window(|w, cx| w.close_dialog(cx));
    flow.open_project(&repos.root).await;
}
