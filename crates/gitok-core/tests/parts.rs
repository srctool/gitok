//! Stage, unstage, dan buang sebagian perubahan terhadap repo sungguhan.

use std::{fs, path::Path, process::Command};

use gitok_core::{
    Area, Change, ChangeKind, Diff, GitError, Hunk, diff, discard, discard_hunk, hunks, stage,
    stage_hunk, unstage_hunk,
};

mod common;
use common::{Bin, NoTrash, ODD_NAMES, Remotes, configure, git, repository, save, status, write};

/// Isi file di area stage, byte demi byte.
fn staged(dir: &Path, name: &str) -> Vec<u8> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["cat-file", "blob", &format!(":{name}")])
        .output()
        .unwrap();
    assert!(output.status.success(), "{name}");
    output.stdout
}

fn change(dir: &Path, area: Area, name: &str) -> Change {
    let status = status(dir);
    let changes = match area {
        Area::Conflicts => status.conflicts,
        Area::Staged => status.staged,
        Area::Unstaged => status.unstaged,
    };
    changes
        .into_iter()
        .find(|change| change.path == Path::new(name))
        .unwrap_or_else(|| panic!("{name} not found in {area:?}"))
}

fn parts(dir: &Path, area: Area, name: &str) -> (Change, Vec<Hunk>) {
    let change = change(dir, area, name);
    let Diff::Patch(patch) = diff(dir, area, &change).unwrap() else {
        panic!("too large");
    };
    let hunks = hunks(area, &change, &patch);
    (change, hunks)
}

fn message<T: std::fmt::Debug>(result: Result<T, GitError>) -> String {
    match result {
        Err(
            GitError::Failed(message)
            | GitError::WriteFailed {
                detail: message, ..
            },
        ) => message,
        other => panic!("{other:?}"),
    }
}

fn numbered(count: usize) -> String {
    (1..=count).map(|line| format!("line {line}\n")).collect()
}

#[test]
fn parts_are_staged_and_unstaged_one_after_another() {
    let before = numbered(60);
    let after = before
        .replace("line 5\n", "insert\ninsert\nline 5\n")
        .replace("line 30\n", "")
        .replace("line 55\n", "edit 55\n");
    let temp = repository(&[("a.txt", before.as_bytes())]);
    let dir = temp.path();
    write(dir, "a.txt", &after);

    let (file, hunks) = parts(dir, Area::Unstaged, "a.txt");
    assert_eq!(hunks.len(), 3);
    // Daftar yang sama dipakai terus, seperti saat diklik berturut-turut
    // sebelum layarnya sempat diperbarui.
    stage_hunk(dir, &file, &hunks[0]).unwrap();
    stage_hunk(dir, &file, &hunks[2]).unwrap();
    let expected = before
        .replace("line 5\n", "insert\ninsert\nline 5\n")
        .replace("line 55\n", "edit 55\n");
    assert_eq!(staged(dir, "a.txt"), expected.as_bytes());
    assert_eq!(fs::read(dir.join("a.txt")).unwrap(), after.as_bytes());
    assert_eq!(parts(dir, Area::Unstaged, "a.txt").1.len(), 1);

    let (file, hunks) = parts(dir, Area::Staged, "a.txt");
    assert_eq!(hunks.len(), 2);
    unstage_hunk(dir, &file, &hunks[0]).unwrap();
    unstage_hunk(dir, &file, &hunks[1]).unwrap();
    assert_eq!(staged(dir, "a.txt"), before.as_bytes());
    assert_eq!(fs::read(dir.join("a.txt")).unwrap(), after.as_bytes());
}

