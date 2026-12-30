//! Smart Submodule Sync: rencana commit pointer dan push dari terdalam sampai
//! induk, serta pemeriksaan ulang sebelum tiap langkah.

mod common;

use common::{Remotes, configure, git, push, real, save};
use gitok_core::{
    Cancel, PushReceipt, SyncStep, Workspace, plan_submodule_sync, run_submodule_sync,
};
use std::path::{Path, PathBuf};

/// `app` memuat submodule `libs` di `app/libs`, keduanya sudah punya remote
/// dan satu commit di `main`. Submodule dibiarkan di branch `main`.
fn nested() -> (Remotes, PathBuf, PathBuf) {
    let remotes = Remotes::new(&["app", "libs"]);
    let app = remotes.clone("app", "app");
    save(&app, "a.txt", "initial\n");
    push(&app).unwrap();
    let libs = remotes.clone("libs", "libs");
    save(&libs, "b.txt", "initial\n");
    push(&libs).unwrap();
    let url = remotes.url("libs");
    git(&app, &["submodule", "--quiet", "add", &url, "libs"]);
    git(&app, &["commit", "-qm", "Add libs"]);
    push(&app).unwrap();
    let sub = app.join("libs");
    configure(&sub);
    git(&sub, &["switch", "-q", "main"]);
    (remotes, app, sub)
}

fn bare(remotes: &Remotes, name: &str) -> PathBuf {
    real(&remotes.path().join(format!("{name}.git")))
}

