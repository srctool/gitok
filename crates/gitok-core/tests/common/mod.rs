//! Dipakai oleh beberapa berkas tes; tidak semuanya memakai semuanya.
#![allow(dead_code)]

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use gitok_core::{Cancel, GitError, Pulled, PushTarget, RepoState, RepoStatus, Trash, Workspace};
use tempfile::TempDir;

/// Nama yang akan salah bila dianggap pola, opsi, atau baris. Windows menolak
/// sebagian karakternya, jadi di sana dipakai padanan yang sah.
#[cfg(not(windows))]
pub const ODD_NAMES: [&str; 5] = ["*.txt", ":(top)a", "-rf", "two\nlines", "é space.txt"];
#[cfg(windows)]
pub const ODD_NAMES: [&str; 5] = [
    "[r]emove.txt",
    "[ab].txt",
    "-rf",
    "%PATH% ^&",
    "é space.txt",
];

pub fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

pub fn status(dir: &Path) -> RepoStatus {
    let workspace = Workspace::open(dir).unwrap();
    match &workspace.root().state {
        RepoState::Ready(status) => status.clone(),
        state => panic!("{state:?}"),
    }
}

/// Commit seperti yang dilakukan pengguna yang melihat keadaan terbaru.
/// Mengembalikan hash singkatnya.
pub fn commit(dir: &Path, message: &str) -> Result<Option<String>, GitError> {
    gitok_core::commit(dir, message, status(dir).ongoing, &Cancel::default())
}

pub fn fetch(dir: &Path) -> Result<(), GitError> {
    gitok_core::fetch(dir, &Cancel::default())
}

pub fn pull(dir: &Path) -> Result<Pulled, GitError> {
    gitok_core::pull(dir, &status(dir).branch.label(), None, &Cancel::default())
}

pub fn push(dir: &Path) -> Result<(), GitError> {
    let target = status(dir).branch.push_target();
    // Tanpa branch, isinya tidak berpengaruh.
    let target = target.unwrap_or(PushTarget {
        branch: String::new(),
        commit: String::new(),
        push_config: Default::default(),
    });
    gitok_core::push(dir, &target, &Cancel::default())
}

/// Repo dengan satu commit berisi `files`.
pub fn repository(files: &[(&str, &[u8])]) -> TempDir {
    let temp = TempDir::new().unwrap();
    git(temp.path(), &["init", "-qb", "main"]);
    configure(temp.path());
    for (name, content) in files {
        write(temp.path(), name, content);
    }
    git(temp.path(), &["add", "-A"]);
    git(temp.path(), &["commit", "-qm", "initial"]);
    temp
}

pub fn write(dir: &Path, name: &str, content: impl AsRef<[u8]>) {
    let path = dir.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// Letak `path` yang sebenarnya, dengan bentuk seperti yang dilaporkan git.
/// Folder sementara di macOS adalah symlink, dan di Windows namanya bisa
/// disingkat.
pub fn real(path: &Path) -> PathBuf {
    let real = fs::canonicalize(path).unwrap();
    // Awalan khas Windows yang tidak dipakai git.
    match real.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(plain) => plain.into(),
        None => real,
    }
}

/// Pasang hook. Git for Windows menjalankannya tanpa izin eksekusi.
pub fn hook(path: &Path, script: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, format!("#!/bin/sh\n{script}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// Trash yang mencatat isinya, dan bermasalah untuk nama tertentu.
#[derive(Default)]
pub struct Bin {
    pub moved: RefCell<Vec<PathBuf>>,
    /// Sudah diketahui tidak bisa dipindahkan.
    pub refused: Option<&'static str>,
    /// Baru gagal saat dipindahkan.
    pub broken: Option<&'static str>,
}

impl Trash for Bin {
    fn name(&self) -> &str {
        "Trash"
    }

    fn check(&self, path: &Path) -> Result<(), String> {
        match self.refused {
            Some(name) if path.ends_with(name) => Err("This disk has no Trash.".into()),
            _ => Ok(()),
        }
    }

    fn put(&self, path: &Path) -> Result<(), String> {
        if self.broken.is_some_and(|name| path.ends_with(name)) {
            return Err("The disk is full.".into());
        }
        self.moved.borrow_mut().push(path.to_owned());
        fs::remove_file(path).map_err(|error| error.to_string())
    }
}

/// Untuk perubahan yang tidak boleh sampai ke Trash.
pub struct NoTrash;

impl Trash for NoTrash {
    fn name(&self) -> &str {
        "Trash"
    }

    fn check(&self, path: &Path) -> Result<(), String> {
        panic!("{} moved to Trash", path.display())
    }

    fn put(&self, path: &Path) -> Result<(), String> {
        self.check(path)
    }
}

/// Folder berisi remote `<nama>.git` dan beberapa klonnya.
pub struct Remotes(TempDir);

impl Remotes {
    pub fn new(names: &[&str]) -> Self {
        let temp = TempDir::new().unwrap();
        for name in names {
            let remote = temp.path().join(format!("{name}.git"));
            fs::create_dir(&remote).unwrap();
            git(&remote, &["init", "-q", "--bare", "-b", "main"]);
        }
        Self(temp)
    }

    /// Simulasikan server menerima main tanpa balasan ke klien. Push melalui
    /// URL yang sama dengan origin juga bisa memperbarui tracking ref klien.
    pub fn accept_main(&self, name: &str, repo: &Path) {
        let remote = self.path().join(format!("{name}.git"));
        let tracking = git(repo, &["rev-parse", "origin/main"]);
        git(
            &remote,
            &[
                "fetch",
                "--quiet",
                "--no-recurse-submodules",
                repo.to_str().unwrap(),
                "refs/heads/main:refs/heads/main",
            ],
        );
        assert_eq!(git(repo, &["rev-parse", "origin/main"]), tracking);
        assert_eq!(
            git(&remote, &["rev-parse", "main"]),
            git(repo, &["rev-parse", "main"])
        );
    }

    pub fn url(&self, name: &str) -> String {
        self.0
            .path()
            .join(format!("{name}.git"))
            .display()
            .to_string()
    }

    pub fn path(&self) -> PathBuf {
        real(self.0.path())
    }

    pub fn clone(&self, name: &str, folder: &str) -> PathBuf {
        let path = self.path().join(folder);
        git(
            self.0.path(),
            &[
                "clone",
                "-q",
                // Bawaan Git for Windows. Diatur sesudah klon, filenya sudah
                // telanjur berubah.
                "-c",
                "core.autocrlf=false",
                &self.url(name),
                path.to_str().unwrap(),
            ],
        );
        configure(&path);
        path
    }

    /// Dua klon dari remote yang sama, dengan satu commit yang sudah di-push.
    pub fn pair(&self, name: &str) -> (PathBuf, PathBuf) {
        let first = self.clone(name, "first");
        save(&first, "a.txt", "initial\n");
        push(&first).unwrap();
        (first, self.clone(name, "second"))
    }
}

/// Diatur per repo supaya tidak bergantung pada konfigurasi komputer ini.
pub fn configure(dir: &Path) {
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("commit.gpgsign", "false"),
        ("core.hooksPath", ".git/hooks"),
        ("core.autocrlf", "false"),
        ("push.default", "simple"),
    ] {
        git(dir, &["config", key, value]);
    }
}

/// Tulis satu file lalu commit.
pub fn save(dir: &Path, name: &str, content: &str) {
    fs::write(dir.join(name), content).unwrap();
    git(dir, &["add", "--", name]);
    git(dir, &["commit", "-qm", &format!("{name}: {content}")]);
}