#[test]
fn repeated_lines_are_changed_in_the_right_place() {
    // Tanpa nomor baris yang benar, bagian kedua cocok di beberapa tempat.
    let block = "x\ny\nz\nw\nq\nr\ns\nt\n";
    let before = block.repeat(6);
    let top = "1\n2\n3\n4\n5\n6\n7\n8\n";
    let changed = |top: &str, line: &str| {
        let (start, end) = before.split_at(block.len() * 3 + "x\ny\nz\nw\n".len());
        format!("{top}{start}{line}{end}")
    };
    let temp = repository(&[("a.txt", before.as_bytes())]);
    let dir = temp.path();
    write(dir, "a.txt", changed(top, "new\n"));

    let (file, hunks) = parts(dir, Area::Unstaged, "a.txt");
    assert_eq!(hunks.len(), 2);
    stage_hunk(dir, &file, &hunks[1]).unwrap();
    assert_eq!(staged(dir, "a.txt"), changed("", "new\n").as_bytes());

    stage(dir, &[file]).unwrap();
    let (file, hunks) = parts(dir, Area::Staged, "a.txt");
    unstage_hunk(dir, &file, &hunks[1]).unwrap();
    assert_eq!(staged(dir, "a.txt"), changed(top, "").as_bytes());

    git(dir, &["reset", "-q"]);
    let (file, hunks) = parts(dir, Area::Unstaged, "a.txt");
    discard_hunk(dir, &file, &hunks[1]).unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("a.txt")).unwrap(),
        changed(top, "")
    );
}

#[test]
fn every_byte_survives() {
    let long = numbered(30);
    let edit = |text: &str| {
        text.replace("line 3\n", "edit 3 \t\n")
            .replace("line 28\n", "")
    };
    let latin = |text: String| {
        text.replace("line", "b\u{1}ris")
            .into_bytes()
            .into_iter()
            .map(|byte| if byte == 1 { 0xe9 } else { byte })
            .collect::<Vec<_>>()
    };
    let crlf = |text: String| text.replace('\n', "\r\n").into_bytes();
    let mut cases: Vec<(&str, Vec<u8>, Vec<u8>)> = vec![
        ("ordinary", long.clone().into(), edit(&long).into()),
        ("crlf", crlf(long.clone()), crlf(edit(&long))),
        ("to-crlf", b"a\nb\n".into(), b"a\r\nb\n".into()),
        ("latin-1", latin(long.clone()), latin(edit(&long))),
        ("no-final-newline", b"a\nb".into(), b"a\nc".into()),
        ("added-final-newline", b"a\nb".into(), b"a\nb\n".into()),
        ("removed-final-newline", b"a\nb\n".into(), b"a\nb".into()),
        ("filled", b"".into(), b"a\nb\n".into()),
        ("emptied", b"a\nb\n".into(), b"".into()),
        (
            "patch-like-content",
            b"-- a\n@@ -1 +1 @@\n".into(),
            b"++ b\n@@ -1 +1 @@\ndiff --git a/x b/x\n".into(),
        ),
    ];
    let mut names = vec!["two words/and space", "é", "a b/a b"];
    names.extend(ODD_NAMES);
    // Tidak sah di Windows.
    if cfg!(not(windows)) {
        names.extend(["trailing space ", "tab\tand\"quote\\"]);
    }
    cases.extend(
        names
            .into_iter()
            .map(|name| (name, b"a\n".into(), b"b\n".into())),
    );
    let files = cases
        .iter()
        .map(|(name, before, _)| (*name, before.as_slice()))
        .collect::<Vec<_>>();
    let temp = repository(&files);
    let dir = temp.path();
    // Pilihan pengguna yang akan mengubah isi atau bentuk patch.
    for (key, value) in [
        ("apply.whitespace", "fix"),
        ("apply.ignoreWhitespace", "change"),
        ("core.whitespace", "trailing-space,cr-at-eol"),
        ("diff.context", "0"),
        ("diff.noprefix", "true"),
        ("color.ui", "always"),
    ] {
        git(dir, &["config", key, value]);
    }
    for (name, before, after) in &cases {
        write(dir, name, after);
        let (file, hunks) = parts(dir, Area::Unstaged, name);
        assert!(!hunks.is_empty(), "{name}");
        for hunk in &hunks {
            stage_hunk(dir, &file, hunk).unwrap_or_else(|error| panic!("{name}: {error}"));
        }
        assert_eq!(&staged(dir, name), after, "stage {name}");

        let (file, hunks) = parts(dir, Area::Staged, name);
        for hunk in &hunks {
            unstage_hunk(dir, &file, hunk).unwrap_or_else(|error| panic!("{name}: {error}"));
        }
        assert_eq!(&staged(dir, name), before, "unstage {name}");
        assert_eq!(&fs::read(dir.join(name)).unwrap(), after, "{name}");

        let (file, hunks) = parts(dir, Area::Unstaged, name);
        for hunk in &hunks {
            discard_hunk(dir, &file, hunk).unwrap_or_else(|error| panic!("{name}: {error}"));
        }
        assert_eq!(&fs::read(dir.join(name)).unwrap(), before, "discard {name}");
    }
    assert!(status(dir).unstaged.is_empty());
}

