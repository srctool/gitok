use super::super::dependency_graph::State;
use super::*;

pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let auth = &repos.auth;
    let root = &repos.root;
    git(
        auth,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            repos.core_repo.to_str().unwrap(),
            "nested",
        ],
    );
    git(auth, &["commit", "-qm", "Add nested dependency"]);
    let child = auth.join("nested");
    let before = head(&child);
    save(&child, "leaf.txt", "changed");
    let after = head(&child);
    git(
        root,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{before},missing"),
        ],
    );
    flow.reload().await;
    let panel = flow.with(|app, w, cx| app.dependency_graph(w, cx).unwrap());
    flow.draw();
    let rows = flow.with_window(|_, cx| panel.read(cx).rows.clone());
    let index = rows.iter().position(|r| r.path == child).unwrap();
    let row = &rows[index];
    flow.check(
        "graph links nested HEAD to its immediate parent index",
        row.depth == 2
            && row.recorded.as_ref() == Some(&before)
            && row.head.as_ref() == Some(&after)
            && row.state == State::Different
            && rows[index - 1].path == *auth,
        child.display(),
    );
    flow.check(
        "graph distinguishes unavailable and aligned dependencies",
        rows.iter()
            .any(|r| r.state == State::Missing && r.path == root.join("missing"))
            && rows
                .iter()
                .any(|r| r.state == State::Same && r.path == repos.core_repo),
        rows.len(),
    );
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.compare(index, w, cx)));
    flow.until("graph comparison", |app| {
        app.navigation
            .tab()
            .commit
            .as_ref()
            .is_some_and(|c| c.comparison.is_some() && c.details.is_some())
    })
    .await;
    let matching = flow.with(|app, _, _| {
        app.navigation.repo() == Some(&child)
            && app
                .navigation
                .tab()
                .commit
                .as_ref()
                .and_then(|c| c.comparison.as_ref())
                .is_some_and(|r| r.pair.before().oid == before && r.pair.after().oid == after)
    });
    flow.check(
        "graph opens the exact nested revision pair",
        matching,
        child.display(),
    );
    let original = head(root);
    let index_before = git(root, &["ls-files", "--stage"]);
    let panel = flow.with(|app, w, cx| app.dependency_graph(w, cx).unwrap());
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.preview(0, w, cx)));
    let preview = flow.with(|app, _, _| app.sync_dialog.as_ref().and_then(WeakEntity::upgrade));
    if let Some(dialog) = &preview {
        let start = Instant::now();
        while flow.with_window(|_, cx| dialog.read(cx).report().is_none())
            && start.elapsed() < PATIENCE
        {
            flow.pause(PAUSE).await;
        }
        flow.draw();
    }
    let selected = flow.with(|app, _, _| app.navigation.repo() == Some(root));
    flow.check(
        "sync preview is scoped to the root and leaves commits and staging unchanged",
        preview.is_some()
            && selected
            && head(root) == original
            && head(&child) == after
            && git(root, &["ls-files", "--stage"]) == index_before,
        root.display(),
    );
}
