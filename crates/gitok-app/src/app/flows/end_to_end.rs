//! Satu rangkaian interaksi dari membuka repo hingga memulihkan Sync.
use super::{
    CHANGE_ROW, COMMIT_BUTTON, Flow, PAUSE, Page, Repos, STAGE_FILE, SWITCH_LOCAL, SYNC, git, head,
    save, shortcuts, subject, write_hook,
};
use std::{fs, time::Duration};

pub(super) async fn run(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("e2e");
    let remote = repos.beside("e2e.git");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    git(&repo, &["init", "--bare", "-qb", "main", "../e2e.git"]);
    save(&repo, "measure.txt", "start\nend\n");
    git(&repo, &["branch", "topic"]);
    git(&repo, &["remote", "add", "origin", "../e2e.git"]);
    git(&repo, &["push", "-qu", "origin", "main"]);
    let base = head(&remote);
    let file = repo.join("measure.txt");
    let edited = "start\nfirst\nsecond\nthird\nend\n";
    fs::write(&file, edited).unwrap();

    flow.drop_on_window(&file);
    flow.until("dropped e2e repository", |app| {
        app.navigation.repo() == Some(&repo) && app.selected_repo().is_some()
    })
    .await;
    flow.idle().await;
    let status = flow.status(&repo);
    flow.check(
        "E2E opens the dropped file's repository on main",
        status.unstaged.len() == 1
            && status.staged.is_empty()
            && status.branch.upstream.as_deref() == Some("origin/main"),
        format_args!("branch {:?}", status.branch),
    );

    flow.click_control(CHANGE_ROW);
    flow.until("one hunk in measure.txt", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| f.parts.len() == 1)
    })
    .await;
    flow.click_lines().await;
    flow.pause(Duration::from_millis(350)).await;
    flow.stage_first_and_third();
    flow.pause(PAUSE).await;
    flow.idle().await;
    flow.wait_for_lines_to_close().await;
    let partial = "start\nfirst\nthird\nend";
    let index = git(&repo, &["show", ":measure.txt"]);
    flow.check(
        "E2E stages only the selected lines",
        index == partial && head(&repo) == base && fs::read_to_string(&file).unwrap() == edited,
        format_args!("index {index:?}"),
    );

    flow.write(&repo, "Selected lines");
    flow.click_control(COMMIT_BUTTON);
    flow.idle().await;
    let first = head(&repo);
    let status = flow.status(&repo);
    flow.check(
        "E2E commits the selection and keeps the remaining line unstaged",
        first != base
            && subject(&repo) == "Selected lines"
            && git(&repo, &["show", "HEAD:measure.txt"]) == partial
            && status.staged.is_empty()
            && status.unstaged.len() == 1
            && fs::read_to_string(&file).unwrap() == edited,
        "unexpected commit or worktree",
    );
    flow.click_control(STAGE_FILE);
    flow.idle().await;
    flow.write(&repo, "Remaining line");
    flow.click_control(COMMIT_BUTTON);
    flow.idle().await;
    let local = head(&repo);
    flow.check(
        "E2E commits the remaining line on top of the partial commit",
        git(&repo, &["rev-parse", "HEAD^"]) == first
            && subject(&repo) == "Remaining line"
            && git(&repo, &["status", "--porcelain"]).is_empty(),
        local.as_str(),
    );

    flow.press(shortcuts::PALETTE);
    flow.query("Show Branches");
    flow.press("enter");
    // Daftar sebelumnya masih bisa terlihat saat Git selesai berpindah branch.
    let current = |app: &mut super::Gitok, name: &str| {
        matches!(&app.navigation.tab().listing, Some(Ok(super::Listing::Branches(all)))
            if all.iter().any(|item| item.is_current && item.name == name))
    };
    flow.until("main in the branch list", |app| current(app, "main"))
        .await;
    flow.pause(Duration::from_millis(350)).await;
    for (branch, oid, content) in [("topic", &base, "start\nend\n"), ("main", &local, edited)] {
        flow.click_control(SWITCH_LOCAL);
        flow.idle().await;
        flow.until(&format!("{branch} in the branch list"), |app| {
            current(app, branch)
        })
        .await;
        let shown = flow.status(&repo).branch;
        flow.check(
            "E2E switches the branch and worktree together",
            shown.oid.as_ref() == Some(oid)
                && git(&repo, &["branch", "--show-current"]) == branch
                && head(&repo) == *oid
                && fs::read_to_string(&file).unwrap() == content,
            format_args!("expected {branch}, displayed {shown:?}"),
        );
    }
    flow.press(shortcuts::PALETTE);
    flow.query("Show Changes");
    flow.press("enter");
    flow.until("Changes after switching", |app| {
        app.navigation.page() == Page::Changes
    })
    .await;
    flow.pause(Duration::from_millis(350)).await;
    let hook = remote.join("hooks/pre-receive");
    write_hook(&hook, "echo e2e-rejected >&2; exit 1");
    flow.click_control(SYNC);
    flow.idle().await;
    let error = flow.error();
    let ahead = flow.status(&repo).branch.ahead;
    let failed = flow.with(|app, _, _| app.activity.last_failed(&repo, "push"));
    flow.check(
        "E2E rejected Sync reports the push failure and preserves both tips",
        error.contains("e2e-rejected")
            && failed
            && ahead == 2
            && head(&repo) == local
            && head(&remote) == base
            && git(&repo, &["status", "--porcelain"]).is_empty(),
        format_args!("{error:?}, failed push {failed}, ahead {ahead}"),
    );

    let view = flow.with(|app, window, cx| app.show_activity(window, cx).unwrap());
    flow.pause(Duration::from_millis(350)).await;
    flow.draw();
    let hidden = flow.with_window(|_, cx| view.read(cx).report.is_none());
    flow.click_control(super::DIAGNOSTICS);
    flow.draw();
    let report = flow.with_window(|_, cx| view.read(cx).report.clone().unwrap());
    let path = repos.beside("diagnostics.json");
    report.save(&path).unwrap();
    let rows: Vec<serde_json::Value> = serde_json::from_str(&report.text).unwrap();
    flow.check(
        "E2E diagnostics preview matches clipboard and file after rejected push",
        hidden
            && rows[0]["operation"] == "push"
            && rows[0]["result"] == "Failed"
            && rows[0]["duration_ms"].as_u64().is_some_and(|ms| ms > 0)
            && rows.iter().all(|row| row.as_object().unwrap().len() == 4)
            && [
                "e2e",
                "main",
                "Selected lines",
                "Remaining line",
                "measure.txt",
            ]
            .iter()
            .all(|secret| !report.text.contains(*secret))
            && report.clipboard().text().as_deref() == Some(report.text.as_ref())
            && fs::read(path).unwrap() == report.text.as_bytes(),
        "unexpected diagnostic fields or export mismatch",
    );
    flow.press("escape");
    flow.pause(Duration::from_millis(350)).await;

    fs::remove_file(hook).unwrap();
    flow.click_control(SYNC);
    flow.idle().await;
    let error = flow.error();
    let synced = flow.status(&repo).branch;
    flow.check(
        "E2E explicit Sync retry publishes the original commits without duplicates",
        error.is_empty()
            && synced.ahead == 0
            && synced.behind == 0
            && head(&repo) == local
            && head(&remote) == local
            && git(&repo, &["rev-parse", "origin/main"]) == local,
        error,
    );
    flow.open_project(&repos.root).await;
}
