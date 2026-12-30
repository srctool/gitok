use super::*;

pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("console");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "file", "initial");
    let before = head(&repo);
    fs::write(repo.join("file"), "hidden-file-content\n").unwrap();
    let other = &repos.core_repo;
    fs::write(other.join("console-other"), "new").unwrap();
    flow.reload().await;
    flow.select(other);
    flow.stage(other).await;
    let other_before = flow.with(|app, _, _| app.activity.console_text(other));
    flow.open_project(&repo).await;
    flow.stage(&repo).await;
    hook(
        &repo,
        "pre-commit",
        r#"echo 'before-release token=secret-content' >&2
for i in $(seq 1 60); do [ -f .git/continue-hook ] && break; sleep 1; done
echo 'rejected-by-hook ghp_privatedata' >&2
exit 1"#,
    );
    flow.write(&repo, "hidden-draft");
    flow.with(|app, w, cx| app.commit(w, cx));
    flow.until("live pre-commit output", |app| {
        app.activity.console_text(&repo).contains("before-release")
    })
    .await;
    let panel = flow.with(|app, w, cx| app.show_console(w, cx).unwrap());
    flow.draw();
    let live = flow.with(|app, _, _| app.activity.console_text(&repo));
    flow.check(
        "console streams redacted output before the hook finishes",
        live.contains("Running")
            && live.contains("$ git commit")
            && live.contains("stderr")
            && !live.contains("secret-content"),
        "missing or unsafe live output",
    );
    fs::write(git_dir(&repo).join("continue-hook"), "ok").unwrap();
    flow.idle().await;
    flow.draw();
    let (done, report) = flow.with(|app, _, _| {
        (
            app.activity.console_text(&repo),
            app.activity.diagnostic_preview(),
        )
    });
    flow.check(
        "console groups failed commits and successful staging without exposing input",
        done.contains("rejected-by-hook")
            && done.contains("Failed")
            && done.contains("$ git add")
            && [
                "privatedata",
                "secret-content",
                "hidden-file-content",
                "hidden-draft",
            ]
            .iter()
            .all(|s| !done.contains(s))
            && head(&repo) == before,
        "wrong console output",
    );
    flow.check(
        "diagnostic exports exclude terminal text",
        report.contains("commit") && !report.contains("hook") && !report.contains("$ git"),
        "diagnostic fields",
    );
    for (query, count) in [
        ("commit", 1),
        ("$ GIT ADD", 1),
        ("Rejected-By-Hook", 1),
        ("privatedata", 0),
        ("  ", 2),
    ] {
        let found = flow.with_window(|w, cx| panel.update(cx, |p, cx| p.search(query, w, cx)));
        flow.draw();
        flow.check(
            "console filters actions, commands and redacted output while typing",
            found == count,
            format_args!("{query:?}: {found}"),
        );
    }
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.latest(w, cx)));
    flow.draw();
    let open = flow.with_window(|w, cx| w.has_active_dialog(cx));
    flow.check(
        "console opens the corresponding Activity entry",
        open,
        "no dialog",
    );
    flow.with_window(|w, cx| w.close_dialog(cx));
    let panel = flow.with(|app, w, cx| app.show_console(w, cx).unwrap());
    let refs = git(&repo, &["reflog", "--format=%H"]);
    let empty = flow.with_window(|w, cx| {
        panel.update(cx, |p, cx| {
            p.search("no match", w, cx);
            p.clear(w, cx);
            p.empty_query(cx)
        })
    });
    flow.draw();
    let clean = flow.with(|app, _, _| {
        app.activity.console_text(&repo).is_empty()
            && !other_before.is_empty()
            && app.activity.console_text(other) == other_before
            && app.activity.diagnostic_preview() == report
    });
    flow.check(
        "Clear removes hidden entries and the query, preserving Activity, reflog and other repos",
        empty && clean && git(&repo, &["reflog", "--format=%H"]) == refs,
        "scope or metadata changed",
    );
    flow.with_window(|w, cx| w.close_dialog(cx));
    hook(
        &repo,
        "pre-commit",
        r#"echo early-line >&2
for i in $(seq 1 60); do [ -f .git/resume-hook ] && break; sleep 1; done
echo later-line >&2
exit 1"#,
    );
    flow.write(&repo, "second");
    flow.with(|app, w, cx| app.commit(w, cx));
    flow.until("new command before Clear", |app| {
        app.activity.console_text(&repo).contains("early-line")
    })
    .await;
    let panel = flow.with(|app, w, cx| app.show_console(w, cx).unwrap());
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.clear(w, cx)));
    let empty = flow.with(|app, _, _| app.activity.console_text(&repo).is_empty());
    fs::write(git_dir(&repo).join("resume-hook"), "ok").unwrap();
    flow.idle().await;
    flow.draw();
    let output = flow.with(|app, _, _| app.activity.console_text(&repo));
    flow.check(
        "Clear keeps the hook running and shows only subsequent output",
        empty && output.contains("later-line") && !output.contains("early-line"),
        "stale or missing hook output",
    );
    flow.with_window(|w, cx| w.close_dialog(cx));
    flow.open_project(&repos.root).await;
}
