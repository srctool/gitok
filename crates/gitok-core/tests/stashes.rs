//! Menyimpan dan mengembalikan stash terhadap repo sungguhan.

use std::{fs, path::Path, process::Command};

use gitok_core::{
    Change, ChangeKind, Diff, GitError, Restored, Stash, apply_stash, commit_diff, drop_stash,
    pop_stash, stash, stash_details, stashes,
};

mod common;
use common::{Remotes, configure, git, repository, save, status, write};

fn message<T: std::fmt::Debug>(result: Result<T, GitError>) -> String {
    match result {
        Err(GitError::Failed(message)) => message,
        other => panic!("{other:?}"),
    }
}

fn read(dir: &Path, name: &str) -> String {
    fs::read_to_string(dir.join(name)).unwrap()
}

fn only(dir: &Path) -> Stash {
    let mut all = stashes(dir).unwrap();
    assert_eq!(all.len(), 1);
    all.remove(0)
}

/// Mulai merge yang bentrok atau tidak, tanpa menyelesaikannya.
fn merge(dir: &Path, branch: &str) {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["merge", "-q", "--no-commit", branch])
        .output()
        .unwrap();
    assert!(dir.join(".git/MERGE_HEAD").exists());
}

#[test]
fn everything_comes_back_as_it_was() {
    let temp = repository(&[
        ("a.txt", b"initial\n"),
        ("remove.txt", b"initial\n"),
        (".gitignore", b"*.log\n"),
    ]);
    let dir = temp.path();
    write(dir, "a.txt", "staged\n");
    write(dir, "new-stage.txt", "staged\n");
    git(dir, &["add", "a.txt", "new-stage.txt"]);
    write(dir, "a.txt", "staged\npending\n");
    fs::remove_file(dir.join("remove.txt")).unwrap();
    write(dir, "folder/é new.txt", "new\n");
    write(dir, "notes.log", "ignored\n");
    let before = status(dir);

    assert!(stashes(dir).unwrap().is_empty());
    stash(dir, "  Try another approach  ").unwrap();
    let clean = status(dir);
    assert!(clean.staged.is_empty() && clean.unstaged.is_empty());
    assert_eq!(read(dir, "a.txt"), "initial\n");
    assert_eq!(read(dir, "notes.log"), "ignored\n");

    let saved = only(dir);
    assert_eq!(saved.branch.as_deref(), Some("main"));
    assert_eq!(saved.message.as_deref(), Some("Try another approach"));
    let mut changes = stash_details(dir, &saved).unwrap().changes;
    changes.sort_by(|left, right| left.path.cmp(&right.path));
    let listed = changes
        .iter()
        .map(|change| (change.path.to_str().unwrap(), change.kind))
        .collect::<Vec<_>>();
    assert_eq!(
        listed,
        [
            ("a.txt", ChangeKind::Modified),
            ("folder/é new.txt", ChangeKind::Untracked),
            ("new-stage.txt", ChangeKind::Added),
            ("remove.txt", ChangeKind::Deleted),
        ]
    );
    for (change, line) in changes
        .iter()
        .zip(["+pending", "+new", "+staged", "-initial"])
    {
        let Diff::Patch(patch) = commit_diff(dir, &saved.commit, change).unwrap() else {
            panic!("too large");
        };
        assert_eq!(patch.matches("diff --git ").count(), 1, "{patch}");
        assert!(patch.lines().any(|found| found == line), "{patch}");
    }

    assert_eq!(pop_stash(dir, &saved).unwrap(), Restored::Done);
    let after = status(dir);
    // Waktu ubahnya boleh berbeda, karena filenya ditulis ulang.
    let listed = |changes: &[Change]| {
        let one = |change: &Change| (change.path.clone(), change.kind);
        changes.iter().map(one).collect::<Vec<_>>()
    };
    assert_eq!(listed(&after.staged), listed(&before.staged));
    assert_eq!(listed(&after.unstaged), listed(&before.unstaged));
    assert_eq!(read(dir, "a.txt"), "staged\npending\n");
    assert_eq!(read(dir, "folder/é new.txt"), "new\n");
    assert!(stashes(dir).unwrap().is_empty());
}

