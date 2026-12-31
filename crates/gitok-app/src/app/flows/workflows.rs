use super::*;
use gitok_core::{GraphFilter, git_tools::ACTIONLINT};

pub(super) async fn check(flow: &mut Flow<'_>, repos: &Repos) {
    let repo = repos.beside("local-workflows");
    let remote = repos.beside("workflow-remote");
    let marker = repos.beside("bin/workflow-probe");
    fs::create_dir(&repo).unwrap();
    fs::create_dir(&remote).unwrap();
    git(&remote, &["init", "--bare", "-q"]);
    git(&repo, &["init", "-qb", "main"]);
    save(
        &repo,
        "gitok.jsonc",
        r#"{"schema_version":1,"recommended_tools":["actionlint"]}"#,
    );
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&repo, &["push", "-qu", "origin", "main"]);
    fs::create_dir_all(repo.join(".github/workflows")).unwrap();
    let file = ".github/workflows/check.yml";
    save(
        &repo,
        file,
        "on: push\njobs:\n  demo:\n    runs-on: ubuntu-latest\n    steps:\n      - bogus: invalid\n",
    );
    fs::write(repo.join(file), "working tree only").unwrap();
    let tip = head(&repo);
    let refs = git(&repo, &["show-ref"]);
    flow.open_project(&repo).await;
    deployment_profiles(flow, &repo).await;
    let tools = flow.with(|app, w, cx| {
        app.open_settings(cx);
        app.git_tools(w, cx).unwrap()
    });
    let wait = async |flow: &mut Flow<'_>| {
        let start = Instant::now();
        while !flow.with_window(|_, cx| tools.read(cx).ready()) {
            if start.elapsed() > PATIENCE {
                check::fail("Git Tools timed out");
            }
            flow.pause(PAUSE).await;
        }
        flow.draw();
    };
    wait(flow).await;
    let disabled = flow.with(|app, _, _| app.settings.tool(&repo, ACTIONLINT).is_none());
    flow.check(
        "a recommendation never probes or enables actionlint",
        disabled && !marker.exists(),
        disabled,
    );
    flow.with_window(|_, cx| tools.update(cx, |v, cx| v.confirm_install(true, cx)));
    flow.draw();
    flow.with_window(|_, cx| tools.update(cx, |v, cx| v.confirm_install(false, cx)));
    let cancelled = !marker.exists() && flow.with_window(|_, cx| tools.read(cx).ready());
    flow.check(
        "cancel installation leaves checks off",
        cancelled,
        "unexpected task",
    );
    flow.with_window(|_, cx| tools.update(cx, |v, cx| v.refresh(true, false, cx)));
    wait(flow).await;
    let disabled = flow.with(|app, _, _| app.settings.tool(&repo, ACTIONLINT).is_none());
    flow.check(
        "checking the installation requires separate activation",
        disabled && marker.exists(),
        disabled,
    );
    flow.with_window(|w, cx| {
        tools.update(cx, |v, cx| v.toggle(true, cx));
        w.close_dialog(cx);
    });
    flow.with(|app, _, cx| {
        app.close_settings(cx);
        app.show_page(Page::History, cx);
        app.filter_graph(Some(GraphFilter::Outgoing), cx);
    });
    flow.listed().await;
    flow.draw();
    let panel = flow.with(|app, w, cx| app.workflows(w, cx).unwrap());
    let start = Instant::now();
    let valid = loop {
        let ready = flow.with_window(|_, cx| {
            panel.read(cx).result.as_ref().map(|r| match r {
                Ok(report) => {
                    report.range.after().oid == tip
                        && report.files.len() == 1
                        && report.files[0]
                            .findings
                            .first()
                            .is_some_and(|e| e.line == 6)
                }
                Err(e) => check::fail(e),
            })
        });
        if let Some(result) = ready {
            break result;
        }
        if start.elapsed() > PATIENCE {
            check::fail("Workflow checks timed out");
        }
        flow.pause(PAUSE).await;
    };
    flow.draw();
    flow.check("workflow findings come from the outgoing tip", valid, valid);
    flow.with_window(|w, cx| panel.update(cx, |p, cx| p.open(0, w, cx)));
    flow.idle().await;
    let opened=flow.with(|app,_,_|{
        app.navigation.tab().file.as_ref().is_some_and(|f|{
            f.change.path==Path::new(file)
                && matches!(&f.source,super::super::diff::Source::Compare(pair) if pair.after().oid==tip)
        })
    });
    flow.check(
        "the finding opens the fixed diff without a push",
        opened && git(&repo, &["show-ref"]) == refs,
        opened,
    );
    flow.with(|app, _, cx| app.close_file(cx));
    let program = marker.with_file_name(format!("actionlint{}", env::consts::EXE_SUFFIX));
    let hidden = marker.with_file_name("tool-hidden");
    fs::rename(&program, &hidden).unwrap();
    let target = flow.status(&repo).branch.push_target().unwrap();
    let missing = gitok_core::workflows::check(&repo, &target, &program).is_err();
    flow.check(
        "an unavailable tool leaves the worktree and refs alone",
        missing && head(&repo) == tip && git(&repo, &["show-ref"]) == refs,
        missing,
    );
    fs::rename(&hidden, &program).unwrap();
    flow.with_window(|_, cx| tools.update(cx, |v, cx| v.toggle(false, cx)));
    let off = flow.with(|app, _, _| app.settings.tool(&repo, ACTIONLINT).is_none());
    flow.check(
        "disabling keeps the installed executable",
        off && program.exists(),
        off,
    );
    // Use the same Git Tools dialog and local-only activation boundary.
    use gitok_core::git_tools::{SIZER, Tool};
    flow.with_window(|_, cx| tools.update(cx, |v, cx| v.select(Tool::Sizer, cx)));
    wait(flow).await;
    let off = flow.with(|app, _, _| app.settings.tool(&repo, SIZER).is_none());
    flow.check("checking git-sizer never enables analysis", off, off);
    if gitok_core::find_program(SIZER).is_some() {
        flow.with_window(|_, cx| tools.update(cx, |v, cx| v.toggle(true, cx)));
        let program = flow.with(|app, _, _| app.settings.tool(&repo, SIZER).unwrap().to_owned());
        let panel = flow.with(|app, w, cx| app.show_health(w, cx).unwrap());
        flow.draw();
        let idle = flow.with_window(|_, cx| {
            !panel.read(cx).analyzing() && panel.read(cx).size_lines().is_none()
        });
        flow.check(
            "opening Repository Health does not run git-sizer",
            idle,
            idle,
        );
        let stopped = flow.with_window(|_, cx| {
            panel.update(cx, |p, cx| {
                p.analyze(repo.clone(), program.clone(), cx);
                let started = p.analyzing();
                p.stop_analysis(cx);
                started && !p.analyzing() && p.size_lines().is_none()
            })
        });
        flow.check("cancel clears a running analysis", stopped, stopped);
        flow.with_window(|_, cx| {
            panel.update(cx, |p, cx| p.analyze(repo.clone(), program.clone(), cx))
        });
        let start = Instant::now();
        while flow.with_window(|_, cx| panel.read(cx).analyzing()) {
            if start.elapsed() > PATIENCE {
                check::fail("git-sizer timed out");
            }
            flow.pause(PAUSE).await;
        }
        flow.draw();
        let lines = flow.with_window(|_, cx| panel.read(cx).size_lines().unwrap().join(" "));
        flow.check(
            "repository size identifies a committed blob without changing refs",
            lines.contains("Largest blob")
                && lines.contains(file)
                && git(&repo, &["show-ref"]) == refs,
            &lines,
        );
        flow.with_window(|_, cx| tools.update(cx, |v, cx| v.toggle(false, cx)));
        flow.draw();
        let disabled = flow.with_window(|w, cx| {
            let off = panel.update(cx, |p, cx| {
                p.analyze(repo.clone(), program, cx);
                !p.analyzing() && p.size_lines().is_none()
            });
            w.close_dialog(cx);
            off
        });
        flow.check(
            "disabling git-sizer hides its report and prevents another run",
            disabled,
            disabled,
        );
    }
    flow.open_project(&repos.root).await;
    if let Some(program) = gitok_core::find_program("git-absorb") {
        suggest_fixups(flow, repos, &program).await;
        flow.open_project(&repos.root).await;
    }
    if let Some(program) = gitok_core::find_program("betterleaks") {
        scan_secrets(flow, repos, &program).await;
        flow.open_project(&repos.root).await;
    }
    if let Some(program) = gitok_core::find_program("difft") {
        structural_diff(flow, repos, &program).await;
    }
}

