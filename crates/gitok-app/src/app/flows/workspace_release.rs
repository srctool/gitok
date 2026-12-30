use super::super::workspace_release::Panel;
use super::*;
use gpui_kit::Entity;

async fn ready(flow: &mut Flow<'_>, panel: &Entity<Panel>, repo: &Path) -> (usize, bool, bool) {
    let start = Instant::now();
    loop {
        if let Some(state) = flow.with_window(|_, cx| panel.read(cx).state(repo)) {
            flow.draw();
            return state;
        }
        if start.elapsed() > PATIENCE {
            check::fail("Workspace release preview timed out");
        }
        flow.pause(PAUSE).await;
    }
}

pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let (root, auth, core) = (&repos.root, &repos.auth, &repos.core_repo);
    let remote = repos.beside("auth.git");
    git(core, &["tag", "v2"]);
    save(auth, "release-feature", "new");
    flow.reload().await;
    let panel = flow.with(|app, w, cx| app.workspace_release(w, cx).unwrap());
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.sample(&[root, auth, core], w, cx)));
    let (_, parent_ok, _) = ready(flow, &panel, root).await;
    let (i, valid, exists) = ready(flow, &panel, auth).await;
    let (other, _, already) = ready(flow, &panel, core).await;
    flow.check(
        "workspace release distinguishes drift, ready and already tagged repositories",
        !parent_ok && valid && !exists && already,
        "unexpected release plan",
    );
    let draft = flow.with_window(|_, cx| panel.read(cx).draft(i));
    let second = flow.with_window(|_, cx| panel.read(cx).draft(other));
    flow.with_window(|w, cx| draft.update(cx, |d, cx| d.edit_sample(w, cx)));
    let separate = flow.with_window(|_, cx| {
        draft.read(cx).value(cx) == "Manual edit"
            && draft.read(cx).preview_ready() == Some(false)
            && second.read(cx).value(cx) != "Manual edit"
    });
    flow.check(
        "workspace drafts are independent and git-cliff is off by default",
        separate,
        separate,
    );
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.submit(i, w, cx)));
    flow.idle().await;
    let error = flow.error();
    flow.check(
        "only the selected local tag is created",
        git(auth, &["tag", "-l", "v2"]) == "v2"
            && git(root, &["tag", "-l", "v2"]).is_empty()
            && git(&remote, &["tag", "-l", "v2"]).is_empty(),
        error,
    );
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.review(w, cx)));
    let (_, _, created) = ready(flow, &panel, auth).await;
    let kept =
        flow.with_window(|_, cx| panel.read(cx).draft(i).read(cx).value(cx) == "Manual edit");
    flow.check(
        "the same range keeps manual edits after tag creation",
        kept,
        kept,
    );
    if let Some(path) = gitok_core::find_program("git-cliff") {
        flow.with(|app, _, _| {
            app.settings
                .set_tool(auth, "git-cliff", Some(&path))
                .unwrap()
        });
        flow.with_window(|w, cx| draft.update(cx, |d, cx| d.edit_sample(w, cx)));
        let start = Instant::now();
        let generated = loop {
            if let Some(done) = flow.with_window(|_, cx| draft.read(cx).preview_ready()) {
                break done;
            }
            if start.elapsed() > PATIENCE {
                check::fail("git-cliff preview timed out");
            }
            flow.pause(PAUSE).await;
        };
        flow.draw();
        let preview = flow.with_window(|_, cx| draft.read(cx).value(cx) == "Manual edit");
        flow.check(
            "git-cliff preview leaves the draft untouched",
            generated && preview,
            generated,
        );
        flow.with_window(|w, cx| draft.update(cx, |d, cx| d.apply(w, cx)));
        let applied = flow.with_window(|_, cx| {
            draft.read(cx).value(cx).contains("Edit release-feature")
                && !second.read(cx).value(cx).contains("Edit release-feature")
        });
        flow.check(
            "only the approved workspace draft changes",
            applied,
            applied,
        );
        flow.with(|app, _, _| app.settings.set_tool(auth, "git-cliff", None).unwrap());
    }
    flow.check(
        "rechecking the plan skips successful local creation",
        created,
        auth.display(),
    );
    flow.with_window(|_, cx| panel.update(cx, |p, cx| p.choose(i, 0, cx)));
    flow.draw();
    flow.check(
        "workspace publication is a separate confirmation",
        git(&remote, &["tag", "-l", "v2"]).is_empty(),
        remote.display(),
    );
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.submit(i, w, cx)));
    flow.idle().await;
    flow.draw();
    let recorded = flow.with_window(|_, cx| panel.read(cx).published(i, cx));
    let error = flow.error();
    flow.check(
        "published tag is recorded for the exact repository and remote",
        recorded && git(&remote, &["tag", "-l", "v2"]) == "v2",
        error,
    );
    let activity = flow.with(|app, _, _| app.activity.diagnostic_preview());
    flow.with_window(|w, cx| {
        panel.update(cx, |p, cx| {
            p.choose(i, 0, cx);
            p.submit(i, w, cx);
        })
    });
    flow.idle().await;
    let after = flow.with(|app, _, _| app.activity.diagnostic_preview());
    flow.check(
        "a repeated submission does not enqueue another push",
        after == activity,
        "unexpected retry",
    );
    flow.with_window(|w, cx| w.close_dialog(cx));
}
