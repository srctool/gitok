mod common;
use common::{git, repository, status, write};
use gitok_core::{git_tools, workflows};
use std::path::Path;

#[test]
fn local_check_uses_only_outgoing_committed_workflows_and_pins_the_diff() {
    let dir = repository(&[
        (".github/workflows/unchanged.yml", b"broken\n"),
        (".github/workflows/remove.yml", b"broken\n"),
    ]);
    let repo = dir.path();
    let bare = tempfile::tempdir().unwrap();
    git(bare.path(), &["init", "--bare", "-q"]);
    git(
        repo,
        &["remote", "add", "origin", bare.path().to_str().unwrap()],
    );
    git(repo, &["push", "-qu", "origin", "main"]);
    let base = git(repo, &["rev-parse", "HEAD"]);
    let file = ".github/workflows/check.yaml";
    let valid =
        "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo one\n";
    write(repo, file, valid.replace("run: echo one", "bogus: invalid"));
    write(repo, ".github/workflows/pass.yml", valid);
    write(repo, "other.yml", "broken");
    git(repo, &["rm", ".github/workflows/remove.yml"]);
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "outgoing"]);
    let target = status(repo).branch.push_target().unwrap();
    write(repo, file, valid);
    git(repo, &["add", file]);
    let refs = git(repo, &["show-ref"]);
    let index = git(repo, &["write-tree"]);
    assert!(workflows::check(repo, &target, Path::new("from-config")).is_err());
    if let Some(tool) = git_tools::Tool::Actionlint.check(repo).unwrap() {
        let report = workflows::check(repo, &target, &tool.path).unwrap();
        assert_eq!(report.range.before().oid, base);
        assert_eq!(report.range.after().oid, target.commit);
        assert_eq!(report.files.len(), 2);
        let issue = report
            .files
            .iter()
            .find(|f| f.change.path == Path::new(file))
            .unwrap();
        assert_eq!(issue.findings[0].line, 6);
        assert!(!issue.findings[0].message.is_empty());
        assert!(report.files.iter().any(|c| c.findings.is_empty()));
        assert_eq!(git(repo, &["show-ref"]), refs);
        assert_eq!(git(repo, &["write-tree"]), index);
        git(repo, &["commit", "-qm", "moved"]);
        assert!(workflows::check(repo, &target, &tool.path).is_err());
    }
}
