use std::{fs, path::Path, time::Duration};

use super::{Flow, Page, check, git, head, subject};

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
