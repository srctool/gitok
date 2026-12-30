use super::*;
use gitok_core::{Operation, RebaseAction, Replay, range_diff::Kind};
pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("range-comparison");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "base", "base");
    let base = head(&repo);
    save(&repo, "first", "one");
    let start = head(&repo);
    save(&repo, "second", "two");
    let tip = head(&repo);
    flow.open_project(&repo).await;
    let plan = Replay::read(&repo, Operation::Rebase, Some(&start)).unwrap();
    flow.with(|app, w, cx| {
        app.act_here(
            Some(super::super::queue::Action::Replay(
                std::sync::Arc::new(plan),
                vec![1, 0],
                vec![RebaseAction::Pick; 2],
            )),
            w,
            cx,
        );
    });
    flow.idle().await;
    let new = head(&repo);
    if new == tip {
        check::fail(format!("Rebase did not finish: {}", flow.error()));
    }
    let panel = flow.with(|app, w, cx| app.range_diff(w, cx).unwrap());
    flow.draw();
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.review(w, cx)));
    let started = Instant::now();
    let series = loop {
        if let Some(snapshot) = flow.with_window(|_, cx| panel.read(cx).series.clone()) {
            break snapshot;
        }
        if let Some(error) = flow.with_window(|_, cx| panel.read(cx).message.clone()) {
            check::fail(error);
        }
        if started.elapsed() > PATIENCE {
            check::fail("Series comparison timed out");
        }
        flow.pause(PAUSE).await;
    };
    flow.draw();
    flow.check(
        "last rebase uses this repository's exact bases and tips",
        new != tip && series.bounds == [base.clone(), tip, base, new.clone()],
        format!("{:?}", series.bounds),
    );
    flow.check(
        "the two patches survived the reorder",
        series.entries.len() == 2 && series.entries.iter().all(|e| e.kind == Kind::Same),
        series.entries.len(),
    );
    let (before, after) = series.entries[0].pair().unwrap();
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.files(0, w, cx)));
    flow.until("matched files", |app| {
        app.navigation
            .tab()
            .commit
            .as_ref()
            .is_some_and(|c| c.comparison.is_some() && c.details.is_some())
    })
    .await;
    let matches = flow.with(|app, _, _| {
        app.navigation
            .tab()
            .commit
            .as_ref()
            .and_then(|c| c.comparison.as_ref())
            .is_some_and(|r| r.pair.before().oid == before && r.pair.after().oid == after)
    });
    flow.check(
        "opening a commit pair reuses revision review without changing HEAD",
        matches && head(&repo) == new,
        head(&repo),
    );
    flow.open_project(&repos.root).await;
}
