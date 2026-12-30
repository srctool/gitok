use super::*;

pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("ignore-file");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "local.txt", "base");
    fs::write(repo.join("local.txt"), "local edit").unwrap();
    flow.open_project(&repo).await;
    let dialog = flow.with(|app, w, cx| app.ignore_file(Path::new("local.txt"), w, cx).unwrap());
    let start = Instant::now();
    while flow.with_window(|_, cx| dialog.read(cx).reviewed().is_none())
        && start.elapsed() < PATIENCE
    {
        flow.pause(PAUSE).await;
    }
    flow.draw();
    let ready = flow.with_window(|_, cx| {
        dialog.read(cx).reviewed().is_some_and(|r| {
            r.as_ref().is_ok_and(|p| {
                p.action() == gitok_core::IgnoreAction::StopTracking && p.pattern() == "/local.txt"
            })
        })
    });
    flow.check(
        "Ignore previews a tracked path before writing any rule",
        ready
            && !repo.join(".gitignore").exists()
            && git(&repo, &["ls-files", "local.txt"]) == "local.txt",
        ready,
    );
    if !ready {
        return;
    }
    flow.with_window(|w, cx| dialog.update(cx, |v, cx| v.submit(w, cx)));
    flow.idle().await;
    let error = flow.error();
    let done = repo.join(".gitignore").exists()
        && git(&repo, &["diff", "--cached", "--name-status"]) == "D\tlocal.txt"
        && fs::read(repo.join("local.txt")).unwrap() == b"local edit";
    flow.check(
        "Stop Tracking writes the team rule and stages only the selected deletion",
        done,
        error,
    );
    if !done {
        return;
    }
    git(&repo, &["add", ".gitignore"]);
    git(&repo, &["commit", "-qm", "Ignore local.txt"]);
    fs::write(repo.join("local.txt"), "later edit").unwrap();
    flow.reload().await;
    let blocked = flow.with(|app, _, cx| {
        app.new_auto_commit(&repo, None, cx)
            .is_some_and(|action| app.refusal_of(&repo, &action).is_some())
    });
    let clean = flow.status(&repo).change_count() == 0;
    flow.check(
        "ignored edits disappear from Changes and Auto Commit",
        clean && blocked,
        blocked,
    );
    flow.open_project(&repos.root).await;
}
