mod common;

use common::{Remotes, fetch, git, push, save, write};
use gitok_core::{Cancel, PullStrategy};

#[test]
fn incoming_files_never_replace_private_files() {
    let mut failures = Vec::new();
    for action in [
        "switch",
        "merge",
        "ff",
        "pull-merge",
        "pull-rebase",
        "workspace",
    ] {
        for ignore in ["", ".gitignore", ".git/info/exclude"] {
            let store = Remotes::new(&["app"]);
            let (author, local) = store.pair("app");
            save(&author, "local.txt", "incoming");
            push(&author).unwrap();
            fetch(&local).unwrap();
            git(&local, &["branch", "topic", "origin/main"]);
            if action.starts_with("pull-") {
                save(&local, "other", "mine");
            }
            let source = gitok_core::branches(&local)
                .unwrap()
                .into_iter()
                .find(|b| b.name == "topic" && !b.is_remote)
                .unwrap();
            let plan = (action == "workspace").then(|| {
                gitok_core::plan_workspace_sync(std::slice::from_ref(&local), &[]).unwrap()
            });
            let head = || git(&local, &["rev-parse", "HEAD"]);
            let index = || git(&local, &["write-tree"]);
            let before = (head(), index());
            if !ignore.is_empty() {
                write(&local, ignore, "local.txt\n");
            }
            write(&local, "local.txt", "private");
            let cancel = Cancel::default();
            let result = match action {
                "switch" => gitok_core::switch(&local, &source),
                "merge" => {
                    let preview = gitok_core::preview_merge(&local, &source, "main").unwrap();
                    gitok_core::merge_reviewed(&local, &source, "main", &preview.tips).map(drop)
                }
                "workspace" => {
                    gitok_core::run_submodule_sync(&plan.unwrap().steps[0], &cancel).map(drop)
                }
                _ => {
                    let strategy = match action {
                        "ff" => PullStrategy::FastForward,
                        "pull-merge" => PullStrategy::Merge,
                        _ => PullStrategy::Rebase,
                    };
                    gitok_core::pull(&local, "main", Some(strategy), &cancel).map(drop)
                }
            };
            let error = result.err().map(|e| e.to_string()).unwrap_or_default();
            let content = std::fs::read_to_string(local.join("local.txt")).unwrap_or_default();
            if !error.contains("local.txt") || content != "private" || (head(), index()) != before {
                failures.push(format!("{action} {ignore} {content}: {error}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
