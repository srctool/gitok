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
}
