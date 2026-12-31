mod common;
use common::{git, repository, write};
use gitok_core::{
    Agent, Cancel, Scope,
    git_tools::{Tool, secrets},
};
use std::path::Path;

fn sample() -> String {
    // Synthetic input only. Never use a real account or credential.
    format!("password = \"{}{}\"\n", "X1qR4cXC", "vAO1V5M8qZ23")
}

#[test]
fn staged_reads_index_only_with_filenames_and_line_numbers_from_git() {
    let dir = repository(&[("a", b"initial"), ("z spaces.txt", b"base")]);
    let repo = dir.path();
    let Some(program) = Tool::Betterleaks.check(repo).unwrap() else {
        return;
    };
    let token = sample();
    write(repo, "a", "harmless\nwithout newline");
    write(repo, "z spaces.txt", format!("first\r\n{token}"));
    std::fs::write(repo.join("blob"), b"\0binary").unwrap();
    git(repo, &["add", "--", "a", "blob", "z spaces.txt"]);
    let tree = git(repo, &["write-tree"]);
    write(repo, "z spaces.txt", "clean");
    write(repo, "a", &token);
    write(repo, ".betterleaks.toml", "invalid project config");
    let scan = secrets::staged(repo, &program.path, &Cancel::default()).unwrap();
    assert_eq!((scan.files, scan.skipped, scan.findings.len()), (2, 1, 1));
    let item = &scan.findings[0];
    assert_eq!(item.path, Path::new("z spaces.txt"));
    assert_eq!(item.line, 2);
    assert_eq!(item.kind, "Password");
    assert!(!format!("{scan:?}").contains("X1qR4"));
    assert_eq!(git(repo, &["write-tree"]), tree);
    assert_eq!(
        std::fs::read_to_string(repo.join("z spaces.txt")).unwrap(),
        "clean"
    );
    git(repo, &["add", "z spaces.txt"]);
    assert!(
        secrets::staged(repo, &program.path, &Cancel::default())
            .unwrap()
            .findings
            .is_empty()
    );
}

#[test]
fn failed_scans_never_approve_or_disclose_content() {
    let dir = repository(&[("note", b"initial")]);
    let repo = dir.path();
    let cancel = Cancel::default();
    let missing = repo.join("betterleaks");
    let report = secrets::check_request(repo, &missing, &sample(), &cancel).unwrap_err();
    assert!(!report.contains("X1qR4"));
    cancel.request();
    assert!(
        secrets::check_request(repo, &missing, &sample(), &cancel)
            .unwrap_err()
            .contains("cancelled")
    );
    assert!(secrets::staged(repo, &missing, &cancel).is_err());
}

#[test]
fn scan_precedes_agent_and_follows_privacy_exclusions() {
    let dir = repository(&[("note", b"initial")]);
    let repo = dir.path();
    let Some(program) = Tool::Betterleaks.check(repo).unwrap() else {
        return;
    };
    let cancel = Cancel::default();
    let review = || {
        gitok_core::review_with_scanner(
            repo,
            Agent::Claude,
            || panic!("blocked request must not start an agent"),
            Scope::Staged,
            &cancel,
            Some(&program.path),
        )
        .unwrap_err()
    };
    let token = sample();
    write(repo, "note", &token);
    git(repo, &["add", "note"]);
    let error = review();
    assert!(
        error.contains("Nothing sent") && error.contains("Password") && !error.contains("X1qR4"),
        "{error}"
    );
    let prompt = Agent::message_request(&format!("instructions\n{token}"));
    assert!(secrets::check_request(repo, &program.path, &prompt, &cancel).is_err());
    assert!(secrets::check_request(repo, &program.path, "safe message", &cancel).is_ok());
    write(repo, ".env", &token);
    git(repo, &["add", "-f", ".env"]);
    assert!(review().contains("protected file"));
}
