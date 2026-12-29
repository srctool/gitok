//! Uji beban dengan Git langsung dan proyek sementara dari tests/flows.rs.
use super::{Flow, HistoryRow, Instant, Listing, Page, Repos, ScrollStrategy, check, git, process};
use std::time::Duration;

async fn scroll(flow: &mut Flow<'_>, page: Page, rows: usize) -> Vec<u128> {
    let scroll = flow.with(|app, _, _| {
        let tab = app.navigation.tab();
        if page == Page::Changes {
            tab.changes_place.scroll.clone()
        } else {
            tab.listing_place.scroll.clone()
        }
    });
    let mut samples = Vec::new();
    let mut previous = scroll.0.borrow().base_handle.offset().y;
    for i in (1..=30).chain((0..30).rev()) {
        let start = Instant::now();
        scroll.scroll_to_item(i * (rows - 1) / 30, ScrollStrategy::Center);
        flow.draw();
        samples.push(start.elapsed().as_micros());
        let offset = scroll.0.borrow().base_handle.offset().y;
        if offset == previous {
            check::fail("scroll position did not change");
        }
        previous = offset;
        flow.pause(Duration::from_millis(16)).await;
    }
    samples
}

pub(super) async fn run(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("load");
    let commits = git(&repo, &["rev-list", "--count", "HEAD"])
        .parse::<usize>()
        .unwrap();
    assert_eq!(commits, 10_000);
    let trace = std::env::var_os("GITOK_LOAD_TRACE");
    let offset = || {
        trace
            .as_ref()
            .map(|path| std::fs::metadata(path).unwrap().len())
    };
    println!("GITOK_LOAD {}", process::id());
    flow.pause(Duration::from_millis(300)).await;
    let before_open = offset();
    let start = Instant::now();
    flow.open_project(&repo).await;
    let open = start.elapsed().as_micros();
    let count = flow.with(|app, _, _| {
        let workspace = app.project.workspace().unwrap();
        assert!(workspace.repos.iter().all(|node| node.status().is_some()));
        workspace.repos.len()
    });
    let changes = flow.status(&repo).unstaged.len();
    assert_eq!((count, changes), (201, 3000));
    let before_rescan = offset();
    let start = Instant::now();
    flow.reload().await;
    flow.draw();
    let rescan = start.elapsed().as_micros();
    assert_eq!(flow.status(&repo).unstaged.len(), changes);
    let after_rescan = offset();
    let change_scroll = scroll(flow, Page::Changes, changes).await;
    let start = Instant::now();
    flow.with(|app, _, cx| app.show_page(Page::History, cx));
    flow.listed().await;
    flow.draw();
    let first_page = start.elapsed().as_micros();
    let start = Instant::now();
    flow.with(|app, _, cx| {
        while app.navigation.tab().log_limit < commits {
            app.navigation.show_more_commits();
        }
        app.navigation.set_listing(None);
        app.load_listing(cx);
    });
    flow.listed().await;
    flow.draw();
    let history = start.elapsed().as_micros();
    let rows = flow.with(|app, _, _| {
        let Some(Ok(Listing::History { rows, .. })) = &app.navigation.tab().listing else {
            check::fail("history not loaded");
        };
        assert_eq!(
            rows.iter()
                .filter(|r| matches!(r, HistoryRow::Commit(_)))
                .count(),
            commits
        );
        rows.len()
    });
    let history_scroll = scroll(flow, Page::History, rows).await;
    let after_scroll = offset();
    let operations = workflow(flow, &repo, &offset).await;
    let size = flow.with_window(|window, _| window.viewport_size());
    println!(
        "GITOK_RESULT {}",
        serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"), "viewport": format!("{size:?}"),
            "trace_offsets": [before_open, before_rescan, after_rescan, after_scroll, offset()],
            "workflow": operations,
            "changes": changes, "commits": commits, "submodules": count - 1,
            "open_us": open, "rescan_us": rescan, "history_us": history, "first_page_us": first_page,
            "changes_scroll_us": change_scroll, "history_scroll_us": history_scroll,
        })
    );
}

/// Tulis hanya di klon sementara terakhir. Pastikan draft dan indeks induk tetap terpisah.
async fn workflow(
    flow: &mut Flow<'_>,
    repo: &std::path::Path,
    offset: &impl Fn() -> Option<u64>,
) -> serde_json::Value {
    use super::{head, subject};
    let child = repo.join("libs/unit-199");
    let first = repo.join("libs/unit-000");
    let root_head = head(repo);
    let child_head = head(&child);
    flow.with(|app, _, cx| app.show_page(Page::Changes, cx));
    flow.draw();
    flow.write(repo, "Keep parent draft");
    let mut switch = Vec::new();
    for path in [first.as_path(), child.as_path(), repo, child.as_path()] {
        let start = Instant::now();
        flow.select(path);
        flow.draw();
        switch.push(start.elapsed().as_micros());
        assert!(
            flow.with(|app, _, _| app.navigation.repo().is_some_and(|current| current == path))
        );
        flow.status(path);
        flow.idle().await;
    }
    assert!(flow.message(&child).is_empty());
    std::fs::write(child.join("workflow.txt"), "large workspace\n").unwrap();
    let before_read = offset();
    flow.reload().await;
    let after_read = offset();
    assert_eq!(flow.status(&child).unstaged.len(), 1);
    let start = Instant::now();
    flow.stage(&child).await;
    flow.draw();
    let stage = start.elapsed().as_micros();
    let after_stage = offset();
    let status = flow.status(&child);
    assert_eq!(status.staged.len(), 1);
    assert!(status.unstaged.is_empty());
    assert_eq!(git(repo, &["diff", "--cached", "--name-only"]), "");
    flow.write(&child, "Update last module");
    let before_commit = offset();
    let start = Instant::now();
    flow.commit().await;
    flow.draw();
    let commit = start.elapsed().as_micros();
    let after_commit = offset();
    assert_eq!(subject(&child), "Update last module");
    assert_eq!(git(&child, &["rev-parse", "HEAD^"]), child_head);
    assert_eq!(
        git(&child, &["show", "HEAD:workflow.txt"]),
        "large workspace"
    );
    assert!(git(&child, &["status", "--porcelain"]).is_empty());
    flow.select(repo);
    flow.idle().await;
    flow.draw();
    assert_eq!(flow.message(repo), "Keep parent draft");
    assert_eq!(head(repo), root_head);
    assert!(flow.status(repo).staged.is_empty());
    assert!(git(repo, &["diff", "--cached", "--name-only"]).is_empty());
    let changed = git(repo, &["diff", "--name-only"]);
    assert_eq!(changed.lines().count(), 3001);
    assert!(changed.lines().any(|path| path == "libs/unit-199"));
    serde_json::json!({
        "switch_us": switch, "stage_us": stage, "commit_us": commit,
        "trace_offsets": [before_read, after_read, after_stage, before_commit, after_commit],
    })
}