async fn deployment_profiles(flow: &mut Flow<'_>, repo: &Path) {
    use gitok_core::git_tools::{FTP, Tool, deployment::Transport};
    let editor = flow.with(|app, w, cx| {
        app.open_settings(cx);
        app.edit_destinations(w, cx).unwrap()
    });
    flow.draw();
    let saved =
        |flow: &mut Flow<'_>| flow.with(|app, _, _| app.settings.destinations(repo).to_vec());
    flow.with_window(|w, cx| {
        editor.update(cx, |v, cx| {
            v.fill(["Staging", "preview.example.org", "2222", "/web"], w, cx);
            v.submit(false, w, cx);
        })
    });
    flow.draw();
    let profiles = saved(flow);
    flow.check(
        "profile defaults to SFTP without activating git-ftp",
        profiles.len() == 1
            && profiles[0].transport() == Transport::Sftp
            && profiles[0].port().unwrap().get() == 2222,
        profiles.len(),
    );
    flow.with_window(|w, cx| {
        editor.update(cx, |v, cx| {
            v.select(Some(0), w, cx);
            v.fill(["Production", "live.example.org", "", "/public"], w, cx);
            v.choose_transport(Transport::PlainFtp, cx);
            v.submit(false, w, cx);
        })
    });
    flow.draw();
    let current = saved(flow);
    flow.check(
        "plain FTP requires explicit approval",
        current == profiles,
        "profile changed",
    );
    flow.with_window(|w, cx| {
        editor.update(cx, |v, cx| {
            v.consent(cx);
            v.submit(false, w, cx);
            v.select(Some(0), w, cx);
            v.fill(["Other", "elsewhere.example.org", "", "/public"], w, cx);
            v.submit(false, w, cx);
        })
    });
    let changed = saved(flow);
    flow.check(
        "editing replaces the destination and clears FTP consent",
        changed.len() == 1
            && changed[0].name() == "Production"
            && changed[0].transport() == Transport::PlainFtp,
        changed.len(),
    );
    flow.with_window(|w, cx| editor.update(cx, |v, cx| v.submit(true, w, cx)));
    flow.draw();
    let current = saved(flow);
    flow.check(
        "removal requires confirmation",
        current == changed,
        "profile lost",
    );
    flow.with_window(|w, cx| {
        editor.update(cx, |v, cx| v.submit(true, w, cx));
        w.close_dialog(cx);
    });
    let off = flow.with(|app, _, _| app.settings.tool(repo, FTP).is_none());
    let current = saved(flow);
    flow.check(
        "profile removal leaves the tool off",
        current.is_empty() && off,
        off,
    );
    if gitok_core::find_program(FTP).is_some() {
        let tools = flow.with(|app, w, cx| app.git_tools(w, cx).unwrap());
        for select in [true, false] {
            let start = Instant::now();
            while !flow.with_window(|_, cx| tools.read(cx).ready()) {
                if start.elapsed() > PATIENCE {
                    check::fail("git-ftp check timed out");
                }
                flow.pause(PAUSE).await;
            }
            if select {
                flow.with_window(|_, cx| tools.update(cx, |v, cx| v.select(Tool::Ftp, cx)));
            }
        }
        flow.draw();
        let off = flow.with(|app, _, _| app.settings.tool(repo, FTP).is_none());
        flow.with_window(|_, cx| tools.update(cx, |v, cx| v.toggle(true, cx)));
        let on = flow.with(|app, w, cx| {
            w.close_dialog(cx);
            app.settings.tool(repo, FTP).is_some() && !app.can_preview_deployment()
        });
        let view = flow.with(|app, w, cx| {
            app.settings
                .save_destinations(repo, &[], changed.clone())
                .unwrap();
            app.preview_deployment(w, cx).unwrap()
        });
        flow.draw();
        flow.with_window(|_, cx| {
            view.update(cx, |v, cx| {
                v.mode(true, cx);
                v.start(cx);
            })
        });
        let start = Instant::now();
        while flow.with_window(|_, cx| view.read(cx).result.is_none()) {
            if start.elapsed() > PATIENCE {
                check::fail("deployment preview timed out");
            }
            flow.pause(PAUSE).await;
        }
        flow.draw();
        let result = flow.with_window(|_, cx| view.read(cx).result.clone().unwrap());
        let id = head(repo);
        flow.check(
            "first upload previews only committed paths for the selected profile",
            result.as_ref().is_ok_and(|p| {
                p.destination == changed[0]
                    && p.revision == id
                    && p.previous.is_none()
                    && p.deletions.is_empty()
                    && p.uploads == [".github/workflows/check.yml", "gitok.jsonc"]
            }),
            format!("{result:?}"),
        );
        flow.with_window(|_, cx| view.update(cx, |v, cx| v.review(true, cx)));
        flow.draw();
        let confirming = flow.with_window(|_, cx| view.read(cx).confirming);
        let choices =
            flow.with_window(|w, cx| view.update(cx, |v, cx| v.check_login_options(w, cx)));
        flow.check("deployment login defaults to one use and switching to .netrc discards typed credentials",choices,choices);
        flow.with_window(|_, cx| view.update(cx, |v, cx| v.review(false, cx)));
        let cancelled =
            flow.with_window(|_, cx| !view.read(cx).confirming && view.read(cx).outcome.is_none());
        let idle = flow.with(|app, _, _| {
            !app.deploying && app.settings.deployment_result(repo, &changed[0]).is_none()
        });
        flow.check(
            "cancelled review leaves no pending transfer or result",
            confirming && cancelled && idle,
            idle,
        );
        let saved_login =
            gitok_core::git_tools::deployment::Credentials::password("preview", "fixture").unwrap();
        flow.with(|app, _, _| {
            app.project
                .deploy_logins
                .remember(repo, &changed[0], saved_login.clone())
        });
        flow.draw();
        flow.with_window(|_, cx| view.update(cx, |v, cx| v.forget_login(cx)));
        let forgotten =
            flow.with(|app, _, _| app.project.deploy_logins.get(repo, &changed[0]).is_none());
        flow.check(
            "forget login clears this profile without a transfer",
            forgotten,
            forgotten,
        );
        flow.with(|app, _, _| {
            app.project
                .deploy_logins
                .remember(repo, &changed[0], saved_login)
        });
        let blocked = flow.with_window(|w, cx| {
            tools.update(cx, |v, cx| v.toggle(false, cx));
            view.update(cx, |v, cx| v.review(true, cx));
            let blocked = !view.read(cx).confirming;
            w.close_dialog(cx);
            blocked
        });
        flow.check(
            "disabling git-ftp prevents confirmation of an open preview",
            blocked,
            blocked,
        );
        let disabled = flow.with(|app, w, cx| {
            let off = app.settings.tool(repo, FTP).is_none()
                && app.preview_deployment(w, cx).is_none()
                && app.project.deploy_logins.get(repo, &changed[0]).is_none();
            app.settings
                .save_destinations(repo, &changed, Vec::new())
                .unwrap();
            off
        });
        flow.check(
            "git-ftp check, activation and deactivation are separate",
            off && on && disabled,
            on,
        );
    }
    flow.with(|app, _, cx| app.close_settings(cx));
}

