mod common;
use common::{git, repository, save, write};
use gitok_core::Conflict;
use std::{fs, path::Path, process::Command};

fn conflict() -> tempfile::TempDir {
    let dir = repository(&[("a file", b"base\n"), ("other", b"old")]);
    let repo = dir.path();
    git(repo, &["switch", "-qc", "topic"]);
    save(repo, "a file", "theirs\n");
    git(repo, &["switch", "-q", "main"]);
    save(repo, "a file", "ours\n");
    let result = Command::new("git")
        .current_dir(repo)
        .args(["merge", "topic"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    dir
}

#[test]
fn preview_compares_both_sides_and_only_the_reviewed_file_is_staged() {
    let dir = conflict();
    let repo = dir.path();
    write(repo, "other", "staged");
    git(repo, &["add", "other"]);
    write(repo, "other", "local");
    let target = Path::new("a file");
    let item = Conflict::read(repo, target).unwrap();
    assert_eq!(item.ours(), Some("ours\n"));
    assert_eq!(item.theirs(), Some("theirs\n"));
    assert!(item.working().contains("<<<<<<<"));
    assert!(item.resolve(repo, item.working()).is_err());
    assert!(item.preview("combined\n", false).unwrap().contains("-ours"));
    assert!(
        item.preview("combined\n", true)
            .unwrap()
            .contains("-theirs")
    );
    assert_eq!(item, Conflict::read(repo, target).unwrap());
    item.resolve(repo, "combined\n").unwrap();
    assert_eq!(git(repo, &["show", ":a file"]), "combined");
    assert_eq!(git(repo, &["show", ":other"]), "staged");
    assert_eq!(fs::read(repo.join("other")).unwrap(), b"local");
    assert_eq!(git(repo, &["ls-files", "-u"]), "");
}

#[test]
fn a_late_resolution_cannot_replace_an_external_edit_or_an_already_staged_result() {
    let dir = conflict();
    let repo = dir.path();
    let path = Path::new("a file");
    let item = Conflict::read(repo, path).unwrap();
    write(repo, "a file", "outside");
    assert!(item.resolve(repo, "mine").is_err());
    assert_eq!(fs::read(repo.join(path)).unwrap(), b"outside");
    let item = Conflict::read(repo, path).unwrap();
    git(repo, &["add", "a file"]);
    assert!(item.resolve(repo, "mine").is_err());
    assert_eq!(git(repo, &["show", ":a file"]), "outside");
}

#[test]
fn binary_results_are_rejected_and_windows_line_endings_survive() {
    let dir = conflict();
    let repo = dir.path();
    let path = Path::new("a file");
    write(repo, "a file", b"\0");
    assert!(Conflict::read(repo, path).is_err());
    write(repo, "a file", "ours\r\n");
    let item = Conflict::read(repo, path).unwrap();
    item.resolve(repo, "resolved\n").unwrap();
    assert_eq!(fs::read(repo.join(path)).unwrap(), b"resolved\r\n");
}

#[test]
fn custom_marker_width_does_not_block_longer_markdown_underlines() {
    let dir = conflict();
    let repo = dir.path();
    write(repo, ".gitattributes", "* conflict-marker-size=5\n");
    git(repo, &["checkout", "--conflict=merge", "--", "a file"]);
    let item = Conflict::read(repo, Path::new("a file")).unwrap();
    assert!(item.working().starts_with("<<<<< "));
    assert!(item.preview(item.working(), false).is_err());
    item.resolve(repo, "Heading\n==========\n").unwrap();
}

#[test]
fn rerere_review_and_rejection_leave_rebase_unstaged() {
    let dir = conflict();
    let repo = dir.path();
    git(repo, &["merge", "--abort"]);
    git(repo, &["config", "rerere.enabled", "true"]);
    git(repo, &["config", "rerere.autoupdate", "false"]);
    git(repo, &["switch", "topic"]);
    let rebase = || {
        assert!(
            !Command::new("git")
                .current_dir(repo)
                .args(["rebase", "main"])
                .output()
                .unwrap()
                .status
                .success()
        )
    };
    rebase();
    let path = Path::new("a file");
    let initial = Conflict::read(repo, path).unwrap();
    assert!(initial.recorded_resolution(repo).unwrap().is_none());
    initial.resolve(repo, "approved\n").unwrap();
    git(repo, &["-c", "core.editor=true", "rebase", "--continue"]);
    git(repo, &["switch", "-c", "repeat", "main^"]);
    save(repo, "a file", "theirs\n");
    rebase();
    let conflict = Conflict::read(repo, path).unwrap();
    assert_eq!(conflict.working(), "approved\n");
    git(repo, &["config", "rerere.enabled", "false"]);
    assert!(conflict.recorded_resolution(repo).unwrap().is_none());
    git(repo, &["config", "rerere.enabled", "true"]);
    let proposal = conflict.recorded_resolution(repo).unwrap().unwrap();
    assert!(proposal.markers.contains("<<<<<<<"));
    assert!(
        conflict
            .preview(&proposal.resolved, false)
            .unwrap()
            .contains("+approved")
    );
    assert!(conflict.resolve(repo, &proposal.markers).is_err());
    assert_eq!(Conflict::read(repo, path).unwrap(), conflict);
    assert!(!git(repo, &["ls-files", "-u"]).is_empty());
    write(repo, "a file", "editor change\n");
    assert!(conflict.resolve(repo, &proposal.resolved).is_err());
    assert_eq!(fs::read(repo.join(path)).unwrap(), b"editor change\n");
}

#[test]
fn direct_stage_and_resolver_reject_the_same_remaining_markers() {
    for width in [7, 5] {
        let dir = conflict();
        let repo = dir.path();
        write(
            repo,
            ".gitattributes",
            format!("* conflict-marker-size={width}\n"),
        );
        git(repo, &["checkout", "--conflict=merge", "--", "a file"]);
        let full = fs::read_to_string(repo.join("a file")).unwrap();
        let partial = full.split_once('\n').unwrap().1;
        let remaining = git(repo, &["ls-files", "-u"]);
        for content in [full.as_str(), partial] {
            write(repo, "a file", content);
            let item = Conflict::read(repo, Path::new("a file")).unwrap();
            assert!(item.preview(content, false).is_err());
            assert!(item.resolve(repo, content).is_err());
            let changes = common::status(repo).conflicts;
            assert_eq!(changes.len(), 1);
            let error = gitok_core::stage(repo, &changes).unwrap_err().to_string();
            assert!(error.contains("conflict markers"), "{error}");
            assert_eq!(git(repo, &["ls-files", "-u"]), remaining);
        }
        if width == 5 {
            write(repo, "a file", "Heading\n==========\n");
        } else {
            fs::remove_file(repo.join("a file")).unwrap();
        }
        gitok_core::stage(repo, &common::status(repo).conflicts).unwrap();
        assert_eq!(git(repo, &["ls-files", "-u"]), "");
        if width == 5 {
            assert_eq!(git(repo, &["show", ":a file"]), "Heading\n==========");
        } else {
            assert!(git(repo, &["ls-files", "--", "a file"]).is_empty());
        }
    }
}

#[test]
fn suggested_resolution_is_isolated_and_revalidated_before_use() {
    use gitok_core::{Cancel, git_tools::Tool};
    let dir = repository(&[("two words.json", b"{\"a\":1,\"b\":1}\n")]);
    let repo = dir.path();
    let name = "two words.json";
    git(repo, &["switch", "-qc", "topic"]);
    save(repo, name, "{\"a\":1,\"b\":2}\n");
    git(repo, &["switch", "-q", "main"]);
    save(repo, name, "{\"a\":2,\"b\":1}\n");
    assert!(
        !Command::new("git")
            .current_dir(repo)
            .args(["merge", "topic"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let item = Conflict::read(repo, Path::new(name)).unwrap();
    let stop = Cancel::default();
    assert!(item.can_suggest());
    assert!(
        item.suggest(repo, &repo.join("mergiraf"), item.working(), &stop)
            .is_err()
    );
    let Some(program) = Tool::Mergiraf.check(repo).unwrap() else {
        eprintln!("skipped  mergiraf unavailable");
        return;
    };
    let suggestion = item
        .suggest(repo, &program.path, item.working(), &stop)
        .unwrap();
    assert_eq!(suggestion.remaining, 0);
    assert_eq!(suggestion.result.trim(), r#"{"a":2,"b":2}"#);
    assert!(suggestion.patch.contains("-<<<<<<<"));
    assert_eq!(item, Conflict::read(repo, Path::new(name)).unwrap());
    write(repo, name, "manual edits");
    assert!(
        item.suggest(repo, &program.path, item.working(), &stop)
            .is_err()
    );
    assert_eq!(fs::read_to_string(repo.join(name)).unwrap(), "manual edits");
}

#[test]
fn suggestions_keep_configured_conflict_markers_and_require_explicit_resolution() {
    let dir = conflict();
    let repo = dir.path();
    write(repo, ".gitattributes", "* conflict-marker-size=9\n");
    let item = Conflict::read(repo, Path::new("a file")).unwrap();
    let cancel = gitok_core::Cancel::default();
    cancel.request();
    assert!(
        item.suggest(repo, Path::new("mergiraf"), item.working(), &cancel)
            .is_err()
    );
    let Some(program) = gitok_core::git_tools::Tool::Mergiraf.check(repo).unwrap() else {
        eprintln!("skipped  mergiraf unavailable");
        return;
    };
    let suggestion = item
        .suggest(repo, &program.path, item.working(), &Default::default())
        .unwrap();
    assert_eq!(suggestion.remaining, 1);
    assert!(suggestion.result.contains("<<<<<<<<< Ours"));
    assert!(item.preview(&suggestion.result, false).is_err());
    assert!(item.resolve(repo, &suggestion.result).is_err());
    assert_eq!(item, Conflict::read(repo, Path::new("a file")).unwrap());
}