#[test]
fn a_stash_is_found_by_its_content_not_its_number() {
    let temp = repository(&[("a.txt", b"initial\n")]);
    let dir = temp.path();
    for name in ["one", "two", "three"] {
        write(dir, &format!("{name}.txt"), name);
        stash(dir, name).unwrap();
    }
    write(dir, "a.txt", "no message\n");
    stash(dir, "").unwrap();
    let all = stashes(dir).unwrap();
    let messages = all
        .iter()
        .map(|stash| stash.message.as_deref())
        .collect::<Vec<_>>();
    assert_eq!(messages, [None, Some("three"), Some("two"), Some("one")]);

    // Nomornya sudah bergeser sejak daftar itu dibaca.
    drop_stash(dir, &all[1]).unwrap();
    assert_eq!(pop_stash(dir, &all[3]).unwrap(), Restored::Done);
    assert!(dir.join("one.txt").exists() && !dir.join("three.txt").exists());
    let left = stashes(dir).unwrap();
    assert_eq!(left, [all[0].clone(), all[2].clone()]);

    let reason = "This stash is no longer in the list.";
    assert_eq!(message(pop_stash(dir, &all[1])), reason);
    assert_eq!(message(drop_stash(dir, &all[1])), reason);
    assert!(!dir.join("three.txt").exists());
    assert_eq!(stashes(dir).unwrap(), left);
}

#[test]
fn applying_keeps_the_stash_and_popping_waits_for_conflicts() {
    let temp = repository(&[("a.txt", b"initial\n"), ("b.txt", b"initial\n")]);
    let dir = temp.path();
    write(dir, "b.txt", "stash\n");
    stash(dir, "").unwrap();
    let saved = only(dir);
    // Perubahan pada file lain tidak menghalangi.
    write(dir, "a.txt", "local\n");
    assert_eq!(apply_stash(dir, &saved).unwrap(), Restored::Done);
    assert_eq!(read(dir, "b.txt"), "stash\n");
    assert_eq!(read(dir, "a.txt"), "local\n");
    assert_eq!(stashes(dir).unwrap().len(), 1);

    git(dir, &["reset", "-q", "--hard"]);
    save(dir, "b.txt", "main\n");
    assert_eq!(pop_stash(dir, &saved).unwrap(), Restored::Conflicts);
    assert_eq!(status(dir).conflicts.len(), 1);
    assert_eq!(stashes(dir).unwrap().len(), 1);
    // Sampai bentroknya beres, stash tidak bisa disentuh.
    let reason = "Some files are still in conflict. Resolve them first.";
    assert_eq!(message(pop_stash(dir, &saved)), reason);
    assert_eq!(message(stash(dir, "")), reason);
}

#[test]
fn restoring_never_overwrites_work() {
    let temp = repository(&[("a.txt", b"initial\n")]);
    let dir = temp.path();
    write(dir, "a.txt", "stash\n");
    write(dir, "new.txt", "stash\n");
    write(dir, "folder/content.txt", "stash\n");
    stash(dir, "").unwrap();
    let saved = only(dir);

    write(dir, "new.txt", "local\n");
    write(dir, "folder", "now a file\n");
    let reason = message(pop_stash(dir, &saved));
    assert!(reason.contains("in folder, new.txt."), "{reason}");
    assert_eq!(read(dir, "a.txt"), "initial\n");
    assert_eq!(read(dir, "new.txt"), "local\n");
    assert_eq!(read(dir, "folder"), "now a file\n");

    fs::remove_file(dir.join("new.txt")).unwrap();
    fs::remove_file(dir.join("folder")).unwrap();
    write(dir, "a.txt", "local\n");
    let reason = message(pop_stash(dir, &saved));
    assert!(reason.contains("a.txt"), "{reason}");
    assert_eq!(read(dir, "a.txt"), "local\n");
    assert!(!dir.join("new.txt").exists());
    assert_eq!(stashes(dir).unwrap().len(), 1);
}