#[test]
fn converted_line_endings_are_kept_in_the_folder() {
    let before = numbered(30);
    let temp = repository(&[("a.txt", before.as_bytes())]);
    let dir = temp.path();
    git(dir, &["config", "core.autocrlf", "true"]);
    let crlf = |text: &str| text.replace('\n', "\r\n");
    let after = before
        .replace("line 3\n", "edit 3\n")
        .replace("line 28\n", "edit 28\n");
    write(dir, "a.txt", crlf(&after));

    let (file, hunks) = parts(dir, Area::Unstaged, "a.txt");
    assert_eq!(hunks.len(), 2);
    stage_hunk(dir, &file, &hunks[0]).unwrap();
    discard_hunk(dir, &file, &hunks[1]).unwrap();
    let expected = before.replace("line 3\n", "edit 3\n");
    assert_eq!(staged(dir, "a.txt"), expected.as_bytes());
    assert_eq!(
        fs::read_to_string(dir.join("a.txt")).unwrap(),
        crlf(&expected)
    );
}

#[test]
fn a_part_that_changed_meanwhile_is_left_alone() {
    let temp = repository(&[("a.txt", b"one\ntwo\n")]);
    let dir = temp.path();
    write(dir, "a.txt", "one\nedit\n");
    let (file, hunks) = parts(dir, Area::Unstaged, "a.txt");
    write(dir, "a.txt", "one\nedit again\n");

    for act in [stage_hunk, discard_hunk] {
        let reason = message(act(dir, &file, &hunks[0]));
        assert!(
            reason.contains("has changed since it was shown"),
            "{reason}"
        );
    }
    assert_eq!(staged(dir, "a.txt"), b"one\ntwo\n");
    assert_eq!(fs::read(dir.join("a.txt")).unwrap(), b"one\nedit again\n");
}

#[test]
fn parts_are_only_offered_where_they_can_be_chosen() {
    let text = numbered(20);
    let temp = repository(&[
        ("remove.txt", b"h\n"),
        ("binary", b"\0one"),
        ("old.txt", text.as_bytes()),
    ]);
    let dir = temp.path();
    write(dir, "new.txt", "new\n");
    fs::remove_file(dir.join("remove.txt")).unwrap();
    write(dir, "binary", b"\0two");
    for name in ["new.txt", "remove.txt", "binary"] {
        assert!(parts(dir, Area::Unstaged, name).1.is_empty(), "{name}");
    }

    // Isi file yang diganti namanya bisa dikeluarkan tanpa namanya.
    git(dir, &["mv", "old.txt", "new name.txt"]);
    write(dir, "new name.txt", text.replace("line 9\n", "edit\n"));
    git(dir, &["add", "new name.txt"]);
    let (file, hunks) = parts(dir, Area::Staged, "new name.txt");
    assert_eq!(file.kind, ChangeKind::Renamed);
    unstage_hunk(dir, &file, &hunks[0]).unwrap();
    assert_eq!(staged(dir, "new name.txt"), text.as_bytes());
    assert_eq!(
        change(dir, Area::Staged, "new name.txt").kind,
        ChangeKind::Renamed
    );
}

#[test]
fn a_conflict_has_no_parts_and_cannot_be_discarded() {
    let temp = repository(&[("a.txt", b"initial\n")]);
    let dir = temp.path();
    git(dir, &["switch", "-qc", "other"]);
    save(dir, "a.txt", "other\n");
    git(dir, &["switch", "-q", "main"]);
    save(dir, "a.txt", "main\n");
    let merge = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["merge", "-q", "other"])
        .output()
        .unwrap();
    assert!(!merge.status.success());

    let before = fs::read(dir.join("a.txt")).unwrap();
    let (file, hunks) = parts(dir, Area::Conflicts, "a.txt");
    assert!(hunks.is_empty());
    message(discard(dir, &[file], &NoTrash));
    assert_eq!(fs::read(dir.join("a.txt")).unwrap(), before);
}

