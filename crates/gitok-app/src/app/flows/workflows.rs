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
    if let Some(program) = gitok_core::find_program("difft") {
        structural_diff(flow, repos, &program).await;
    }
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