#[test]
fn everything_in_the_way_is_noticed_before_anything_changes() {
    // Setiap kasus: keadaan yang disimpan, lalu yang menghalanginya.
    type Step = fn(&Path);
    let cases: [(&str, Step, Step); 7] = [
        (
            "new staged file, untracked locally",
            |dir| {
                write(dir, "n", "stash\n");
                git(dir, &["add", "n"]);
            },
            |dir| write(dir, "n", "local\n"),
        ),
        (
            "new staged file, ignored locally",
            |dir| {
                write(dir, "n", "stash\n");
                git(dir, &["add", "n"]);
            },
            |dir| {
                write(dir, ".git/info/exclude", "n\n");
                write(dir, "n", "local\n");
            },
        ),
        (
            "new file, now committed",
            |dir| write(dir, "n", "stash\n"),
            |dir| save(dir, "n", "local\n"),
        ),
        (
            "deleted, locally modified",
            |dir| fs::remove_file(dir.join("b")).unwrap(),
            |dir| write(dir, "b", "local\n"),
        ),
        (
            "renamed, locally modified",
            |dir| {
                git(dir, &["mv", "b", "z"]);
            },
            |dir| write(dir, "b", "local\n"),
        ),
        (
            "new file, empty local directory",
            |dir| write(dir, "n", "stash\n"),
            |dir| fs::create_dir(dir.join("n")).unwrap(),
        ),
        (
            "modified file, replaced locally by a directory",
            |dir| write(dir, "b", "stash\n"),
            |dir| {
                fs::remove_file(dir.join("b")).unwrap();
                write(dir, "b/important", "local\n");
            },
        ),
    ];
    for (name, saved, obstacle) in cases {
        let temp = repository(&[("a.txt", b"initial\n"), ("b", b"initial\n")]);
        let dir = temp.path();
        write(dir, "a.txt", "stash\n");
        write(dir, "u.txt", "stash\n");
        saved(dir);
        stash(dir, "").unwrap();
        obstacle(dir);
        let before = status(dir);

        let reason = message(pop_stash(dir, &only(dir)));
        assert!(
            reason.starts_with("Nothing was changed"),
            "{name}: {reason}"
        );
        let after = status(dir);
        assert_eq!(after.unstaged, before.unstaged, "{name}");
        assert_eq!(after.staged, before.staged, "{name}");
        assert_eq!(read(dir, "a.txt"), "initial\n", "{name}");
        assert!(!dir.join("u.txt").exists(), "{name}");
        for path in ["n", "b", "b/important"] {
            if let Ok(content) = fs::read_to_string(dir.join(path)) {
                assert_ne!(content, "stash\n", "{name}");
            }
        }
    }
}

#[test]
fn staged_changes_come_back_unstaged_when_the_stage_moved_on() {
    let temp = repository(&[("a.txt", b"1\n2\n3\n")]);
    let dir = temp.path();
    write(dir, "a.txt", "1\n2\n3\n4\n");
    git(dir, &["add", "a.txt"]);
    stash(dir, "").unwrap();
    write(dir, "a.txt", "0\n1\n2\n3\n");
    git(dir, &["add", "a.txt"]);

    assert_eq!(pop_stash(dir, &only(dir)).unwrap(), Restored::Done);
    assert_eq!(read(dir, "a.txt"), "0\n1\n2\n3\n4\n");
    let after = status(dir);
    assert_eq!((after.staged.len(), after.unstaged.len()), (1, 1));
}

#[test]
fn stashing_is_refused_when_something_would_be_lost() {
    let temp = repository(&[("a.txt", b"initial\n"), ("b", b"initial\n")]);
    let dir = temp.path();
    let reason = message(stash(dir, "empty"));
    assert!(reason.starts_with("There is nothing to stash."), "{reason}");
    assert!(stashes(dir).unwrap().is_empty());

    // Merge yang tinggal di-commit.
    git(dir, &["switch", "-qc", "other"]);
    save(dir, "other.txt", "other\n");
    git(dir, &["switch", "-q", "main"]);
    save(dir, "main.txt", "main\n");
    merge(dir, "other");
    let reason = message(stash(dir, ""));
    assert!(
        reason.starts_with("A merge is not finished yet"),
        "{reason}"
    );
    assert!(dir.join(".git/MERGE_HEAD").exists());
    git(dir, &["merge", "--abort"]);

    // Git akan menghapus isi folder ini tanpa menyimpannya.
    fs::remove_file(dir.join("b")).unwrap();
    write(dir, "b/important", "unsaved\n");
    let reason = message(stash(dir, ""));
    assert!(reason.starts_with("b is a folder now"), "{reason}");
    assert_eq!(read(dir, "b/important"), "unsaved\n");
    assert!(stashes(dir).unwrap().is_empty());

    fs::remove_dir_all(dir.join("b")).unwrap();
    write(dir, "c", "unsaved\n");
    git(dir, &["add", "--intent-to-add", "c"]);
    let reason = message(stash(dir, ""));
    assert!(reason.starts_with("c is only marked"), "{reason}");
    git(dir, &["reset", "-q"]);

    // Folder yang terlihat oleh git tersimpan utuh.
    git(dir, &["rm", "-q", "--cached", "b"]);
    write(dir, "b/important", "unsaved\n");
    stash(dir, "").unwrap();
    assert_eq!(read(dir, "b"), "initial\n");
    assert!(!dir.join("c").exists());
    let kept = stash_details(dir, &only(dir)).unwrap().changes;
    assert!(
        kept.iter()
            .any(|change| change.path == Path::new("b/important"))
    );
}