#[test]
fn discarding_goes_back_to_the_staged_version() {
    let mut files: Vec<(&str, &[u8])> = vec![
        ("a.txt", b"initial\n"),
        ("b.txt", b"initial\n"),
        ("remove/h.txt", b"initial\n"),
    ];
    files.extend(ODD_NAMES.map(|name| (name, b"initial\n".as_slice())));
    let temp = repository(&files);
    let dir = temp.path();
    write(dir, "a.txt", "staged\n");
    write(dir, "staged-new", "staged\n");
    git(dir, &["add", "a.txt", "staged-new"]);
    for name in ["a.txt", "b.txt", "staged-new"].iter().chain(&ODD_NAMES) {
        write(dir, name, "edit\n");
    }
    fs::remove_dir_all(dir.join("remove")).unwrap();

    let chosen = status(dir)
        .unstaged
        .into_iter()
        .filter(|change| change.path != Path::new("b.txt"))
        .collect::<Vec<_>>();
    assert_eq!(chosen.len(), 3 + ODD_NAMES.len());
    discard(dir, &chosen, &NoTrash).unwrap();

    let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap();
    assert_eq!(read("a.txt"), "staged\n");
    assert_eq!(read("staged-new"), "staged\n");
    assert_eq!(read("remove/h.txt"), "initial\n");
    assert_eq!(read("b.txt"), "edit\n");
    for name in ODD_NAMES {
        assert_eq!(read(name), "initial\n", "{name}");
    }
    let after = status(dir);
    assert_eq!(after.unstaged.len(), 1);
    assert_eq!(after.staged.len(), 2);
}

#[test]
fn new_files_go_to_the_trash() {
    let temp = repository(&[("a.txt", b"initial\n")]);
    let dir = temp.path();
    write(dir, "a.txt", "edit\n");
    write(dir, "folder/new.txt", "new\n");
    write(dir, "added.txt", "new\n");
    git(dir, &["add", "--intent-to-add", "added.txt"]);
    let changes = status(dir).unstaged;
    assert_eq!(changes.len(), 3);

    let bin = Bin::default();
    discard(dir, &changes, &bin).unwrap();
    let mut trashed = bin.moved.into_inner();
    trashed.sort();
    assert_eq!(trashed, [dir.join("added.txt"), dir.join("folder/new.txt")]);
    let after = status(dir);
    assert!(after.unstaged.is_empty() && after.staged.is_empty());
}

