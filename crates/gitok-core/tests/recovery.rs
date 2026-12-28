mod common;
use common::{git, repository, write};
use gitok_core::{branch_tip, recover_branch, reflog};

#[test]
fn recovery_preserves_the_current_branch_index_and_worktree() {
    let dir = repository(&[("a", b"base\n")]);
    let repo = dir.path();
    let base = git(repo, &["rev-parse", "HEAD"]);
    write(repo, "a", "changed");
    git(repo, &["commit", "-am", "lost"]);
    let lost = git(repo, &["rev-parse", "HEAD"]);
    git(repo, &["commit", "--amend", "-m", "amended"]);
    git(repo, &["branch", "old"]);
    let deleted = branch_tip(repo, "old").unwrap();
    git(repo, &["branch", "-d", "old"]);
    git(repo, &["reset", "--mixed", &base]);
    let entries = reflog(repo).unwrap();
    assert!(entries.iter().any(|e| e.operation == "Reset"));
    assert!(
        entries
            .iter()
            .any(|e| e.operation == "Amend" && e.commit.oid == deleted.oid)
    );
    assert!(entries.iter().any(|e| e.commit.oid == lost));
    write(repo, "a", "staged");
    git(repo, &["add", "a"]);
    write(repo, "a", "working");
    let state = || {
        [
            git(repo, &["symbolic-ref", "HEAD"]),
            git(repo, &["rev-parse", "HEAD"]),
            git(repo, &["diff"]),
            git(repo, &["diff", "--cached"]),
        ]
    };
    let before = state();
    recover_branch(repo, &lost, "rescued").unwrap();
    assert_eq!(branch_tip(repo, "rescued").unwrap().oid, lost);
    for bad in ["rescued", "-f", "@{-1}", "HEAD", "bad..name"] {
        assert!(recover_branch(repo, &base, bad).is_err());
    }
    assert!(
        recover_branch(repo, &"f".repeat(base.len()), "missing")
            .unwrap_err()
            .to_string()
            .contains("no longer available")
    );
    assert_eq!(branch_tip(repo, "rescued").unwrap().oid, lost);
    assert_eq!(state(), before);
}
