use super::*;
use gitok_core::git_tools::{LFS, Tool};
pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("git-lfs-test");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "readme", "unchanged");
    flow.open_project(&repo).await;
    let off = flow.with(|app, w, cx| app.lfs(w, cx).is_none());
    flow.check("LFS stays off until explicitly enabled", off, off);
    let tools = flow.with(|app, w, cx| {
        app.open_settings(cx);
        app.git_tools(w, cx).unwrap()
    });
    let wait = async |flow: &mut Flow<'_>| {
        let start = Instant::now();
        while !flow.with_window(|_, cx| tools.read(cx).ready()) {
            if start.elapsed() > PATIENCE {
                check::fail("Tool check timed out");
            }
            flow.pause(PAUSE).await;
        }
        flow.draw();
    };
    wait(flow).await;
    flow.with_window(|_, cx| tools.update(cx, |v, cx| v.select(Tool::Lfs, cx)));
    wait(flow).await;
    flow.with_window(|w, cx| {
        tools.update(cx, |v, cx| v.toggle(true, cx));
        w.close_dialog(cx);
    });
    let active = flow.with(|app, _, cx| {
        app.close_settings(cx);
        app.settings.tool(&repo, LFS).is_some()
    });
    if !active && gitok_core::find_program(LFS).is_none() {
        eprintln!("skipped  Git LFS integration (Git LFS unavailable)");
        flow.open_project(&repos.root).await;
        return;
    }
    let other = flow.with(|app, _, _| app.settings.tool(&repos.root, LFS).is_none());
    flow.check(
        "LFS permission stays with its repository",
        active && other,
        active,
    );
    let panel = flow.with(|app, w, cx| app.lfs(w, cx).unwrap());
    let start = Instant::now();
    while !flow.with_window(|w, cx| panel.update(cx, |p, cx| p.sample(w, cx))) {
        if start.elapsed() > PATIENCE {
            check::fail("Git LFS timed out");
        }
        flow.pause(PAUSE).await;
    }
    flow.draw();
    let attrs = repo.join(".gitattributes");
    flow.check(
        "review does not track the pattern",
        !attrs.exists(),
        attrs.display(),
    );
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.submit(w, cx)));
    flow.idle().await;
    let error = flow.error();
    flow.check(
        "confirmation tracks a pattern without staging it or installing a hook",
        fs::read_to_string(&attrs).is_ok_and(|s| s.contains("*.dat filter=lfs"))
            && git(&repo, &["diff", "--cached"]).is_empty()
            && !repo.join(".git/hooks/pre-push").exists(),
        error,
    );
    flow.with_window(|_, cx| tools.update(cx, |p, cx| p.toggle(false, cx)));
    let off = flow.with(|app, w, cx| app.lfs(w, cx).is_none());
    flow.check(
        "disabling LFS leaves tracking rules in place",
        off && attrs.is_file(),
        off,
    );
    flow.open_project(&repos.root).await;
}