#[test]
fn submodules_have_their_own_stashes() {
    let remotes = Remotes::new(&["module"]);
    let (module_repo, _) = remotes.pair("module");
    let parent_repo = remotes.path().join("parent");
    fs::create_dir(&parent_repo).unwrap();
    git(&parent_repo, &["init", "-qb", "main"]);
    configure(&parent_repo);
    git(
        &parent_repo,
        &[
            "submodule",
            "-q",
            "add",
            module_repo.to_str().unwrap(),
            "module",
        ],
    );
    git(&parent_repo, &["commit", "-qm", "initial"]);
    let submodule = parent_repo.join("module");
    configure(&submodule);
    save(&submodule, "a.txt", "new commit\n");
    git(&submodule, &["switch", "-q", "--detach"]);
    write(&submodule, "a.txt", "work\n");
    write(&submodule, "new.txt", "work\n");

    // Dari induk tidak ada yang bisa disisihkan, dan submodule tidak disentuh.
    let reason = message(stash(&parent_repo, ""));
    assert!(reason.contains("from that submodule"), "{reason}");
    write(&parent_repo, "notes.txt", "parent\n");
    stash(&parent_repo, "").unwrap();
    assert_eq!(status(&parent_repo).unstaged.len(), 1);
    assert_eq!(read(&submodule, "a.txt"), "work\n");
    assert!(stashes(&submodule).unwrap().is_empty());

    stash(&submodule, "from module").unwrap();
    let saved = only(&submodule);
    assert_eq!(saved.branch, None);
    assert_eq!(saved.message.as_deref(), Some("from module"));
    assert_eq!(stashes(&parent_repo).unwrap().len(), 1);
    assert_eq!(pop_stash(&submodule, &saved).unwrap(), Restored::Done);
    assert_eq!(read(&submodule, "new.txt"), "work\n");
}

#[test]
fn a_repository_without_commits_cannot_stash() {
    let temp = tempfile::TempDir::new().unwrap();
    git(temp.path(), &["init", "-qb", "main"]);
    configure(temp.path());
    write(temp.path(), "a.txt", "new\n");
    assert!(stashes(temp.path()).unwrap().is_empty());
    message(stash(temp.path(), ""));
    assert_eq!(read(temp.path(), "a.txt"), "new\n");
}