async fn suggest_fixups(flow: &mut Flow<'_>, repos: &Repos, program: &Path) {
    use gitok_core::git_tools::ABSORB;
    let repo = repos.beside("preview fixups");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "base", "start\n");
    save(&repo, "note", "before\n");
    let target = git(&repo, &["rev-parse", "HEAD"]);
    save(&repo, "other", "another commit\n");
    let head = git(&repo, &["rev-parse", "HEAD"]);
    fs::write(repo.join("note"), "after\n").unwrap();
    git(&repo, &["add", "note"]);
    let tree = git(&repo, &["write-tree"]);
    flow.open_project(&repo).await;
    let disabled = flow.with(|app, w, cx| app.suggest_fixups(w, cx).is_none());
    flow.check("fixups require repo activation", disabled, disabled);
    for confirm in [false, true] {
        let dialog = flow.with(|app, w, cx| {
            app.settings.set_tool(&repo, ABSORB, Some(program)).unwrap();
            app.suggest_fixups(w, cx).unwrap()
        });
        let start = Instant::now();
        while flow.with_window(|_, cx| dialog.read(cx).result.is_none())
            && start.elapsed() < PATIENCE
        {
            flow.pause(PAUSE).await;
        }
        flow.draw();
        let problem = flow.with_window(|_, cx| match &dialog.read(cx).result {
            Some(Ok(plan))
                if plan.suggestions().len() == 1 && plan.suggestions()[0].target == target =>
            {
                None
            }
            Some(Err(error)) => Some(error.clone()),
            _ => Some("Missing match for note".into()),
        });
        flow.check(
            "fixup preview pins the target and leaves HEAD untouched",
            problem.is_none() && git(&repo, &["rev-parse", "HEAD"]) == head,
            problem.as_deref().unwrap_or("HEAD changed"),
        );
        if problem.is_some() {
            return;
        }
        if !confirm {
            flow.with(|app, _, _| app.settings.set_tool(&repo, ABSORB, None).unwrap());
            flow.with_window(|w, cx| {
                dialog.update(cx, |v, cx| {
                    v.submit(w, cx);
                    v.close(w, cx)
                })
            });
            flow.idle().await;
            let unchanged =
                git(&repo, &["rev-parse", "HEAD"]) == head && git(&repo, &["write-tree"]) == tree;
            flow.check(
                "disabling git-absorb invalidates the open review",
                unchanged,
                unchanged,
            );
        } else {
            flow.with_window(|w, cx| dialog.update(cx, |v, cx| v.submit(w, cx)));
        }
    }
    flow.idle().await;
    let error = flow.error();
    let created = git(&repo, &["log", "-1", "--format=%s"]) == format!("fixup! {target}")
        && git(&repo, &["rev-parse", "HEAD^"]) == head
        && git(&repo, &["write-tree"]) == tree;
    flow.check("confirmation commits without rebasing", created, error);
    if !created {
        return;
    }
    let view = flow.with(|app, w, cx| {
        let (tip, base) = app.fixup_reviews.get(&repo).unwrap().clone();
        assert_eq!(tip, git(&repo, &["rev-parse", "HEAD"]));
        app.open_history_preview(gitok_core::Operation::Rebase, Some(base), w, cx);
        app.replay_dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .unwrap()
    });
    let start = Instant::now();
    while flow.with_window(|_, cx| view.read(cx).plan.is_none()) && start.elapsed() < PATIENCE {
        flow.pause(PAUSE).await;
    }
    flow.draw();
    let paired = flow.with_window(|w, cx| {
        let paired = view.read(cx).order == [0, 2, 1];
        w.close_dialog(cx);
        paired
    });
    flow.check(
        "Autosquash separately previews the fixup next to its target",
        paired && git(&repo, &["rev-parse", "HEAD^"]) == head,
        paired,
    );
    flow.with(|app, _, _| app.settings.set_tool(&repo, ABSORB, None).unwrap());
}

