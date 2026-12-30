mod common;
use common::{git, repository, write};
use gitok_core::{
    Operation, Replay,
    range_diff::{Kind, Series},
};
use std::path::Path;

fn save(repo: &Path, name: &str, value: &str) {
    write(repo, name, value);
    git(repo, &["add", "--", name]);
    git(repo, &["commit", "-qm", name]);
}

#[test]
fn matches_changes_and_keeps_the_original_commits_after_branches_move() {
    let tmp = repository(&[("base", b"base")]);
    let repo = tmp.path();
    git(repo, &["tag", "base"]);
    save(repo, "shared", "shared");
    git(repo, &["tag", "shared"]);
    let content = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\n";
    save(repo, "change", &format!("{content}before\n"));
    let before = git(repo, &["rev-parse", "HEAD"]);
    save(repo, "remove", "remove");
    git(repo, &["tag", "before"]);
    git(repo, &["checkout", "-qb", "updated", "shared"]);
    save(repo, "change", &format!("{content}after\n"));
    let after = git(repo, &["rev-parse", "HEAD"]);
    save(repo, "add", "additional");
    let tip = git(repo, &["rev-parse", "HEAD"]);
    write(repo, "base", "unsaved");
    let index = git(repo, &["write-tree"]);
    let series = Series::read(repo, ["base", "before", "base", "updated"]).unwrap();
    for kind in [Kind::Same, Kind::Added, Kind::Dropped, Kind::Changed] {
        assert_eq!(
            series.entries.iter().filter(|e| e.kind == kind).count(),
            1,
            "{kind:?}"
        );
    }
    let i = series
        .entries
        .iter()
        .position(|e| e.kind == Kind::Changed)
        .unwrap();
    assert!(series.entries[i].detail.contains("after"));
    assert_eq!(git(repo, &["rev-parse", "HEAD"]), tip);
    assert_eq!(git(repo, &["write-tree"]), index);
    assert_eq!(std::fs::read(repo.join("base")).unwrap(), b"unsaved");
    save(repo, "next", "moved");
    let pair = series.compare(repo, i).unwrap();
    assert_eq!(pair.before().oid, before);
    assert_eq!(pair.after().oid, after);
    assert_eq!(series.bounds[3], tip);
    assert!(series.compare(repo, usize::MAX).is_err());
    assert!(Series::read(repo, ["--all", "before", "base", "updated"]).is_err());
}

#[test]
fn completed_interactive_rebase_pins_both_ranges() {
    let tmp = repository(&[("base", b"base")]);
    let repo = tmp.path();
    let base = git(repo, &["rev-parse", "HEAD"]);
    save(repo, "first", "one");
    let first = git(repo, &["rev-parse", "HEAD"]);
    save(repo, "second", "two");
    let tip = git(repo, &["rev-parse", "HEAD"]);
    let plan = Replay::read(repo, Operation::Rebase, Some(&first)).unwrap();
    plan.run(repo, &[1, 0]).unwrap();
    let new = git(repo, &["rev-parse", "HEAD"]);
    assert_ne!(new, tip);
    let revisions = plan.completed_range(repo).unwrap();
    assert_eq!(revisions, [base.clone(), tip, base, new]);
    let series = Series::read(repo, revisions.each_ref().map(String::as_str)).unwrap();
    assert_eq!(series.entries.len(), 2);
    assert!(series.entries.iter().all(|entry| entry.kind == Kind::Same));
}
