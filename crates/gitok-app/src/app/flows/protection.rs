use super::super::{notice::Batch, queue::Action};
use super::*;

pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("protected-work");
    let bare = repos.beside("protected.git");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "base", "base");
    git(&repo, &["init", "--bare", "-q", bare.to_str().unwrap()]);
    git(&repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
    git(&repo, &["push", "-qu", "origin", "main"]);
    let before = git(&repo, &["rev-parse", "HEAD"]);
    fs::write(repo.join("base"), "staged").unwrap();
    git(&repo, &["add", "base"]);
    fs::write(repo.join("base"), "work in progress").unwrap();
    flow.open_project(&repo).await;
    let dialog = flow.with(|app, w, cx| {
        app.manage_protection(w, cx);
        app.protection.as_ref().unwrap().upgrade().unwrap()
    });
    flow.with_window(|w, cx| {
        dialog.update(cx, |v, cx| {
            v.input
                .update(cx, |input, cx| input.set_value("main", w, cx));
            v.submit(None, w, cx);
        })
    });
    flow.idle().await;
    flow.write(&repo, "unfinished draft");
    let dialog = flow.with(|app, w, cx| {
        app.commit(w, cx);
        app.protection.as_ref().and_then(|v| v.upgrade())
    });
    flow.draw();
    let error = flow.error();
    flow.check(
        "a protected commit waits for confirmation",
        dialog.is_some() && git(&repo, &["rev-parse", "HEAD"]) == before,
        &error,
    );
    let Some(dialog) = dialog else { return };
    flow.with_window(|w, cx| {
        dialog.update(cx, |v, cx| v.submit(Some("feature/next".into()), w, cx))
    });
    flow.idle().await;
    let draft = flow.message(&repo);
    flow.check(
        "create instead preserves the commit draft, index and unstaged edits",
        git(&repo, &["branch", "--show-current"]) == "feature/next"
            && git(&repo, &["rev-parse", "HEAD"]) == before
            && git(&repo, &["show", ":base"]) == "staged"
            && fs::read(repo.join("base")).unwrap() == b"work in progress"
            && draft == "unfinished draft",
        &draft,
    );
    let allowed = flow.with(|app, _, _| app.commit_warning(&repo).is_none());
    flow.check(
        "another branch in the same repository stays unprotected",
        allowed,
        allowed,
    );
    git(&repo, &["switch", "main"]);
    flow.reload().await;
    let dialog = flow.with(|app, w, cx| {
        app.commit(w, cx);
        app.protection.as_ref().unwrap().upgrade().unwrap()
    });
    flow.with_window(|w, cx| dialog.update(cx, |v, cx| v.submit(None, w, cx)));
    flow.idle().await;
    let tip = git(&repo, &["rev-parse", "HEAD"]);
    flow.check(
        "explicit confirmation creates exactly one commit",
        tip != before && git(&repo, &["rev-parse", "HEAD^"]) == before,
        &tip,
    );
    flow.with(|app, w, cx| app.review_targets(&repo, Batch::Push, w, cx));
    flow.draw();
    let bulk = flow.with(|app, _, _| app.target_dialog.as_ref().unwrap().upgrade().unwrap());
    let warned = flow.with_window(|w, cx| {
        bulk.update(cx, |v, cx| {
            let warned = v.warning_for(&repo).is_some_and(|msg| msg.contains("main"));
            v.close(w, cx);
            warned
        })
    });
    flow.check(
        "Push All shows the local rule on the affected row",
        warned,
        warned,
    );
    let target = flow.status(&repo).branch.push_target().unwrap();
    let dialog = flow.with(|app, w, cx| {
        app.act(repo.clone(), Action::Push(target.clone()), w, cx);
        app.protection.as_ref().unwrap().upgrade().unwrap()
    });
    flow.draw();
    flow.check(
        "a protected push sends nothing before approval",
        git(&bare, &["rev-parse", "main"]) == before,
        &before,
    );
    flow.with_window(|w, cx| dialog.update(cx, |v, cx| v.submit(None, w, cx)));
    flow.idle().await;
    flow.check(
        "approval pushes the reviewed commit",
        git(&bare, &["rev-parse", "main"]) == tip,
        &tip,
    );
    git(&repo, &["switch", "-c", "feature/manual"]);
    flow.reload().await;
    let remote = gitok_core::remotes(&repo).unwrap().remove(0);
    let manual = flow
        .status(&repo)
        .branch
        .push_target()
        .unwrap()
        .for_remote(&repo, &remote, "main")
        .unwrap()
        .0;
    let warning = flow.with(|app, _, _| app.push_warning(&repo, &manual));
    flow.check(
        "a one-time push checks the remote branch even from an unprotected branch",
        warning.is_some_and(|s| s.contains("main")),
        "destination main",
    );
    save(&repo, "feature.txt", "work");
    git(&repo, &["push", "-qu", "origin", "feature/manual"]);
    save(&repo, "another.txt", "unpublished");
    write_hook(
        &bare.join("hooks/pre-receive"),
        "echo 'protected branch hook declined' >&2\nexit 1",
    );
    flow.reload().await;
    let target = flow.status(&repo).branch.push_target().unwrap();
    flow.with(|app, w, cx| app.act(repo.clone(), Action::Push(target.clone()), w, cx));
    flow.idle().await;
    let warning = flow.with(|app, _, _| app.push_warning(&repo, &target));
    flow.check(
        "a server rule is distinct from local rules and scoped to the rejected target",
        warning
            .as_ref()
            .is_some_and(|s| s.contains("server") && !s.contains("GitHub") && !s.contains("Local")),
        format_args!("{warning:?}"),
    );
    let commit = flow.with(|app, _, _| app.commit_warning(&repo));
    flow.check(
        "a matching commit warns about the earlier rejection without inventing a local rule",
        commit == warning && commit.is_some(),
        format_args!("{commit:?}"),
    );
    let other = flow.with(|app, _, _| app.push_warning(&repo, &manual));
    flow.check(
        "one server rejection never labels a different destination",
        other
            .as_ref()
            .is_some_and(|s| !s.contains("server") && s.contains("Local")),
        format_args!("{other:?}"),
    );
    flow.open_project(&repos.root).await;
}