struct TestTrash;
impl gitok_core::Trash for TestTrash {
    fn name(&self) -> &str {
        "Test Trash"
    }
    fn check(&self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn put(&self, path: &Path) -> Result<(), String> {
        fs::rename(path, path.with_extension("trashed")).map_err(|e| e.to_string())
    }
}

#[test]
fn selective_file_preserves_staging_and_other_files() {
    let dir = repository(&[("a", b"old\n"), ("b", b"old\n")]);
    let repo = dir.path();
    write(repo, "a", "staged\n");
    write(repo, "b", "unrelated\n");
    git(repo, &["add", "a", "b"]);
    write(repo, "a", "work\n");
    write(repo, "b", "other work\n");
    let staged = git(repo, &["write-tree"]);
    let change = status(repo)
        .unstaged
        .into_iter()
        .find(|c| c.path == Path::new("a"))
        .unwrap();
    gitok_core::stash_selection(repo, &change, None, &TestTrash).unwrap();
    assert_eq!(read(repo, "a"), "staged\n");
    assert_eq!(read(repo, "b"), "other work\n");
    assert_eq!(git(repo, &["write-tree"]), staged);
    assert_eq!(git(repo, &["stash", "show", "--name-only"]), "a");
    assert_eq!(pop_stash(repo, &only(repo)).unwrap(), Restored::Done);
    assert_eq!(read(repo, "a"), "work\n");
    assert_eq!(read(repo, "b"), "other work\n");
    assert_eq!(git(repo, &["write-tree"]), staged);
}

#[test]
fn selective_new_file_uses_the_untracked_parent_and_rejects_stale_input() {
    let dir = repository(&[("base", b"old")]);
    let repo = dir.path();
    let path = "new [1].txt";
    write(repo, path, "new");
    let change = status(repo).unstaged.remove(0);
    write(repo, path, "newer");
    assert!(gitok_core::stash_selection(repo, &change, None, &TestTrash).is_err());
    assert!(stashes(repo).unwrap().is_empty());
    let change = status(repo).unstaged.remove(0);
    gitok_core::stash_selection(repo, &change, None, &TestTrash).unwrap();
    assert!(!repo.join(path).exists());
    let saved = only(repo);
    assert_eq!(
        stash_details(repo, &saved).unwrap().changes[0].kind,
        ChangeKind::Untracked
    );
    pop_stash(repo, &saved).unwrap();
    assert_eq!(read(repo, path), "newer");
}

#[test]
fn selective_lines_leave_the_remaining_working_tree_and_index_intact() {
    use gitok_core::{Area, diff, hunks, stash_selection};
    let dir = repository(&[("a", b"one\ntwo\nthree\n")]);
    let repo = dir.path();
    write(repo, "a", "staged\ntwo\nthree\n");
    git(repo, &["add", "a"]);
    write(repo, "a", "staged\nsecond\nthird\n");
    let change = status(repo).unstaged.remove(0);
    let Diff::Patch(patch) = diff(repo, Area::Unstaged, &change).unwrap() else {
        panic!()
    };
    let hunk = hunks(Area::Unstaged, &change, &patch).remove(0);
    let lines = hunk.select_lines(vec![true, false, true, false]).unwrap();
    stash_selection(repo, &change, Some(&lines), &TestTrash).unwrap();
    assert_eq!(read(repo, "a"), "staged\ntwo\nthird\n");
    assert_eq!(git(repo, &["show", ":a"]), "staged\ntwo\nthree");
    let patch = git(repo, &["stash", "show", "-p", "-U0"]);
    assert!(patch.contains("+second") && !patch.contains("+third"));
    assert!(stash_selection(repo, &change, Some(&hunk), &TestTrash).is_err());
    assert_eq!(stashes(repo).unwrap().len(), 1);
    let saved = only(repo);
    write(repo, "a", "different\n");
    assert!(apply_stash(repo, &saved).is_err());
    assert_eq!(read(repo, "a"), "different\n");
    write(repo, "a", "staged\ntwo\nthird\n");
    assert_eq!(pop_stash(repo, &saved).unwrap(), Restored::Done);
    assert_eq!(read(repo, "a"), "staged\nsecond\nthird\n");
    assert_eq!(git(repo, &["show", ":a"]), "staged\ntwo\nthree");
}

#[test]
fn selective_hunk_can_be_restored_without_touching_the_next_one() {
    use gitok_core::{Area, diff, hunks, stash_selection};
    let dir = repository(&[("a", b"a\n1\n2\n3\n4\n5\n6\n7\n8\nz\n")]);
    let repo = dir.path();
    let edited = "first\n1\n2\n3\n4\n5\n6\n7\n8\nlast\n";
    write(repo, "a", edited);
    let change = status(repo).unstaged.remove(0);
    let Diff::Patch(patch) = diff(repo, Area::Unstaged, &change).unwrap() else {
        panic!()
    };
    let hunk = hunks(Area::Unstaged, &change, &patch).remove(0);
    stash_selection(repo, &change, Some(&hunk), &TestTrash).unwrap();
    assert_eq!(read(repo, "a"), "a\n1\n2\n3\n4\n5\n6\n7\n8\nlast\n");
    pop_stash(repo, &only(repo)).unwrap();
    assert_eq!(read(repo, "a"), edited);
    assert!(status(repo).staged.is_empty());
}