async fn scan_secrets(flow: &mut Flow<'_>, repos: &Repos, program: &Path) {
    use gitok_core::git_tools::BETTERLEAKS;
    let repo = repos.beside("scan local only");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    save(&repo, "note", "initial\n");
    let value = format!("password = \"{}{}\"\n", "X1qR4cXC", "vAO1V5M8qZ23");
    fs::write(repo.join("note"), &value).unwrap();
    git(&repo, &["add", "note"]);
    fs::write(repo.join("note"), "working copy\n").unwrap();
    let tree = git(&repo, &["write-tree"]);
    flow.open_project(&repo).await;
    let old = flow.with(|app, _, _| app.settings.agent());
    flow.with(|app, _, _| {
        app.settings
            .set_tool(&repo, BETTERLEAKS, Some(program))
            .unwrap();
        app.settings.set_agent(Some(Agent::Claude)).unwrap();
    });
    let dialog = flow.with(|app, window, cx| {
        app.scan_staged([repo.clone(), repos.root.clone()].into(), window, cx)
            .unwrap()
    });
    let start = Instant::now();
    while flow.with_window(|_, cx| dialog.read(cx).reports.len() + dialog.read(cx).disabled < 2)
        && start.elapsed() < PATIENCE
    {
        flow.pause(PAUSE).await;
    }
    flow.draw();
    let shown = flow.with_window(|w, cx| {
        let v = dialog.read(cx);
        let ok = v.disabled == 1
            && v.reports.len() == 1
            && v.reports[0].1.as_ref().is_ok_and(|r| {
                r.findings.len() == 1
                    && r.findings[0].kind == "Password"
                    && r.findings[0].path == Path::new("note")
            });
        w.close_dialog(cx);
        ok
    });
    flow.check(
        "a staged scan respects per-repository consent and ignores working edits",
        shown,
        shown,
    );
    drop(dialog);
    flow.pause(Duration::from_millis(350)).await;
    flow.write(&repo, "preserve this draft");
    flow.agent_answers(Duration::ZERO, 0, "OK");
    flow.with(|app, w, cx| app.auto_commit(repo.clone(), Some(Agent::Claude), w, cx));
    flow.idle().await;
    let error = flow.error();
    let draft = flow.message(&repo);
    let blocked = error.contains("Nothing sent")
        && !error.contains("X1qR4")
        && !flow.agent_has_started()
        && draft == "preserve this draft";
    flow.check(
        "AI Auto Commit blocks a staged secret without disclosing it",
        blocked,
        blocked,
    );
    let review = flow.with(|app, w, cx| {
        app.code_review(w, cx);
        let dialog = app
            .code_review_dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .unwrap();
        dialog.update(cx, |v, cx| v.start(cx));
        dialog
    });
    let start = Instant::now();
    while flow.with_window(|_, cx| review.read(cx).result.is_none()) && start.elapsed() < PATIENCE {
        flow.pause(PAUSE).await;
    }
    flow.draw();
    let stopped = flow.with_window(|w, cx| {
        review.update(cx, |v, cx| {
            v.close(w, cx);
            matches!(v.result.as_ref(), Some(Err(e)) if e.contains("Nothing sent") && !e.contains("X1qR4"))
        })
    });
    let safe = stopped
        && !flow.agent_has_started()
        && git(&repo, &["write-tree"]) == tree
        && fs::read_to_string(repo.join("note")).unwrap() == "working copy\n";
    flow.check(
        "review blocks a secret before sending any changes",
        safe,
        safe,
    );
    flow.with(|app, _, _| {
        app.settings.set_agent(old).unwrap();
        app.settings.set_tool(&repo, BETTERLEAKS, None).unwrap();
    });
}