fn subjects(bare: &Path) -> Vec<String> {
    git(bare, &["log", "--format=%s", "main"])
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_plan_goes_from_the_deepest_submodule_to_the_parent() {
    let (remotes, app, sub) = nested();
    save(&sub, "b.txt", "new\n");
    let workspace = Workspace::open(&app).unwrap();
    let plan = plan_submodule_sync(&workspace).unwrap();
    assert_eq!(plan.steps.len(), 3, "{:?}", plan.steps);

    let SyncStep::Push {
        repo,
        target,
        after_commit,
        ..
    } = &plan.steps[0]
    else {
        panic!("{:?}", plan.steps[0]);
    };
    assert_eq!(repo, &sub);
    assert_eq!(target.branch, "main");
    assert!(!after_commit);

    let SyncStep::CommitPointers {
        repo,
        pointers,
        branch,
        message,
        ..
    } = &plan.steps[1]
    else {
        panic!("{:?}", plan.steps[1]);
    };
    assert_eq!(repo, &app);
    assert_eq!(branch, "main");
    assert_eq!(pointers.len(), 1);
    assert_eq!(pointers[0].path, Path::new("libs"));
    assert!(message.contains("libs"), "{message}");

    let SyncStep::Push {
        repo,
        target: _,
        after_commit,
        ..
    } = &plan.steps[2]
    else {
        panic!("{:?}", plan.steps[2]);
    };
    assert_eq!(repo, &app);
    assert!(after_commit);
    assert_eq!(subjects(&bare(&remotes, "libs")), ["b.txt: initial"]);
}

#[test]
fn running_the_plan_pushes_and_records_every_pointer() {
    let (remotes, app, sub) = nested();
    save(&sub, "b.txt", "new\n");
    let workspace = Workspace::open(&app).unwrap();
    let plan = plan_submodule_sync(&workspace).unwrap();
    for step in &plan.steps {
        run_submodule_sync(step, &Cancel::default()).unwrap();
    }
    assert_eq!(
        subjects(&bare(&remotes, "libs")),
        ["b.txt: new", "b.txt: initial"]
    );
    let workspace = Workspace::open(&app).unwrap();
    assert!(plan_submodule_sync(&workspace).unwrap().is_empty());
    let subjects = subjects(&bare(&remotes, "app"));
    assert!(
        subjects
            .iter()
            .any(|line| line.contains("Update submodule")),
        "{subjects:?}"
    );
}

#[test]
fn a_step_stops_when_its_target_has_changed() {
    let (remotes, app, sub) = nested();
    save(&sub, "b.txt", "new\n");
    let workspace = Workspace::open(&app).unwrap();
    let plan = plan_submodule_sync(&workspace).unwrap();

    // Submodule dipindah ke commit lain sesudah rencana disusun.
    save(&sub, "b.txt", "newer\n");
    let error = run_submodule_sync(&plan.steps[1], &Cancel::default()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("has changed since the plan was made"),
        "{error}"
    );
    assert_eq!(subjects(&bare(&remotes, "libs")), ["b.txt: initial"]);

    // Branch induk berpindah: push-nya tidak boleh jalan.
    git(&app, &["switch", "-qc", "other"]);
    let error = run_submodule_sync(&plan.steps[1], &Cancel::default()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("on other now, not main, so nothing was committed"),
        "{error}"
    );
}

#[test]
fn the_plan_refuses_a_submodule_that_is_behind_its_parent() {
    let (_remotes, app, sub) = nested();
    // Induk mencatat commit yang tidak dimiliki submodule lokal.
    save(&sub, "b.txt", "new\n");
    git(&app, &["add", "libs"]);
    git(&app, &["commit", "-qm", "Record libs"]);
    git(&sub, &["reset", "-q", "--hard", "HEAD~1"]);
    let workspace = Workspace::open(&app).unwrap();
    let error = plan_submodule_sync(&workspace).unwrap_err().to_string();
    assert!(
        error.contains("behind the commit its parent records"),
        "{error}"
    );
}

#[test]
fn the_plan_refuses_a_detached_head_with_commits_to_push() {
    let (_remotes, app, sub) = nested();
    save(&sub, "b.txt", "new\n");
    // Submodule terlepas sesudah commit-nya dibuat.
    git(&sub, &["checkout", "-q", "--detach"]);
    let workspace = Workspace::open(&app).unwrap();
    let error = plan_submodule_sync(&workspace).unwrap_err().to_string();
    assert!(error.contains("detached HEAD"), "{error}");
}

fn preview(app: &Path) -> gitok_core::SyncPlan {
    plan_submodule_sync(&Workspace::open(app).unwrap()).unwrap()
}

fn run_all(plan: &gitok_core::SyncPlan) {
    plan.verify(&Cancel::default()).unwrap();
    for step in &plan.steps {
        run_submodule_sync(step, &Cancel::default()).unwrap();
    }
}

#[test]
fn a_new_middle_commit_reaches_the_top_without_touching_other_staged_files() {
    let (remotes, app, sub) = nested();
    let top = Remotes::new(&["top"]);
    let root = top.clone("top", "top");
    let url = remotes.url("app");
    git(&root, &["submodule", "add", &url, "module"]);
    git(&root, &["commit", "-qm", "Add middle"]);
    push(&root).unwrap();
    let middle = root.join("module");
    configure(&middle);
    git(&middle, &["submodule", "update", "--init"]);
    let leaf = middle.join("libs");
    configure(&leaf);
    git(&leaf, &["switch", "main"]);
    save(&leaf, "b.txt", "deepest\n");
    common::write(&middle, "a.txt", "staged\n");
    git(&middle, &["add", "a.txt"]);
    common::write(&middle, "a.txt", "unstaged\n");
    let staged = git(&middle, &["diff", "--cached"]);
    let unstaged = git(&middle, &["diff", "--", "a.txt"]);
    let plan = preview(&root);
    assert_eq!(plan.steps.len(), 5);
    assert_eq!(plan.repos(), [&leaf, &middle, &root].map(PathBuf::clone));
    assert!(plan.steps[0].review().outgoing()[0].contains("deepest"));
    let SyncStep::CommitPointers { pointers, .. } = &plan.steps[3] else {
        panic!()
    };
    assert!(pointers[0].follows_commit());
    assert_eq!(pointers[0].recorded, pointers[0].oid);
    assert_eq!(git(&app, &["rev-parse", "HEAD"]), pointers[0].recorded);
    assert_ne!(
        git(&sub, &["rev-parse", "HEAD"]),
        git(&leaf, &["rev-parse", "HEAD"])
    );
    run_all(&plan);
    let published = git(&bare(&top, "top"), &["rev-parse", "main:module"]);
    assert_eq!(published, git(&middle, &["rev-parse", "HEAD"]));
    assert_eq!(
        published,
        git(&bare(&remotes, "app"), &["rev-parse", "main"])
    );
    assert_eq!(
        git(&bare(&remotes, "app"), &["rev-parse", "main:libs"]),
        git(&leaf, &["rev-parse", "HEAD"])
    );
    assert_eq!(git(&middle, &["diff", "--cached"]), staged);
    assert_eq!(git(&middle, &["diff", "--", "a.txt"]), unstaged);
    assert!(preview(&root).is_empty());
}

#[test]
fn a_refused_child_push_blocks_the_pointer_and_a_fresh_plan_resumes() {
    let (remotes, app, sub) = nested();
    save(&sub, "b.txt", "pending\n");
    let plan = preview(&app);
    let hook = bare(&remotes, "libs").join("hooks/pre-receive");
    common::hook(&hook, "exit 1");
    let before = git(&app, &["rev-parse", "HEAD"]);
    for step in &plan.steps {
        assert!(run_submodule_sync(step, &Cancel::default()).is_err());
    }
    assert_eq!(git(&app, &["rev-parse", "HEAD"]), before);
    std::fs::remove_file(hook).unwrap();
    let plan = preview(&app);
    run_submodule_sync(&plan.steps[0], &Cancel::default()).unwrap();
    let rest = preview(&app);
    assert_eq!(rest.steps.len(), 2);
    run_all(&rest);
    assert!(preview(&app).is_empty());
}

#[test]
fn only_the_exact_pointer_commit_can_be_pushed() {
    let (remotes, app, sub) = nested();
    save(&sub, "b.txt", "new\n");
    let plan = preview(&app);
    for step in &plan.steps[..2] {
        run_submodule_sync(step, &Cancel::default()).unwrap();
    }
    let before = subjects(&bare(&remotes, "app"));
    save(&app, "extra", "not reviewed");
    assert!(run_submodule_sync(&plan.steps[2], &Cancel::default()).is_err());
    assert_eq!(subjects(&bare(&remotes, "app")), before);
}

#[test]
fn preflight_checks_the_parent_and_each_step_checks_its_destination() {
    let (remotes, app, sub) = nested();
    save(&sub, "b.txt", "new\n");
    let plan = preview(&app);
    plan.verify(&Cancel::default()).unwrap();
    git(
        &app,
        &[
            "remote",
            "set-url",
            "--push",
            "origin",
            &remotes.url("libs"),
        ],
    );
    assert!(plan.verify(&Cancel::default()).is_err());
    git(&sub, &["remote", "set-url", "origin", &remotes.url("app")]);
    assert!(run_submodule_sync(&plan.steps[0], &Cancel::default()).is_err());
    assert_eq!(subjects(&bare(&remotes, "libs")), ["b.txt: initial"]);
}

#[test]
fn a_changed_index_or_parent_head_never_gets_overwritten() {
    let (_remotes, app, sub) = nested();
    save(&sub, "b.txt", "new\n");
    push(&sub).unwrap();
    let plan = preview(&app);
    git(&app, &["add", "libs"]);
    assert!(run_submodule_sync(&plan.steps[0], &Cancel::default()).is_err());
    assert!(plan_submodule_sync(&Workspace::open(&app).unwrap()).is_err());
    assert_eq!(git(&app, &["diff", "--cached", "--name-only"]), "libs");
    git(&app, &["restore", "--staged", "libs"]);
    save(&app, "a.txt", "local commit\n");
    assert!(run_submodule_sync(&plan.steps[0], &Cancel::default()).is_err());
    assert_eq!(
        git(&app, &["log", "-1", "--format=%s"]),
        "a.txt: local commit"
    );
}

#[test]
fn a_hook_that_adds_an_unreviewed_file_stops_before_push() {
    let (remotes, app, sub) = nested();
    save(&sub, "b.txt", "new\n");
    push(&sub).unwrap();
    let plan = preview(&app);
    common::hook(
        &app.join(".git/hooks/pre-commit"),
        "echo unexpected > extra && git add extra",
    );
    let before = subjects(&bare(&remotes, "app"));
    let error = run_submodule_sync(&plan.steps[0], &Cancel::default()).unwrap_err();
    assert!(error.to_string().contains("differs"), "{error}");
    assert!(run_submodule_sync(&plan.steps[1], &Cancel::default()).is_err());
    assert_eq!(subjects(&bare(&remotes, "app")), before);
}

#[test]
fn a_cancelled_sync_cannot_publish_or_advance_its_parent() {
    let (remotes, app, sub) = nested();
    save(&sub, "b.txt", "new\n");
    let plan = preview(&app);
    let cancel = Cancel::default();
    assert!(cancel.request());
    assert!(plan.verify(&cancel).is_err());
    assert!(run_submodule_sync(&plan.steps[0], &cancel).is_err());
    assert!(run_submodule_sync(&plan.steps[1], &Cancel::default()).is_err());
    assert_eq!(subjects(&bare(&remotes, "libs")), ["b.txt: initial"]);
    assert_eq!(git(&app, &["log", "-1", "--format=%s"]), "Add libs");
}

#[test]
fn an_external_push_or_a_switch_to_the_same_commit_requires_review() {
    let (_remotes, app, sub) = nested();
    save(&sub, "b.txt", "new\n");
    let plan = preview(&app);
    push(&sub).unwrap();
    assert!(plan.verify(&Cancel::default()).is_err());
    let rest = preview(&app);
    git(&sub, &["switch", "-qc", "other"]);
    assert!(run_submodule_sync(&rest.steps[0], &Cancel::default()).is_err());
    assert_eq!(git(&app, &["log", "-1", "--format=%s"]), "Add libs");
}

#[test]
fn only_the_reviewed_remote_branch_receives_commits() {
    let (remotes, app, sub) = nested();
    let remote = bare(&remotes, "libs");
    git(&sub, &["switch", "-c", "private"]);
    save(&sub, "private.txt", "keep here\n");
    git(&sub, &["switch", "main"]);
    git(
        &sub,
        &[
            "config",
            "remote.origin.push",
            "refs/heads/private:refs/heads/private",
        ],
    );
    save(&sub, "b.txt", "new\n");
    let plan = preview(&app);
    assert_eq!(plan.steps[0].review().remote().name, "origin");
    assert_eq!(plan.steps[0].review().remote_branch(), "main");
    run_all(&plan);
    assert_eq!(
        git(&remote, &["branch", "--format=%(refname:short)"]),
        "main"
    );
    assert_eq!(
        git(&remote, &["rev-parse", "main"]),
        git(&sub, &["rev-parse", "HEAD"])
    );
}

#[test]
fn smart_sync_uses_the_reviewed_parent_fork_and_stops_after_a_change() {
    let (remotes, app, sub) = nested();
    let original = git(&app, &["rev-parse", "origin/main"]);
    let fork = remotes.path().join("personal.git");
    git(&app, &["init", "--bare", "-q", fork.to_str().unwrap()]);
    git(&app, &["remote", "add", "team", fork.to_str().unwrap()]);
    git(&app, &["push", "team", "main:review"]);
    let remote = gitok_core::remotes(&app)
        .unwrap()
        .into_iter()
        .find(|r| r.name == "team")
        .unwrap();
    let source = common::status(&app).branch.push_target().unwrap();
    let (target, _) = source.for_remote(&app, &remote, "review").unwrap();
    gitok_core::set_push_choice(&app, &target, true).unwrap();
    save(&sub, "b.txt", "pointer update\n");
    let plan = preview(&app);
    let parent = plan.steps.last().unwrap().review();
    assert_eq!(parent.remote().name, "team");
    assert_eq!(parent.remote_branch(), "review");
    git(
        &app,
        &["config", "remote.team.pushurl", &remotes.url("app")],
    );
    assert!(plan.verify(&Cancel::default()).is_err());
    assert_eq!(git(&fork, &["rev-parse", "review"]), original);
    git(&app, &["config", "--unset", "remote.team.pushurl"]);
    run_all(&preview(&app));
    assert_eq!(
        git(&fork, &["rev-parse", "review"]),
        git(&app, &["rev-parse", "HEAD"])
    );
    assert_eq!(git(&app, &["rev-parse", "origin/main"]), original);
    assert_eq!(
        common::status(&app).branch.upstream.as_deref(),
        Some("origin/main")
    );
    assert!(preview(&app).is_empty());
}

#[test]
fn workspace_preview_limits_writes_to_selection_and_resumes_after_partial_failure() {
    use gitok_core::plan_workspace_sync;
    let (remotes, app, sub) = nested();
    let peers = Remotes::new(&["docs"]);
    let (other, docs) = peers.pair("docs");
    save(&other, "outside", "unselected");
    save(&docs, "local", "selected");
    std::fs::write(sub.join("b.txt"), "ready").unwrap();
    git(&sub, &["add", "b.txt"]);
    std::fs::write(sub.join("b.txt"), "private").unwrap();
    std::fs::write(app.join("private"), "outside list").unwrap();
    git(&app, &["add", "private"]);
    let staged = git(&app, &["write-tree"]);
    let before = git(&app, &["rev-parse", "HEAD"]);
    let outside = git(&other, &["show-ref"]);
    let chosen = [app.clone(), docs.clone(), sub.clone()];
    let commit = std::slice::from_ref(&sub);
    let first = plan_workspace_sync(&chosen, commit).unwrap();
    assert!(matches!(&first.steps[..], [SyncStep::CommitStaged {repo,..}] if repo == &sub));
    assert_eq!(git(&app, &["write-tree"]), staged);
    first.verify(&Cancel::default()).unwrap();
    run_submodule_sync(&first.steps[0], &Cancel::default()).unwrap();
    assert_eq!(git(&sub, &["show", "HEAD:b.txt"]), "ready");
    assert_eq!(std::fs::read(sub.join("b.txt")).unwrap(), b"private");
    let second = plan_workspace_sync(&chosen, commit).unwrap();
    assert_eq!(second.steps.len(), 4);
    assert_eq!(second.steps[0].repo(), sub);
    assert!(matches!(&second.steps[1], SyncStep::CommitPointers {repo,..} if repo == &app));
    let hook = app.join(".git/hooks/pre-commit");
    common::hook(&hook, "exit 1");
    second.verify(&Cancel::default()).unwrap();
    run_submodule_sync(&second.steps[0], &Cancel::default()).unwrap();
    assert!(run_submodule_sync(&second.steps[1], &Cancel::default()).is_err());
    assert_eq!(git(&app, &["rev-parse", "HEAD"]), before);
    std::fs::remove_file(hook).unwrap();
    let resume = plan_workspace_sync(&chosen, commit).unwrap();
    assert_eq!(resume.steps.len(), 3);
    assert!(resume.steps.iter().all(|s| s.repo() != sub));
    for step in &resume.steps {
        run_submodule_sync(step, &Cancel::default()).unwrap();
    }
    assert_eq!(git(&app, &["diff", "--cached", "--name-only"]), "private");
    assert_eq!(
        git(&bare(&remotes, "app"), &["rev-parse", "main:libs"]),
        git(&sub, &["rev-parse", "HEAD"])
    );
    assert_eq!(git(&other, &["show-ref"]), outside);
    assert!(plan_workspace_sync(&chosen, commit).unwrap().is_empty());
}

#[test]
fn workspace_pull_rechecks_the_reviewed_upstream_before_fast_forwarding() {
    use gitok_core::plan_workspace_sync;
    let remote = Remotes::new(&["app"]);
    let (author, local) = remote.pair("app");
    let paths = std::slice::from_ref(&local);
    let before = git(&local, &["rev-parse", "HEAD"]);
    save(&author, "first", "one");
    push(&author).unwrap();
    common::fetch(&local).unwrap();
    let preview = plan_workspace_sync(paths, &[]).unwrap();
    assert!(matches!(&preview.steps[..], [SyncStep::Pull { .. }]));
    save(&author, "second", "two");
    push(&author).unwrap();
    assert!(run_submodule_sync(&preview.steps[0], &Cancel::default()).is_err());
    assert_eq!(git(&local, &["rev-parse", "HEAD"]), before);
    let next = plan_workspace_sync(paths, &[]).unwrap();
    next.verify(&Cancel::default()).unwrap();
    std::fs::write(local.join("keep"), "staged").unwrap();
    git(&local, &["add", "keep"]);
    assert!(run_submodule_sync(&next.steps[0], &Cancel::default()).is_err());
    assert_eq!(git(&local, &["rev-parse", "HEAD"]), before);
    assert_eq!(git(&local, &["show", ":keep"]), "staged");
    git(&local, &["restore", "--staged", "keep"]);
    run_submodule_sync(&next.steps[0], &Cancel::default()).unwrap();
    assert_eq!(
        git(&local, &["rev-parse", "HEAD"]),
        git(&author, &["rev-parse", "HEAD"])
    );
    assert!(plan_workspace_sync(paths, &[]).unwrap().is_empty());
}

#[test]
fn interrupted_child_push_is_verified_before_reviewing_remaining_steps() {
    for accepted in [false, true] {
        let (remotes, app, sub) = nested();
        save(&sub, "b.txt", "pending\n");
        let remote = bare(&remotes, "libs");
        let original = git(&app, &["rev-parse", "HEAD"]);
        let plan = preview(&app);
        let target = plan.steps[0].push_target().unwrap();
        let saved = gitok_core::PushCheckpoint::capture(&target).unwrap();
        if accepted {
            // Server menerima commit tanpa memperbarui tracking ref lokal.
            remotes.accept_main("libs", &sub);
        }
        assert!(run_submodule_sync(&plan.steps[1], &Cancel::default()).is_err());
        let offline = remote.with_extension("offline");
        std::fs::rename(&remote, &offline).unwrap();
        let mut rest = preview(&app);
        assert!(rest.recheck_push(&sub, &saved).is_err());
        std::fs::rename(offline, &remote).unwrap();
        assert_eq!(git(&app, &["rev-parse", "HEAD"]), original);
        assert_eq!(
            git(&sub, &["rev-parse", "origin/main"]),
            git(&sub, &["rev-parse", "HEAD^"])
        );
        let mut rest = preview(&app);
        assert_eq!(
            rest.recheck_push(&sub, &saved).unwrap().unwrap().1,
            if accepted {
                PushReceipt::Found
            } else {
                PushReceipt::Missing
            }
        );
        assert_eq!(rest.steps.len(), if accepted { 2 } else { 3 });
        assert_eq!(git(&app, &["rev-parse", "HEAD"]), original);
        assert_eq!(rest.steps[0].repo() == sub, !accepted);
        run_all(&rest);
        assert_eq!(git(&app, &["rev-parse", "HEAD:libs"]), target.commit);
        assert_eq!(git(&remote, &["rev-parse", "main"]), target.commit);
    }
}

#[test]
fn late_receipt_cancels_the_reviewed_retry_and_a_lost_remote_blocks_the_pointer() {
    let (remotes, app, sub) = nested();
    save(&sub, "b.txt", "pending\n");
    let original = git(&app, &["rev-parse", "HEAD"]);
    let remote = bare(&remotes, "libs");
    let mut plan = preview(&app);
    let target = plan.steps[0].push_target().unwrap();
    let saved = gitok_core::PushCheckpoint::capture(&target).unwrap();
    assert_eq!(
        plan.recheck_push(&sub, &saved).unwrap().unwrap().1,
        PushReceipt::Missing
    );
    remotes.accept_main("libs", &sub);
    assert!(run_submodule_sync(&plan.steps[0], &Cancel::default()).is_err());
    assert!(run_submodule_sync(&plan.steps[1], &Cancel::default()).is_err());
    let mut rest = preview(&app);
    assert_eq!(
        rest.recheck_push(&sub, &saved).unwrap(),
        Some((target, PushReceipt::Found))
    );
    assert_eq!(rest.steps.len(), 2);
    rest.verify(&Cancel::default()).unwrap();
    std::fs::rename(&remote, remote.with_extension("offline")).unwrap();
    assert!(run_submodule_sync(&rest.steps[0], &Cancel::default()).is_err());
    assert_eq!(git(&app, &["rev-parse", "HEAD"]), original);
    assert!(git(&app, &["diff", "--cached", "--name-only"]).is_empty());
}

#[test]
fn a_confirmed_child_with_current_tracking_still_requires_the_remote_before_commit() {
    let (remotes, app, sub) = nested();
    save(&sub, "b.txt", "pending\n");
    let original = git(&app, &["rev-parse", "HEAD"]);
    let target = preview(&app).steps[0].push_target().unwrap();
    let saved = gitok_core::PushCheckpoint::capture(&target).unwrap();
    push(&sub).unwrap();
    assert_eq!(git(&sub, &["rev-parse", "origin/main"]), target.commit);
    let mut rest = preview(&app);
    assert_eq!(rest.steps.len(), 2);
    assert_eq!(
        rest.recheck_push(&sub, &saved).unwrap(),
        Some((target, PushReceipt::Found))
    );
    rest.verify(&Cancel::default()).unwrap();
    let remote = bare(&remotes, "libs");
    std::fs::rename(&remote, remote.with_extension("offline")).unwrap();
    assert!(run_submodule_sync(&rest.steps[0], &Cancel::default()).is_err());
    assert_eq!(git(&app, &["rev-parse", "HEAD"]), original);
    assert!(git(&app, &["diff", "--cached", "--name-only"]).is_empty());
}
