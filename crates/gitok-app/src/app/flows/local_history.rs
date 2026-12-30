use super::super::local_history::History;
use super::*;
use gpui_kit::Entity;

async fn ready(flow: &mut Flow<'_>, panel: &Entity<History>) -> (usize, bool) {
    let start = Instant::now();
    loop {
        if let Some(value) = flow.with_window(|_, cx| panel.read(cx).state()) {
            flow.draw();
            return value;
        }
        if start.elapsed() > PATIENCE {
            check::fail("Local History timed out");
        }
        flow.pause(PAUSE).await;
    }
}

pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("history-versions");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "note", "base\n");
    let path = repo.join("note");
    fs::write(&path, "staged\n").unwrap();
    git(&repo, &["add", "note"]);
    fs::write(&path, "saved\n").unwrap();
    flow.open_project(&repo).await;
    let panel = flow.with(|app, w, cx| app.local_history(Some("note".into()), w, cx).unwrap());
    let empty = ready(flow, &panel).await;
    flow.check(
        "opening Local History never records automatically",
        empty == (0, false),
        empty.0,
    );
    flow.with_window(|_, cx| panel.update(cx, |p, cx| p.save(cx)));
    let saved = ready(flow, &panel).await;
    flow.check(
        "explicit save captures the working file without staging",
        saved == (1, false) && git(&repo, &["show", ":note"]) == "staged",
        saved.0,
    );
    flow.with_window(|w, cx| w.close_dialog(cx));
    fs::write(&path, "newer\n").unwrap();
    flow.reload().await;
    let panel = flow.with(|app, w, cx| app.local_history(None, w, cx).unwrap());
    let listed = ready(flow, &panel).await;
    flow.check(
        "repository history survives closing and reopening",
        listed == (1, false),
        listed.0,
    );
    flow.with_window(|_, cx| panel.update(cx, |p, cx| p.compare(0, cx)));
    let compared = ready(flow, &panel).await;
    flow.check(
        "comparison does not modify working content",
        compared.1 && fs::read(&path).unwrap() == b"newer\n",
        compared.1,
    );
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.restore(w, cx)));
    flow.idle().await;
    let error = flow.error();
    flow.check(
        "restore changes only working content",
        git(&repo, &["show", ":note"]) == "staged" && fs::read(&path).unwrap() == b"saved\n",
        error,
    );
    let panel = flow.with(|app, w, cx| app.local_history(None, w, cx).unwrap());
    let count = ready(flow, &panel).await.0;
    flow.check(
        "restore also captures the version it replaces",
        count == 2,
        count,
    );
    flow.with_window(|w, cx| w.close_dialog(cx));
    flow.open_project(&repos.root).await;
}