/// Isi folder kerja, urut dan tanpa `.git`.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.ends_with(".git") {
                continue;
            } else if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(dir).unwrap().to_str().unwrap();
                found.push((name.replace('\\', "/"), fs::read(&path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

/// Tiga file baru, satu diubah, dan satu dihapus.
fn mixed_changes() -> (tempfile::TempDir, Vec<Change>) {
    let temp = repository(&[("old.txt", b"initial\n"), ("remove.txt", b"initial\n")]);
    let dir = temp.path();
    write(dir, "old.txt", "edit\n");
    fs::remove_file(dir.join("remove.txt")).unwrap();
    for name in ["new-1.txt", "new-2.txt", "new-3.txt"] {
        write(dir, name, "new\n");
    }
    // Dicatat di area stage tanpa isinya, jadi ikut perlu dibersihkan.
    git(dir, &["add", "--intent-to-add", "new-1.txt"]);
    let mut changes = status(dir).unstaged;
    changes.sort_by(|one, other| one.path.cmp(&other.path));
    assert_eq!(changes.len(), 5);
    (temp, changes)
}

#[test]
fn a_file_that_cannot_be_trashed_stops_the_rest() {
    let (temp, changes) = mixed_changes();
    let dir = temp.path();
    let bin = Bin {
        broken: Some("new-2.txt"),
        ..Bin::default()
    };
    let reason = message(discard(dir, &changes, &bin));
    assert_eq!(
        reason,
        "new-2.txt could not be moved to the Trash. The disk is full.\n\
         Already in the Trash: new-1.txt.\n\
         Not touched: new-3.txt, old.txt, remove.txt."
    );
    let left = files(dir).into_iter().map(|(name, _)| name);
    assert_eq!(
        left.collect::<Vec<_>>(),
        ["new-2.txt", "new-3.txt", "old.txt"]
    );
    assert_eq!(fs::read(dir.join("old.txt")).unwrap(), b"edit\n");
    // Yang sudah dipindahkan tidak muncul sebagai file yang terhapus.
    let mut names = status(dir).unstaged;
    names.sort_by(|one, other| one.path.cmp(&other.path));
    assert_eq!(names.len(), 4, "{names:?}");
    assert!(!names.iter().any(|name| name.path.ends_with("new-1.txt")));

    // Setelah masalahnya hilang, sisanya bisa dibuang seperti biasa.
    discard(dir, &names, &Bin::default()).unwrap();
    assert!(status(dir).is_clean());
}

#[test]
fn known_obstacles_are_found_before_anything_changes() {
    let (temp, changes) = mixed_changes();
    let dir = temp.path();
    let before = files(dir);
    let nothing_happens = |bin: &Bin, expected: &str| {
        let reason = message(discard(dir, &changes, bin));
        assert!(reason.contains(expected), "{reason}");
        assert!(bin.moved.borrow().is_empty());
        assert_eq!(files(dir), before);
    };
    let refused = Bin {
        refused: Some("new-3.txt"),
        ..Bin::default()
    };
    nothing_happens(
        &refused,
        "so nothing was discarded. This disk has no Trash.",
    );
    let first = Bin {
        broken: Some("new-1.txt"),
        ..Bin::default()
    };
    nothing_happens(&first, "so nothing was discarded. The disk is full.");

    // Git lain sedang menulis area stage.
    let lock = dir.join(".git/index.lock");
    fs::write(&lock, "").unwrap();
    nothing_happens(&Bin::default(), "Another Git process");
    fs::remove_file(lock).unwrap();

    // Folder di tempat file yang akan dikembalikan.
    write(dir, "remove.txt/important", "unsaved\n");
    let changes = status(dir).unstaged;
    let bin = Bin::default();
    let reason = message(discard(dir, &changes, &bin));
    assert!(reason.contains("remove.txt is in its place"), "{reason}");
    assert!(bin.moved.borrow().is_empty());
}

#[test]
fn edits_made_after_it_was_shown_are_never_discarded() {
    let names = ["a.txt", "stage.txt", "remove.txt"];
    let temp = repository(&names.map(|name| (name, b"initial\n".as_slice())));
    let dir = temp.path();
    let show = || {
        git(dir, &["reset", "-q"]);
        write(dir, "a.txt", "edit\n");
        write(dir, "stage.txt", "stage\n");
        git(dir, &["add", "stage.txt"]);
        write(dir, "stage.txt", "edit\n");
        let _ = fs::remove_file(dir.join("remove.txt"));
        write(dir, "new.txt", "new\n");
        let shown = status(dir).unstaged;
        assert_eq!(shown.len(), 4);
        shown
    };
    let contents = || {
        let read = |name: &str| fs::read(dir.join(name)).ok();
        [
            read("a.txt"),
            read("stage.txt"),
            read("remove.txt"),
            read("new.txt"),
        ]
    };
    // Nama yang disebut, lalu apa yang terjadi selagi dialognya terbuka.
    let meanwhile: [(&str, &dyn Fn()); 6] = [
        ("a.txt", &|| write(dir, "a.txt", "edit\nagain\n")),
        // Panjangnya sama persis.
        ("a.txt", &|| write(dir, "a.txt", "EDIT\n")),
        ("stage.txt", &|| {
            git(dir, &["reset", "-q", "stage.txt"]);
        }),
        ("a.txt", &|| {
            git(dir, &["add", "a.txt"]);
        }),
        ("remove.txt", &|| write(dir, "remove.txt", "rewritten\n")),
        ("new.txt", &|| write(dir, "new.txt", "already filled\n")),
    ];
    for (name, act) in meanwhile {
        let shown = show();
        act();
        let before = contents();
        let reason = message(discard(dir, &shown, &NoTrash));
        assert!(
            reason.starts_with(&format!("{name} has changed since it was shown")),
            "{reason}"
        );
        assert_eq!(contents(), before, "{name}");
    }

    discard(dir, &show(), &Bin::default()).unwrap();
    assert!(status(dir).unstaged.is_empty());
}

#[test]
fn files_in_the_way_are_not_deleted() {
    let temp = repository(&[("a", b"initial\n"), ("d/content", b"initial\n")]);
    let dir = temp.path();
    // Git tidak menampilkan `a/penting` sebagai file baru.
    fs::remove_file(dir.join("a")).unwrap();
    write(dir, "a/important", "unsaved\n");
    let file = change(dir, Area::Unstaged, "a");
    let reason = message(discard(dir, &[file], &NoTrash));
    assert!(reason.contains("a is in its place"), "{reason}");
    assert!(dir.join("a/important").exists());

    // File baru di tempat folder lama ikut dipilih, jadi boleh dibuang.
    fs::remove_dir_all(dir.join("a")).unwrap();
    fs::remove_dir_all(dir.join("d")).unwrap();
    write(dir, "d", "new\n");
    let deleted = change(dir, Area::Unstaged, "d/content");
    message(discard(dir, &[deleted], &NoTrash));
    assert_eq!(fs::read(dir.join("d")).unwrap(), b"new\n");
    discard(dir, &status(dir).unstaged, &Bin::default()).unwrap();
    assert_eq!(fs::read(dir.join("d/content")).unwrap(), b"initial\n");
    assert!(status(dir).unstaged.is_empty());
}

#[test]
fn submodules_and_nested_repositories_are_never_discarded() {
    let remotes = Remotes::new(&["parent", "module"]);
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
    save(&submodule, "a.txt", "new\n");
    write(&submodule, "work.txt", "unsaved\n");
    let nested = parent_repo.join("nested");
    fs::create_dir(&nested).unwrap();
    git(&nested, &["init", "-qb", "main"]);
    configure(&nested);
    save(&nested, "a.txt", "own\n");

    let changes = status(&parent_repo).unstaged;
    assert_eq!(changes.len(), 2, "{changes:?}");
    for change in changes {
        assert!(!change.can_discard(), "{change:?}");
        message(discard(&parent_repo, &[change], &NoTrash));
    }
    assert_eq!(fs::read(submodule.join("a.txt")).unwrap(), b"new\n");
    assert!(submodule.join("work.txt").exists());
    assert!(nested.join("a.txt").exists());
}

/// Symlink dan izin eksekusi, yang di Windows tidak ada di folder kerja.
#[cfg(unix)]
mod unix {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    use super::*;

    #[test]
    fn permissions_are_not_part_of_the_content() {
        let temp = repository(&[("mode", b"a\n")]);
        let dir = temp.path();
        fs::set_permissions(dir.join("mode"), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(parts(dir, Area::Unstaged, "mode").1.is_empty());

        write(dir, "mode", "b\n");
        let (file, hunks) = parts(dir, Area::Unstaged, "mode");
        stage_hunk(dir, &file, &hunks[0]).unwrap();
        assert_eq!(staged(dir, "mode"), b"b\n");
        assert!(git(dir, &["ls-files", "--stage", "mode"]).starts_with("100644"));
    }

    #[test]
    fn a_file_replaced_by_a_symlink_is_brought_back_whole() {
        let temp = repository(&[("a.txt", b"initial\n"), ("type", b"initial\n")]);
        let dir = temp.path();
        fs::remove_file(dir.join("type")).unwrap();
        symlink("a.txt", dir.join("type")).unwrap();

        let (file, hunks) = parts(dir, Area::Unstaged, "type");
        assert!(hunks.is_empty());
        discard(dir, &[file], &NoTrash).unwrap();
        assert!(!dir.join("type").is_symlink());
        assert_eq!(fs::read(dir.join("type")).unwrap(), b"initial\n");
        assert!(status(dir).is_clean());
    }

    fn lock(folder: &Path, locked: bool) {
        let mode = if locked { 0o555 } else { 0o755 };
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn a_locked_folder_is_found_before_anything_changes() {
        let temp = repository(&[("a.txt", b"initial\n"), ("locked/k.txt", b"initial\n")]);
        let dir = temp.path();
        for name in ["a.txt", "locked/k.txt", "new.txt"] {
            write(dir, name, "edit\n");
        }
        let changes = status(dir).unstaged;
        let before = files(dir);
        lock(&dir.join("locked"), true);
        let bin = Bin::default();
        let reason = message(discard(dir, &changes, &bin));
        lock(&dir.join("locked"), false);
        assert!(reason.contains("locked is read-only"), "{reason}");
        assert!(bin.moved.borrow().is_empty());
        assert_eq!(files(dir), before);
    }

    /// Folder yang terkunci setelah diperiksa, tepat saat file dipindahkan.
    struct LateLock<'a>(&'a Path, Bin);

    impl gitok_core::Trash for LateLock<'_> {
        fn name(&self) -> &str {
            "Trash"
        }

        fn check(&self, _: &Path) -> Result<(), String> {
            Ok(())
        }

        fn put(&self, path: &Path) -> Result<(), String> {
            lock(self.0, true);
            self.1.put(path)
        }
    }

    #[test]
    fn a_failure_while_restoring_says_what_is_left() {
        let temp = repository(&[("a.txt", b"initial\n"), ("locked/k.txt", b"initial\n")]);
        let dir = temp.path();
        for name in ["a.txt", "locked/k.txt", "new.txt"] {
            write(dir, name, "edit\n");
        }
        let changes = status(dir).unstaged;
        let folder = dir.join("locked");
        let result = discard(dir, &changes, &LateLock(&folder, Bin::default()));
        lock(&folder, false);
        let reason = message(result);
        assert!(
            reason.ends_with(
                "Already in the Trash: new.txt.\nRestored: a.txt.\nNot restored: locked/k.txt."
            ),
            "{reason}"
        );
        assert_eq!(fs::read(dir.join("a.txt")).unwrap(), b"initial\n");
        assert_eq!(fs::read(dir.join("locked/k.txt")).unwrap(), b"edit\n");
    }
}

#[test]
fn adjacent_lines_move_independently_in_both_directions() {
    for (before, after, partial, selected) in [
        (
            "a\nb\nc\n",
            "A\nB\nc\n",
            "A\nb\nc\n",
            vec![true, false, true, false],
        ),
        (
            "a\nb\nc\n",
            "A\nB\nc\n",
            "a\nB\nc\n",
            vec![false, true, false, true],
        ),
        (
            "x\nx\nx\nx\nx\n",
            "x\nY\nx\nZ\nx\n",
            "x\nx\nx\nZ\nx\n",
            vec![false, false, true, true],
        ),
        (
            "a\r\nb\r\n",
            "A\r\nB\r\n",
            "A\r\nb\r\n",
            vec![true, false, true, false],
        ),
        ("a\nb", "A\nB", "a\nB", vec![false, true, false, true]),
        ("a\nb\n", "A\nB", "A\nb\n", vec![true, false, true, false]),
        ("x\n", "one\ntwo\nx\n", "one\nx\n", vec![true, false]),
        ("one\ntwo\nx\n", "x\n", "two\nx\n", vec![true, false]),
        ("", "one\ntwo\n", "two\n", vec![false, true]),
        ("one\ntwo\n", "", "one\n", vec![false, true]),
    ] {
        let temp = repository(&[("a.txt", before.as_bytes())]);
        let dir = temp.path();
        write(dir, "a.txt", after);
        let (file, hunks) = parts(dir, Area::Unstaged, "a.txt");
        let pick = hunks[0].select_lines(selected.clone()).unwrap();
        stage_hunk(dir, &file, &pick).unwrap();
        assert_eq!(
            staged(dir, "a.txt"),
            partial.as_bytes(),
            "{:?}",
            hunks[0].text
        );
        stage(dir, &[file]).unwrap();
        let (file, hunks) = parts(dir, Area::Staged, "a.txt");
        let pick = hunks[0]
            .select_lines(selected.into_iter().map(|v| !v).collect())
            .unwrap();
        unstage_hunk(dir, &file, &pick).unwrap();
        assert_eq!(
            staged(dir, "a.txt"),
            partial.as_bytes(),
            "{:?}",
            hunks[0].text
        );
        assert_eq!(fs::read(dir.join("a.txt")).unwrap(), after.as_bytes());
    }
}

#[test]
fn line_selection_rejects_a_changed_diff_even_outside_the_hunk() {
    let before = numbered(40);
    let temp = repository(&[("a.txt", before.as_bytes())]);
    let dir = temp.path();
    let after = before.replace("line 3\n", "new\n");
    write(dir, "a.txt", &after);
    let (file, hunks) = parts(dir, Area::Unstaged, "a.txt");
    let selected = hunks[0].select_lines(vec![false, true]).unwrap();
    let later = format!("{after}another edit\n");
    write(dir, "a.txt", &later);
    assert!(message(stage_hunk(dir, &file, &selected)).contains("select lines again"));
    assert_eq!(staged(dir, "a.txt"), before.as_bytes());
    assert_eq!(fs::read(dir.join("a.txt")).unwrap(), later.as_bytes());
}

#[test]
fn stale_unstage_preserves_the_new_index_and_worktree() {
    let temp = repository(&[("file", b"old\n")]);
    let dir = temp.path();
    write(dir, "file", "one\ntwo\n");
    git(dir, &["add", "file"]);
    let (file, hunks) = parts(dir, Area::Staged, "file");
    let pick = hunks[0].select_lines(vec![true, true, false]).unwrap();
    write(dir, "file", "replaced\n");
    git(dir, &["add", "file"]);
    write(dir, "file", "working\n");
    assert!(message(unstage_hunk(dir, &file, &pick)).contains("select lines again"));
    assert_eq!(staged(dir, "file"), b"replaced\n");
    assert_eq!(fs::read(dir.join("file")).unwrap(), b"working\n");
}

#[test]
fn a_missing_newline_cannot_join_two_selected_lines() {
    let temp = repository(&[("file", b"old")]);
    let dir = temp.path();
    write(dir, "file", "new");
    let (file, hunks) = parts(dir, Area::Unstaged, "file");
    assert!(hunks[0].select_lines(vec![false, false]).is_none());
    assert!(hunks[0].select_lines(vec![true]).is_none());
    let pick = hunks[0].select_lines(vec![false, true]).unwrap();
    assert!(message(stage_hunk(dir, &file, &pick)).contains("both sides"));
    assert_eq!(staged(dir, "file"), b"old");
    assert_eq!(fs::read(dir.join("file")).unwrap(), b"new");
}

#[test]
fn discard_rechecks_content_even_when_size_and_mtime_match() {
    for all in [false, true] {
        let temp = repository(&[("last.txt", b"original")]);
        let dir = temp.path();
        if all {
            write(dir, "first.txt", "keep");
        }
        write(dir, "last.txt", "one");
        let shown = status(dir).unstaged;
        let path = dir.join("last.txt");
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        write(dir, "last.txt", "two");
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), modified);
        let bin = Bin::default();
        let error = discard(dir, &shown, &bin).unwrap_err().to_string();
        assert!(
            error.contains("last.txt") && error.contains("nothing was discarded"),
            "{error}"
        );
        assert_eq!(fs::read(path).unwrap(), b"two");
        if all {
            assert_eq!(fs::read(dir.join("first.txt")).unwrap(), b"keep");
        }
        assert!(bin.moved.borrow().is_empty());
    }
}

#[cfg(unix)]
#[test]
fn an_unreadable_file_blocks_the_whole_discard() {
    use std::os::unix::fs::PermissionsExt;
    let temp = repository(&[("a", b"initial")]);
    let dir = temp.path();
    write(dir, "a", "edit");
    write(dir, "private", "unreadable");
    let path = dir.join("private");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(&path).is_ok() {
        return;
    }
    let shown = status(dir).unstaged;
    let bin = Bin::default();
    let error = discard(dir, &shown, &bin).unwrap_err().to_string();
    assert!(
        error.contains("private") && error.contains("verified"),
        "{error}"
    );
    assert!(path.exists());
    assert!(bin.moved.borrow().is_empty());
    assert_eq!(fs::read(dir.join("a")).unwrap(), b"edit");
}
