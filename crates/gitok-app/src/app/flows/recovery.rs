use std::{fs, path::Path, time::Duration};

use super::{Action, Flow, Page, check, git, head, notice, save, subject};

pub(super) async fn run(flow: &mut Flow<'_>, phase: &str) {
    let root = flow.with(|app, _, _| app.project.root().unwrap().to_owned());
    let auth = root.join("libs/auth");
    match phase {
        "interrupt" => {
            flow.write(&root, "root draft");
            flow.select(&auth);
            fs::write(auth.join("before.txt"), "before exit\n").unwrap();
            flow.reload().await;
            flow.stage(&auth).await;
            flow.write(&auth, "Initial commit message");
            flow.slow_down_by(Duration::from_secs(3), &[" commit --quiet"]);
            flow.with(|app, window, cx| app.commit(window, cx));
            flow.slow_started().await;
            flow.write(&auth, "edited while committing");
            flow.with(|app, _, cx| app.show_page(Page::History, cx));
            flow.draw();
            if flow.with(|app, _, _| app.operations.is_idle()) {
                check::fail("commit finished before interruption");
            }
            fs::write(flow.slow.with_extension("ready"), "ready").unwrap();
            flow.pause(Duration::from_secs(30)).await;
            check::fail("test process did not interrupt Gitok");
        }
        "restore" => {
            let notice = flow.error();
            let restored = flow.with(|app, _, _| {
                app.navigation.repo() == Some(&auth) && app.navigation.page() == Page::History
            });
            flow.check(
                "crash recovery restores the active submodule and History",
                restored,
                &notice,
            );
            let drafts = flow.message(&root) == "root draft"
                && flow.message(&auth) == "edited while committing";
            flow.check(
                "crash recovery keeps drafts edited before and during Commit",
                drafts,
                &notice,
            );
            let status = flow.status(&auth);
            let fresh = git(&auth, &["branch", "--show-current"]) == "after-crash"
                && status.branch.label() == "after-crash"
                && status.branch.oid.as_deref() == Some(head(&auth).as_str())
                && subject(&auth) == "Initial commit message"
                && git(&auth, &["rev-list", "--count", "HEAD"]) == "2"
                && status
                    .staged
                    .iter()
                    .any(|c| c.path == Path::new("external.txt"))
                && status.unstaged.iter().any(|c| c.path == Path::new("a.txt"));
            flow.check(
                "crash recovery uses the current branch, index and worktree",
                fresh,
                &notice,
            );
            flow.check(
                "interrupted Commit is reported without replay",
                notice.contains("Gitok closed during commit")
                    && notice.contains("after-crash")
                    && notice.contains("HEAD changed")
                    && notice.contains("No operation was replayed")
                    && flow.slow_counts() == (1, 1),
                &notice,
            );
            flow.stop_counting();
        }
        "before-push" | "after-push" => {
            flow.select(&root);
            if phase == "before-push" {
                save(&root, "local.txt", "not sent yet\n");
                fs::write(root.join("staged.txt"), "keep staged\n").unwrap();
                git(&root, &["add", "staged.txt"]);
                let fork = root.parent().unwrap().join("core.git");
                git(&root, &["remote", "add", "fork", fork.to_str().unwrap()]);
            }
            flow.reload().await;
            let target = push_target(flow, &root, phase == "after-push");
            fs::write(flow.slow.with_extension("push"), phase).unwrap();
            flow.count_git(&[" push "]);
            flow.with(|app, window, cx| app.act(root.clone(), Action::Push(target), window, cx));
            flow.pause(Duration::from_secs(30)).await;
            check::fail("test process did not interrupt Push");
        }
        "restore-missing" | "restore-found" => {
            let found = phase == "restore-found";
            let target = push_target(flow, &root, found);
            let notice = flow.error();
            if !found {
                let url = git(&root, &["remote", "get-url", "origin"]);
                let fork = git(&root, &["remote", "get-url", "fork"]);
                git(&root, &["remote", "set-url", "origin", &fork]);
                let changed = check_remote(flow).await;
                flow.check(
                    "a changed push URL stays unverified",
                    changed.contains("Push status unknown"),
                    changed,
                );
                git(&root, &["remote", "set-url", "origin", &url]);

                let remote = root.parent().unwrap().join("app.git");
                let offline = remote.with_extension("offline");
                fs::rename(&remote, &offline).unwrap();
                let unavailable = check_remote(flow).await;
                fs::rename(offline, remote).unwrap();
                flow.check(
                    "an offline server stays unverified",
                    unavailable.contains("Push status unknown"),
                    unavailable,
                );
            }
            let result = check_remote(flow).await;
            let blocked =
                flow.with(|app, _, _| app.refusal_of(&root, &Action::Push(target.clone())));
            let expected = if found {
                "Commit found on remote"
            } else {
                "Commit not found"
            };
            let shared = flow.with(|app, _, _| {
                let lines = app.health_lines(&root);
                if found {
                    app.project.problems.for_repo(&root).next().is_none()
                } else {
                    lines.iter().any(|line| line.contains(expected))
                }
            });
            flow.check(
                "Check remote verifies the original Push after restart",
                notice.contains("No operation was replayed")
                    && shared
                    && result.contains(expected)
                    && result.contains(&target.push_config.label().unwrap())
                    && (blocked == Some("Commit already confirmed on the remote")) == found,
                format_args!("{notice} {result} {blocked:?}"),
            );
            let remote = root.parent().unwrap().join("app.git");
            let fork = root.parent().unwrap().join("core.git");
            let intact = head(&remote) == git(&root, &["rev-parse", "HEAD^"])
                && subject(&root) == "Edit local.txt"
                && git(&root, &["diff", "--cached", "--name-only"]) == "staged.txt"
                && (!found || git(&fork, &["rev-parse", "refs/heads/review"]) == head(&root))
                && flow.slow_counts() == (1, 1);
            flow.check(
                "restart never repeats Push or changes HEAD or staging",
                intact,
                result,
            );
            if !found {
                flow.click_control(super::COMPARE_PUSH);
                flow.until("comparison for interrupted Push", |app| {
                    app.navigation
                        .tab()
                        .commit
                        .as_ref()
                        .is_some_and(|c| c.comparison.is_some() && c.details.is_some())
                })
                .await;
            }
            flow.stop_counting();
        }
        "clean" => {
            let notice = flow.error();
            let clean = flow.message(&root).is_empty()
                && flow.message(&auth).is_empty()
                && !notice.contains("Gitok closed during");
            flow.check("a consumed recovery is not repeated", clean, notice);
        }
        _ => check::fail("unknown recovery phase"),
    }
}

