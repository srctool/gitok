use super::*;
pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let file = repos.beside("transfer.bundle");
    let incremental = repos.beside("incremental.bundle");
    let source = repos.beside("bundle-source");
    let target = repos.beside("bundle-target");
    for repo in [&source, &target] {
        fs::create_dir(repo).unwrap();
        git(repo, &["init", "-qb", "main"]);
    }
    save(&source, "first", "source");
    save(&source, "second", "next");
    save(&target, "local", "private");
    let original = head(&target);
    let tip = head(&source);
    let dest = format!("refs/heads/imported/main-{}", &tip[..12]);
    git(
        &source,
        &[
            "bundle",
            "create",
            incremental.to_str().unwrap(),
            "main",
            "^HEAD~1",
        ],
    );
    for repo in [&source, &target] {
        flow.open_project(repo).await;
        let panel = flow.with(|app, w, cx| app.bundle(w, cx).unwrap());
        let wait = async |flow: &mut Flow<'_>| {
            let start = Instant::now();
            loop {
                if let Some(ready) = flow.with_window(|_, cx| panel.read(cx).ready()) {
                    if !ready {
                        check::fail("Bundle operation failed");
                    }
                    break;
                }
                if start.elapsed() > PATIENCE {
                    check::fail("Bundle inspection timed out");
                }
                flow.pause(PAUSE).await;
            }
            flow.draw();
        };
        wait(flow).await;
        if repo == &source {
            flow.with_window(|_, cx| {
                panel.update(cx, |p, cx| {
                    p.select(0, cx);
                    p.save(file.clone(), cx);
                })
            });
            wait(flow).await;
            flow.check(
                "export includes only the selected branch",
                git(&source, &["bundle", "list-heads", file.to_str().unwrap()])
                    == format!("{tip} refs/heads/main"),
                head(repo),
            );
            flow.with_window(|w, cx| w.close_dialog(cx));
        } else {
            for path in [&incremental, &file] {
                flow.with_window(|_, cx| panel.update(cx, |p, cx| p.load(Some(path.clone()), cx)));
                wait(flow).await;
                flow.with_window(|_, cx| panel.update(cx, |p, cx| p.select(0, cx)));
                flow.draw();
                flow.check(
                    "review has not imported a branch",
                    !git(repo, &["show-ref"]).contains(&dest),
                    path.display(),
                );
                flow.with_window(|w, cx| panel.update(cx, |p, cx| p.submit(w, cx)));
                flow.idle().await;
                let received = git(repo, &["show-ref"]).contains(&format!("{tip} {dest}"));
                flow.check("missing prerequisites prevent import and a full bundle creates a separate branch",received==(path==&file)&&head(repo)==original,path.display());
            }
        }
    }
    flow.open_project(&repos.root).await;
}