async fn structural_diff(flow: &mut Flow<'_>, repos: &Repos, program: &Path) {
    use gitok_core::git_tools::DIFFTASTIC;
    let repo = repos.beside("syntax-test");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-qb", "main"]);
    let name = "two words.rs";
    save(&repo, name, "fn main() { f(0); }\n");
    save(&repo, "fallback.unknownext", "before\n");
    save(&repo, "format.rs", "fn example() { f(1); }\n");
    save(&repo, "format.rs", "fn example(){f(1);}\n");
    fs::write(repo.join(name), "fn main() { f(1); }\n").unwrap();
    git(&repo, &["add", name]);
    fs::write(repo.join(name), "fn main(){ f(2); }\n").unwrap();
    fs::write(repo.join("fallback.unknownext"), "after\n").unwrap();
    flow.open_project(&repo).await;
    flow.open_file(Path::new(name));
    let original = |app: &mut Gitok| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| !f.parts.is_empty())
    };
    flow.until("the original Rust diff", original).await;
    let off = flow.with(|app, _, cx| {
        app.toggle_full_screen(cx);
        app.structural_diff(cx);
        let unchanged = !app.navigation.tab().file.as_ref().unwrap().reviewing();
        app.settings
            .set_tool(&repo, DIFFTASTIC, Some(program))
            .unwrap();
        app.structural_diff(cx);
        unchanged
    });
    flow.check("structural diff stays off before consent", off, off);
    flow.until("the Difftastic preview", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| f.syntax_preview().is_some() || !f.parts.is_empty())
    })
    .await;
    flow.draw();
    let protected = flow.with(|app, _, _| {
        let f = app.navigation.tab().file.as_ref().unwrap();
        let target = vec![f.change.clone()];
        let pair = f.syntax_preview().is_some_and(|p| {
            p.language == "Rust"
                && p.rows.len() == 2
                && p.rows[0].text.contains("f(1)")
                && p.rows[1].text.contains("f(2)")
        });
        pair && f.parts.is_empty()
            && [
                Action::Stage(target.clone()),
                Action::Unstage(target.clone()),
                Action::Discard(target),
            ]
            .iter()
            .all(|action| app.refusal_of(&repo, action).is_some())
    });
    flow.check(
        "structural preview compares index to disk and blocks mutations",
        protected,
        protected,
    );
    flow.with(|app, _, cx| app.display_diff(Default::default(), cx));
    flow.until("restored Git hunks", original).await;
    let restored = flow.with(|app, _, cx| {
        let restored = !app.navigation.tab().file.as_ref().unwrap().reviewing();
        app.structural_diff(cx);
        app.toggle_full_screen(cx);
        restored
    });
    flow.until("exiting while Difftastic loads", original).await;
    flow.check(
        "restoring or exiting preserves index and working file",
        restored
            && git(&repo, &["show", ":two words.rs"]) == "fn main() { f(1); }"
            && fs::read_to_string(repo.join(name)).unwrap() == "fn main(){ f(2); }\n",
        restored,
    );
    flow.open_file(Path::new("fallback.unknownext"));
    flow.until("unsupported text file", original).await;
    flow.with(|app, _, cx| {
        app.toggle_full_screen(cx);
        app.structural_diff(cx);
    });
    flow.until("fallback Git diff", original).await;
    let returned = flow.with(|app, _, cx| {
        let fallback = app
            .navigation
            .tab()
            .file
            .as_ref()
            .unwrap()
            .patch_text()
            .is_some_and(|s| s.contains("+after"));

        app.toggle_full_screen(cx);
        fallback
    });
    flow.check(
        "unsupported languages return to the Git diff",
        returned,
        returned,
    );
    let pair = std::sync::Arc::new(gitok_core::Comparison::read(&repo, "HEAD^", "HEAD").unwrap());
    let change = pair.changes(&repo).unwrap().pop().unwrap();
    flow.with(|app, _, cx| {
        app.clear_news();
        app.show_page(Page::History, cx);
        app.open_comparison(
            super::super::compare::Range {
                pair: pair.clone(),
                filter: Default::default(),
            },
            cx,
        );
        app.open_file(Source::Compare(pair), change, cx);
    });
    flow.until("formatting comparison", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| f.patch_text().is_some())
    })
    .await;
    flow.with(|app, _, cx| {
        app.toggle_full_screen(cx);
        app.structural_diff(cx);
    });
    flow.until("syntax-only comparison", |app| {
        app.navigation
            .tab()
            .file
            .as_ref()
            .is_some_and(|f| f.syntax_preview().is_some())
            || app.notice.is_some()
    })
    .await;
    flow.draw();
    let same = flow.with(|app, _, cx| {
        let same = app
            .navigation
            .tab()
            .file
            .as_ref()
            .unwrap()
            .syntax_preview()
            .is_some_and(|p| p.rows.is_empty());
        app.toggle_full_screen(cx);
        app.settings.set_tool(&repo, DIFFTASTIC, None).unwrap();
        same
    });
    flow.check(
        "a revision comparison identifies formatting-only changes",
        same,
        same,
    );
    flow.open_project(&repos.root).await;
}