fn push_target(flow: &mut Flow<'_>, root: &Path, manual: bool) -> gitok_core::PushTarget {
    let target = flow.status(root).branch.push_target().unwrap();
    if !manual {
        return target;
    }
    let fork = gitok_core::remotes(root)
        .unwrap()
        .into_iter()
        .find(|r| r.name == "fork")
        .unwrap();
    target.for_remote(root, &fork, "review").unwrap().0
}

async fn check_remote(flow: &mut Flow<'_>) -> String {
    flow.draw();
    flow.click_control(super::CHECK_REMOTE);
    let summary = |app: &super::Gitok| {
        let notice::Kind::Operation {
            push: Some(check), ..
        } = &app.notice.as_ref()?.kind
        else {
            return None;
        };
        (!check.checking()).then(|| check.summary())
    };
    flow.until("interrupted Push receipt", |app| summary(app).is_some())
        .await;
    flow.with(|app, _, _| summary(app).unwrap())
}

pub(super) async fn sync_receipts(flow: &mut Flow<'_>, repos: &super::Repos) {
    let child = &repos.auth;
    let parent = &repos.root;
    let remote = repos.beside("auth.git");
    for accepted in [false, true] {
        let phase = if accepted {
            "sync-after"
        } else {
            "sync-before"
        };
        let old = head(parent);
        let published = head(&remote);
        save(child, "receipt.txt", phase);
        flow.reload().await;
        flow.select(child);
        let view = flow.with(|app, window, cx| {
            app.review_sync(parent, window, cx);
            app.sync_dialog.as_ref().unwrap().upgrade().unwrap()
        });
        let report = |flow: &mut Flow<'_>| {
            flow.with_window(|_, cx| {
                view.read(cx)
                    .report()
                    .map(|(done, count, error)| (done, count, error.map(str::to_owned)))
            })
        };
        for pass in 0..3 {
            let start = std::time::Instant::now();
            while report(flow).is_none() && start.elapsed() < super::PATIENCE {
                flow.pause(super::PAUSE).await;
            }
            let preview = report(flow);
            if pass == 1 {
                flow.check("offline child blocks the entire plan",
                    matches!(&preview, Some((0, 0, Some(message))) if message.contains("Push status unknown"))
                        && head(parent) == old,
                    format_args!("{preview:?}"));
                fs::rename(remote.with_extension("offline"), &remote).unwrap();
                flow.with_window(|_, cx| view.update(cx, |dialog, cx| dialog.read_plan(cx)));
                continue;
            }
            let expected = if pass == 2 && accepted { 2 } else { 3 };
            flow.check(
                "review contains only the remaining steps",
                preview == Some((0, expected, None)) && head(parent) == old,
                format_args!("{phase} pass {pass}: {preview:?}"),
            );
            if pass == 0 {
                fs::write(flow.slow.with_extension("push"), phase).unwrap();
                flow.count_git(&["auth ", " push "]);
            } else {
                let listed = flow
                    .with(|app, _, _| app.push_all_targets().iter().any(|(repo, _)| repo == child));
                flow.check(
                    "Push All agrees with the reviewed child receipt",
                    listed != accepted,
                    listed,
                );
            }
            flow.with_window(|window, cx| view.update(cx, |dialog, cx| dialog.submit(window, cx)));
            flow.idle().await;
            let state = report(flow);
            if pass == 0 {
                fs::remove_file(flow.slow.with_extension("push")).unwrap();
                let shared = flow.with(|app, _, _| {
                    app.health_lines(child)
                        .iter()
                        .any(|line| line.contains("origin/main"))
                        && app.project.problems.for_repo(parent).next().is_none()
                });
                flow.check(
                    "interrupted child Push stops before the parent pointer",
                    shared
                        && matches!(&state, Some((0, 3, Some(_))))
                        && head(parent) == old
                        && head(&remote)
                            == if accepted {
                                head(child)
                            } else {
                                published.clone()
                            }
                        && git(child, &["rev-parse", "origin/main"]) == published,
                    format_args!("{state:?}"),
                );
                fs::rename(&remote, remote.with_extension("offline")).unwrap();
                flow.with_window(|_, cx| view.update(cx, |dialog, cx| dialog.read_plan(cx)));
            } else {
                let attempts = if accepted { 1 } else { 2 };
                flow.check(
                    "only a missing child commit is pushed again after approval",
                    state == Some((expected, expected, None))
                        && flow.slow_counts() == (attempts, attempts)
                        && head(&remote) == head(child)
                        && git(parent, &["rev-parse", "HEAD:libs/auth"]) == head(child)
                        && head(&repos.beside("app.git")) == head(parent),
                    format_args!("{state:?}, counts {:?}", flow.slow_counts()),
                );
                flow.stop_counting();
                flow.with_window(|window, cx| {
                    view.update(cx, |dialog, cx| dialog.close(window, cx))
                });
            }
        }
    }
}

