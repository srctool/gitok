mod common;
use common::{git, repository, write};
use gitok_core::bisect::Bisect;

#[test]
fn narrows_every_boundary_without_changing_the_worktree_or_git_bisect() {
    let temp = repository(&[("file", b"original")]);
    let repo = temp.path();
    let mut ids = vec![git(repo, &["rev-parse", "HEAD"])];
    for i in 1..=8 {
        git(
            repo,
            &["commit", "--allow-empty", "-m", &format!("step {i}")],
        );
        ids.push(git(repo, &["rev-parse", "HEAD"]));
    }
    write(repo, "file", "staged");
    git(repo, &["add", "file"]);
    write(repo, "file", "unstaged");
    let tree = git(repo, &["write-tree"]);
    let start = Bisect::start(repo, &ids[0], &ids[8]).unwrap();
    for first_bad in 1..=8 {
        let mut step = start.clone();
        for _ in 0..3 {
            if step.finished() {
                break;
            }
            let index = ids.iter().position(|v| *v == step.candidate().oid).unwrap();
            step = step.judge(index < first_bad).unwrap();
        }
        assert!(step.finished());
        assert_eq!(step.candidate().oid, ids[first_bad]);
        assert!(step.judge(true).is_err());
    }
    assert_eq!(git(repo, &["rev-parse", "HEAD"]), ids[8]);
    assert_eq!(git(repo, &["write-tree"]), tree);
    assert_eq!(std::fs::read(repo.join("file")).unwrap(), b"unstaged");
    assert!(!repo.join(".git/BISECT_START").exists());
    assert!(Bisect::start(repo, &ids[8], &ids[0]).is_err());
    assert!(Bisect::start(repo, &ids[0], &ids[0]).is_err());
    assert!(Bisect::start(repo, "--all", &ids[8]).is_err());
}

#[test]
fn a_regression_introduced_by_the_merge_requires_both_parents_to_pass() {
    let temp = repository(&[("file", b"base")]);
    let repo = temp.path();
    let base = git(repo, &["rev-parse", "HEAD"]);
    git(repo, &["checkout", "-b", "left"]);
    git(repo, &["commit", "--allow-empty", "-m", "left"]);
    let left = git(repo, &["rev-parse", "HEAD"]);
    git(repo, &["checkout", "-b", "right", &base]);
    git(repo, &["commit", "--allow-empty", "-m", "right"]);
    let right = git(repo, &["rev-parse", "HEAD"]);
    assert!(Bisect::start(repo, &left, &right).is_err());
    git(repo, &["merge", "--no-ff", "-m", "combine", "left"]);
    let merge = git(repo, &["rev-parse", "HEAD"]);
    let first = Bisect::start(repo, &base, &merge).unwrap();
    let second = first.judge(true).unwrap();
    assert_ne!(first.candidate().oid, second.candidate().oid);
    assert!(!second.finished());
    let result = second.judge(true).unwrap();
    assert!(result.finished());
    assert_eq!(result.candidate().oid, merge);
    let side = second.judge(false).unwrap();
    assert!(side.finished());
    assert_eq!(side.candidate().oid, second.candidate().oid);
}