pub(super) async fn commit_retry(flow: &mut Flow<'_>, repo: &Path) {
    // Pengaturan dan kunci hanya untuk repo sementara, tanpa memakai agent pengguna.
    let before = head(repo);
    let draft = "Keep this draft until signed";
    let config = |key: &str, value: &str| git(repo, &["config", "--local", key, value]);
    config("user.name", "");
    config("user.email", "signer@example.invalid");
    fs::write(repo.join("work.txt"), "draft\n").unwrap();
    git(repo, &["add", "work.txt"]);
    flow.reload().await;
    flow.write(repo, draft);
    flow.commit().await;
    let error = flow.error();
    let kept = head(repo) == before
        && flow.message(repo) == draft
        && flow.status(repo).staged.len() == 1
        && flow.status(repo).identity.is_none();
    flow.check(
        "missing identity keeps the original draft and index",
        kept && !error.is_empty(),
        error,
    );

    let key = repo.parent().unwrap().join("temporary-commit-key");
    config("user.name", "Test Signer");
    config("gpg.format", "ssh");
    config("commit.gpgsign", "true");
    config("user.signingkey", key.to_str().unwrap());
    flow.reload().await;
    flow.commit().await;
    let error = flow.error();
    let kept = head(repo) == before
        && flow.message(repo) == draft
        && flow.status(repo).staged.len() == 1
        && flow
            .status(repo)
            .identity
            .as_deref()
            .is_some_and(|id| id.contains("Test Signer"));
    flow.check(
        "signing failure keeps the draft and refreshed identity",
        kept && !error.is_empty(),
        error,
    );

    let generated = std::process::Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .status()
        .unwrap();
    assert!(generated.success());
    let allowed = key.with_extension("allowed");
    fs::write(
        &allowed,
        format!(
            "signer@example.invalid {}",
            fs::read_to_string(key.with_extension("pub")).unwrap()
        ),
    )
    .unwrap();
    config("gpg.ssh.allowedSignersFile", allowed.to_str().unwrap());
    super::hook(
        repo,
        "pre-commit",
        "echo updated > hook.txt\ngit add hook.txt\necho staging-changed >&2\nexit 1",
    );
    flow.commit().await;
    let error = flow.error();
    let kept = head(repo) == before
        && flow.message(repo) == draft
        && flow
            .status(repo)
            .staged
            .iter()
            .any(|file| file.path == Path::new("hook.txt"));
    let shared = flow.with(|app, _, _| {
        app.notice
            .as_ref()
            .and_then(notice::Notice::health_summary)
            .is_some_and(|line| app.health_lines(repo).contains(&line))
    });
    flow.check(
        "rejected hook refreshes staging without losing the draft",
        shared && kept && error.contains("staging-changed"),
        error,
    );

    super::hook(repo, "pre-commit", "echo accepted >> .git/hook-runs");
    flow.reload().await;
    flow.count_git(&[" commit --quiet"]);
    flow.commit().await;
    let commit = head(repo);
    let signed = gitok_core::verify_signature(repo, &commit).unwrap();
    let once = git(repo, &["rev-parse", "HEAD^"]) == before
        && subject(repo) == draft
        && git(repo, &["show", "HEAD:hook.txt"]) == "updated"
        && git(repo, &["show", "HEAD:work.txt"]) == "draft"
        && fs::read_to_string(repo.join(".git/hook-runs"))
            .unwrap()
            .lines()
            .count()
            == 1
        && flow.slow_counts() == (1, 1)
        && flow.message(repo).is_empty()
        && flow.status(repo).staged.is_empty();
    let resolved = flow.with(|app, _, _| app.project.problems.for_repo(repo).next().is_none());
    flow.check(
        "one approval runs the hook once and creates one verified SSH-signed commit",
        resolved && once && signed == gitok_core::Signature::Valid,
        format_args!("{signed:?}"),
    );
    flow.stop_counting();
}

pub(super) async fn health(flow: &mut Flow<'_>, repos: &super::Repos) {
    let (first, second) = (&repos.auth, &repos.core_repo);
    let lock = |repo: &Path| super::git_dir(repo).join("index.lock");
    for repo in [first, second] {
        flow.select(repo);
        fs::write(repo.join("health.txt"), "local change\n").unwrap();
        flow.reload().await;
        fs::write(lock(repo), "").unwrap();
        flow.stage(repo).await;
        let shared = flow.with(|app, _, cx| {
            let Some(notice) = app.notice.as_ref() else { return false };
            let Some(line) = notice.health_summary() else { return false };
            let diagnosed = matches!(&notice.kind, notice::Kind::Operation {
                repo: path, diagnosis: Some(d), ..
            } if path == repo && d.repo == *repo && d.issues.contains(&gitok_core::health::Issue::IndexLocked));
            app.notice = None;
            diagnosed
                && app.health_lines(repo).contains(&line)
                && app.health_hint(app.selected_repo().unwrap(), cx).is_some()
        });
        flow.check(
            "Notice, Changes and Repository Health share the failed Stage diagnosis",
            shared,
            repo.display(),
        );
    }

    flow.select(first);
    flow.with(|app, window, cx| {
        app.show_page(Page::Changes, cx);
        app.focus.focus(window, cx);
    });
    flow.pause(Duration::from_millis(350)).await;
    flow.press(super::shortcuts::PALETTE);
    flow.query("Repository Health");
    flow.press("enter");
    flow.draw();
    let heads = [head(first), head(second)];
    flow.count_git(&[" add "]);
    fs::remove_file(lock(first)).unwrap();
    flow.click_control(super::HEALTH_CHECK);
    flow.idle().await;
    let resolved = flow.with(|app, _, _| {
        app.project.problems.for_repo(first).next().is_none()
            && app.project.problems.for_repo(second).count() == 1
    });
    flow.check(
        "Check again clears only the externally resolved lock and never replays Stage",
        resolved
            && flow.slow_counts() == (0, 0)
            && heads == [head(first), head(second)]
            && [first, second]
                .iter()
                .all(|repo| git(repo, &["diff", "--cached", "--name-only"]).is_empty()),
        "unexpected changes after recheck",
    );
    flow.stop_counting();
    flow.click_control(super::HEALTH_REVIEW);
    let selected = flow.with(|app, _, _| {
        app.navigation.repo() == Some(second) && app.navigation.page() == Page::Changes
    });
    let error = flow.error();
    flow.check(
        "Review opens Changes for the remaining repository",
        selected && error.contains("index.lock"),
        error,
    );
    fs::remove_file(lock(second)).unwrap();
    flow.reload().await;

    // Perubahan dari terminal sesudah daftar ditinjau, sebelum worker berjalan.
    flow.count_git(&[" add "]);
    flow.with(|app, window, cx| {
        let files = app
            .selected_repo()
            .unwrap()
            .status()
            .unwrap()
            .unstaged
            .clone();
        fs::write(second.join("external.txt"), "staged elsewhere\n").unwrap();
        git(second, &["add", "external.txt"]);
        app.act_here(Some(Action::Stage(files)), window, cx);
    });
    flow.idle().await;
    let stopped = flow.with(|app, _, _| {
        app.project.problems.for_repo(second).any(|notice| matches!(&notice.kind,
            notice::Kind::Operation {diagnosis:Some(d), ..} if d.outcome==gitok_core::health::Outcome::NotStarted))
    });
    let error = flow.error();
    flow.check(
        "Review uses the ordinary queue and refuses stale staging before writing",
        stopped
            && git(second, &["diff", "--cached", "--name-only"]) == "external.txt"
            && head(second) == heads[1],
        error,
    );
    flow.stop_counting();
    flow.reload().await;
    flow.count_git(&[" add "]);
    flow.stage(second).await;
    let done = flow.with(|app, _, _| app.project.problems.for_repo(second).next().is_none());
    let counts = flow.slow_counts();
    let staged = flow.status(second).staged;
    flow.check(
        "One reviewed retry stages once and reports the actual index",
        done && counts == (1, 1)
            && staged.len() == 2
            && git(second, &["diff", "--cached", "--name-only"]) == "external.txt\nhealth.txt"
            && head(second) == heads[1],
        format_args!("counts {counts:?}, index {staged:?}"),
    );
    flow.stop_counting();

    flow.select(first);
    flow.stage(first).await;
    flow.write(first, "Rejected commit");
    super::hook(first, "pre-commit", "echo rejected-health >&2; exit 1");
    flow.slow_down_by(Duration::from_secs(2), &[" commit --quiet"]);
    flow.with(|app, window, cx| app.commit(window, cx));
    flow.slow_started().await;
    flow.select(second);
    flow.with(|app, _, _| app.notice = Some("Newer message".to_owned().into()));
    flow.slow_finished().await;
    let retained = flow.with(|app, _, _| {
        app.project.problems.for_repo(first).count() == 1
            && app.project.problems.for_repo(second).next().is_none()
    });
    let error = flow.error();
    flow.check(
        "A delayed failure stays in its own repository and preserves newer messages",
        retained && error == "Newer message",
        error,
    );

    flow.select(first);
    flow.slow_down_by(Duration::from_secs(2), &[" commit --quiet"]);
    flow.with(|app, window, cx| app.commit(window, cx));
    flow.slow_started().await;
    let other = repos.beside("friend");
    flow.with(|app, window, cx| app.open(other.clone(), None, window, cx));
    flow.slow_finished().await;
    let clean = flow.with(|app, _, _| {
        app.project.root() == Some(other.as_path())
            && app.project.problems.for_repo(first).next().is_none()
    });
    let error = flow.error();
    flow.check(
        "A delayed failure stays out of a newly opened project",
        clean && !error.contains("rejected-health") && heads[0] == head(first),
        error,
    );
}
