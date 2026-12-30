//! Git, hook, dan alat yang dipanggilnya harus berjalan sama, baik Gitok
//! dibuka dari Finder atau peluncur desktop maupun dari terminal.

mod common;

use std::{
    ffi::{OsStr, OsString},
    fs,
    io::{BufRead as _, BufReader, Read as _, Write as _},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use common::{Remotes, commit, fetch, git, hook, push, repository, write};
use gitok_core::{Workspace, stage};
use tempfile::TempDir;

/// Environment hanya dibaca sekali per proses, jadi setiap keadaan dijalankan
/// di proses sendiri lewat tes [`probe`].
const REPO: &str = "GITOK_TEST_REPO";
const STEPS: &str = "GITOK_TEST_STEPS";
/// Jauh di atas yang dibutuhkan, tetapi tetap terbatas bila ada yang menunggu
/// jawaban.
const PATIENCE: Duration = Duration::from_secs(if cfg!(windows) { 60 } else { 20 });

#[test]
#[ignore = "invoked by a different test in this file"]
fn probe() {
    let (Some(repo), Ok(steps)) = (std::env::var_os(REPO), std::env::var(STEPS)) else {
        return;
    };
    let repo = PathBuf::from(repo);
    for step in steps.split(' ') {
        let result = match step {
            "check" => gitok_core::probe_git(None, false).map(drop),
            "agent" => gitok_core::Agent::Claude
                .check_program(None, &gitok_core::Cancel::default())
                .map(drop)
                .map_err(gitok_core::GitError::Failed),
            "retry" => gitok_core::probe_git(None, true).map(drop),
            "stage" => Workspace::open(&repo)
                .and_then(|workspace| stage(&repo, &workspace.root().status().unwrap().unstaged)),
            "commit" => commit(&repo, "from Gitok").map(drop),
            "fetch" => fetch(&repo),
            "push" => push(&repo),
            "open" => Workspace::open(&repo).map(drop),
            _ => unreachable!("{step}"),
        };
        match result {
            Ok(()) => println!("[{step}] ok"),
            Err(error) => println!("[{step}] failed: {error}"),
        }
    }
}

struct Computer {
    home: TempDir,
    repo: TempDir,
}

impl Computer {
    fn new() -> Self {
        let this = Self {
            home: TempDir::new().unwrap(),
            repo: repository(&[("a.txt", b"initial\n")]),
        };
        fs::create_dir(this.tools()).unwrap();
        this
    }

    /// Hanya ada di PATH shell pengguna, seperti `/opt/homebrew/bin`.
    fn tools(&self) -> PathBuf {
        self.home.path().join("my tools")
    }

    fn tool(&self, name: &str, script: &str) {
        hook(&self.tools().join(name), script);
    }

    fn with_tools(&self, path: OsString) -> OsString {
        let paths = std::env::split_paths(&path);
        std::env::join_paths([self.tools()].into_iter().chain(paths)).unwrap()
    }

    fn probe(&self, steps: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args(["--exact", "probe", "--ignored", "--nocapture"]);
        // Windows membutuhkan sebagian isinya untuk bisa berjalan.
        #[cfg(windows)]
        for name in ["DISPLAY", "GIT_ASKPASS", "SSH_ASKPASS", "SSH_AUTH_SOCK"] {
            command.env_remove(name);
        }
        #[cfg(unix)]
        command.env_clear();
        command
            .env("HOME", self.home.path())
            // Keychain dan pengaturan komputer ini tidak ikut diuji.
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(REPO, self.repo.path())
            .env(STEPS, steps);
        command
    }

    /// Kunci SSH baru yang dibuat dengan `program`.
    fn key(&self, program: &str, name: &str, password: &str) -> String {
        let key = forward(&self.home.path().join(name));
        let make = format!("alias.generate=!'{program}' -q -t ed25519 -N '{password}' -f '{key}'");
        git(self.repo.path(), &["-c", &make, "generate"]);
        key
    }

    /// Tanda tangani commit dengan kunci SSH.
    fn sign_with(&self, program: &str, key: &str) {
        for (name, value) in [
            ("gpg.format", "ssh"),
            ("gpg.ssh.program", program),
            ("user.signingkey", key),
            ("commit.gpgsign", "true"),
        ] {
            git(self.repo.path(), &["config", name, value]);
        }
    }
}

#[cfg(unix)]
impl Computer {
    fn log(&self) -> String {
        fs::read_to_string(self.home.path().join("log")).unwrap_or_default()
    }

    /// Seperti dari Finder: tanpa `TERM`, dengan PATH bawaan sistem.
    fn on_desktop(&self, steps: &str) -> String {
        let shell = self.home.path().join("shell");
        // Argumen keempat adalah perintahnya, seperti pada `sh -l -i -c`.
        let script = format!(
            "PATH=\"{}:$PATH\"; export PATH; eval \"$4\"",
            self.tools().display()
        );
        hook(&shell, &script);
        let mut command = self.probe(steps);
        command
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("SHELL", shell);
        run(command)
    }

    /// Seperti diketik di terminal, dengan terminal sungguhan yang tidak pernah
    /// dijawab.
    fn in_terminal(&self, steps: &str) -> String {
        use rustix::{process, pty};
        use std::os::unix::process::CommandExt as _;
        let control = pty::openpt(pty::OpenptFlags::RDWR | pty::OpenptFlags::NOCTTY).unwrap();
        pty::grantpt(&control).unwrap();
        pty::unlockpt(&control).unwrap();
        let name = pty::ptsname(&control, Vec::new()).unwrap();
        let name = name.to_str().unwrap().to_owned();
        let terminal = fs::File::options().read(true).write(true).open(&name);
        let terminal = terminal.unwrap();

        let mut command = self.probe(steps);
        command
            .env("TERM", "xterm")
            .env("GPG_TTY", name)
            .env("PATH", self.with_tools(std::env::var_os("PATH").unwrap()));
        // SAFETY: keduanya hanya system call.
        unsafe {
            command.pre_exec(move || {
                process::setsid()?;
                process::ioctl_tiocsctty(&terminal)?;
                Ok(())
            });
        }
        run(command)
    }
}

#[cfg(windows)]
impl Computer {
    /// Seperti dari menu Start: tanpa konsol, dengan PATH yang dibuat pemasang
    /// Git for Windows. `git.exe` di sana hanya perantara.
    fn on_desktop(&self, steps: &str) -> String {
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        let programs = git(self.repo.path(), &["--exec-path"]);
        let install = Path::new(&programs).ancestors().nth(3).unwrap();
        let wrapper = install.join("cmd");
        assert!(wrapper.join("git.exe").is_file(), "{wrapper:?}");
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let mut paths = vec![wrapper, system.join("System32"), system];
        // Hanya tes MinGit yang memerlukan alat terpisah. Git tetap berasal
        // dari wrapper yang diuji, tanpa mewarisi seluruh PATH terminal.
        if let Some(helpers) = std::env::var_os("GITOK_TEST_MINGIT_HELPERS") {
            paths.extend(std::env::split_paths(&helpers));
        }
        let path = std::env::join_paths(paths).unwrap();
        self.start(steps, path, DETACHED_PROCESS)
    }

    /// Seperti diketik di terminal, dengan konsol yang tidak pernah dijawab.
    fn in_terminal(&self, steps: &str) -> String {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        self.start(steps, std::env::var_os("PATH").unwrap(), CREATE_NO_WINDOW)
    }

    fn start(&self, steps: &str, path: OsString, console: u32) -> String {
        use std::os::windows::process::CommandExt as _;
        let mut command = self.probe(steps);
        command
            .env("PATH", self.with_tools(path))
            .creation_flags(console);
        run(command)
    }
}

/// Jalankan sampai selesai; gagal bila ternyata menunggu.
fn run(mut command: Command) -> String {
    let start = Instant::now();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut output = String::new();
        let _ = stdout.read_to_string(&mut output);
        let _ = sender.send(output);
    });
    let output = receiver.recv_timeout(PATIENCE);
    // Tanpa ini, yang menunggu tetap berjalan dan menahan folder tesnya.
    #[cfg(windows)]
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .output();
    let _ = child.kill();
    let _ = child.wait();
    output.unwrap_or_else(|_| panic!("still waiting after {:?}", start.elapsed()))
}

/// Bentuk path yang sama artinya bagi git, shell, dan Windows.
fn forward(path: &Path) -> String {
    path.to_str().unwrap().replace('\\', "/")
}

/// `ssh-keygen` yang mungkin dipakai: yang ditemukan git, dan di Windows juga
/// bawaan sistemnya. Cara bertanyanya sama dengan `ssh` di sebelahnya.
fn ssh_programs() -> Vec<String> {
    let mut programs = vec!["ssh-keygen".to_owned()];
    if cfg!(windows) {
        let system = std::env::var("SystemRoot").unwrap();
        let program = Path::new(&system).join(r"System32\OpenSSH\ssh-keygen.exe");
        // Fitur opsional, jadi tidak ada di setiap komputer.
        if program.is_file() || std::env::var_os("CI").is_some() {
            programs.push(forward(&program));
        }
    }
    programs
}

#[cfg(unix)]
fn real_git() -> OsString {
    let output = Command::new("git").arg("--exec-path").output().unwrap();
    let folder = String::from_utf8(output.stdout).unwrap();
    Path::new(folder.trim()).join("git").into_os_string()
}

#[cfg(unix)]
#[test]
fn tools_from_the_login_shell_are_used() {
    let computer = Computer::new();
    let dir = computer.repo.path();
    let git_program = real_git();
    computer.tool(
        "git",
        &format!(
            "echo git >>\"$HOME/log\"\nexec \"{}\" \"$@\"",
            git_program.display()
        ),
    );
    // Pengganti Git LFS, GPG, dan SSH: cukup membuktikan bahwa ditemukan.
    computer.tool(
        "git-lfs",
        "echo lfs >>\"$HOME/log\"\ncat >/dev/null\necho pointer",
    );
    computer.tool(
        "gpg",
        "echo gpg >>\"$HOME/log\"\ncat >/dev/null\necho '[GNUPG:] SIG_CREATED ' >&2\n\
         echo '-----BEGIN PGP SIGNATURE-----'\necho '-----END PGP SIGNATURE-----'",
    );
    computer.tool(
        "ssh",
        "echo ssh >>\"$HOME/log\"\nfor last; do :; done\nexec sh -c \"$last\"",
    );
    computer.tool("checker", "echo hook >>\"$HOME/log\"");
    hook(&dir.join(".git/hooks/pre-commit"), "exec checker");
    for (key, value) in [
        ("filter.lfs.clean", "git-lfs clean -- %f"),
        ("filter.lfs.smudge", "cat"),
        ("filter.lfs.required", "true"),
        ("commit.gpgsign", "true"),
    ] {
        git(dir, &["config", key, value]);
    }
    let origin = repository(&[("b.txt", b"from remote\n")]);
    let url = format!("ssh://test{}", origin.path().display());
    git(dir, &["remote", "add", "origin", &url]);
    write(dir, ".gitattributes", "*.bin filter=lfs\n");
    write(dir, "big.bin", "original content\n");

    let output = computer.on_desktop("stage commit fetch");
    for step in ["stage", "commit", "fetch"] {
        assert!(output.contains(&format!("[{step}] ok")), "{output}");
    }
    let log = computer.log();
    for tool in ["git", "lfs", "hook", "gpg", "ssh"] {
        assert!(log.lines().any(|line| line == tool), "{tool}: {log}");
    }
    assert_eq!(git(dir, &["show", "HEAD:big.bin"]), "pointer");
    assert!(git(dir, &["cat-file", "commit", "HEAD"]).contains("gpgsig"));
    git(dir, &["rev-parse", "origin/main"]);
}

/// Dengan Git LFS dan OpenSSH sungguhan, termasuk hook yang dipasang LFS.
#[test]
fn large_files_and_signatures_work() {
    let computer = Computer::new();
    let dir = computer.repo.path();
    // Alat ini opsional bagi yang mengembangkan Gitok, tetapi selalu ada di CI.
    if std::env::var_os("CI").is_none()
        && !Command::new("git")
            .args(["lfs", "version"])
            .output()
            .is_ok_and(|output| output.status.success())
    {
        eprintln!("skipped: Git LFS is not installed");
        return;
    }
    git(dir, &["lfs", "install", "--local"]);
    let remotes = Remotes::new(&["app"]);
    git(dir, &["remote", "add", "origin", &remotes.url("app")]);
    let key = computer.key("ssh-keygen", "locked", "");
    computer.sign_with("ssh-keygen", &key);
    write(dir, ".gitattributes", "*.bin filter=lfs -text\n");
    write(dir, "big.bin", "original content\n");

    // PATH desktop di Unix tidak memuat Git LFS yang terpasang di sini; itu
    // sudah diuji dengan penggantinya.
    let steps = "stage commit push";
    let output = if cfg!(windows) {
        computer.on_desktop(steps)
    } else {
        computer.in_terminal(steps)
    };
    for step in steps.split(' ') {
        assert!(output.contains(&format!("[{step}] ok")), "{output}");
    }
    let pointer = git(dir, &["show", "HEAD:big.bin"]);
    assert!(
        pointer.starts_with("version https://git-lfs"),
        "{pointer:?}"
    );
    assert!(git(dir, &["cat-file", "commit", "HEAD"]).contains("BEGIN SSH SIGNATURE"));
    // Isinya dikirim oleh hook pre-push milik LFS, bukan oleh git.
    let remote = remotes.path().join("app.git");
    assert_eq!(git(&remote, &["show", "main:big.bin"]), pointer);
    assert!(remote.join("lfs/objects").is_dir());
}

/// Server yang meminta password; mengembalikan alamatnya dan `Authorization`
/// yang diterima.
fn private_server() -> (String, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/app.git", listener.local_addr().unwrap());
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let lines = lines.map_while(Result::ok);
            for line in lines.take_while(|line| !line.is_empty()) {
                if let Some(value) = line.strip_prefix("Authorization: ") {
                    let _ = sender.send(value.to_owned());
                }
            }
            let _ = stream.write_all(
                b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"test\"\r\n\
                  Content-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    });
    (url, receiver)
}

#[test]
fn passwords_come_from_the_credential_helper() {
    let computer = Computer::new();
    let dir = computer.repo.path();
    let (url, received) = private_server();
    git(dir, &["remote", "add", "origin", &url]);

    // Tanpa helper: pengguna diberi tahu caranya, bukan dibiarkan menunggu.
    for output in [computer.on_desktop("fetch"), computer.in_terminal("fetch")] {
        assert!(output.contains("credential helper"), "{output}");
    }
    assert!(received.try_recv().is_err());

    computer.tool(
        "git-credential-test",
        "[ \"$1\" = get ] && printf 'username=test\\npassword=secret\\n'",
    );
    git(dir, &["config", "credential.helper", "test"]);
    computer.on_desktop("fetch");
    assert_eq!(received.try_recv().unwrap(), "Basic dGVzdDpzZWNyZXQ=");
}

#[test]
fn questions_in_the_terminal_are_refused() {
    let computer = Computer::new();
    let dir = computer.repo.path();
    write(dir, "a.txt", "edit\n");
    let pre_commit = dir.join(".git/hooks/pre-commit");
    hook(&pre_commit, "read answer </dev/tty");
    let output = computer.in_terminal("stage commit");
    assert!(output.contains("[commit] failed"), "{output}");
    assert!(output.contains("from a terminal"), "{output}");

    // Kunci SSH yang terkunci, untuk menandatangani dan untuk server.
    fs::remove_file(pre_commit).unwrap();
    git(dir, &["remote", "add", "origin", "ssh://test/app.git"]);
    git(dir, &["config", "ssh.variant", "simple"]);
    for (index, program) in ssh_programs().iter().enumerate() {
        let key = computer.key(program, &format!("locked{index}"), "secret");
        computer.sign_with(program, &key);
        let ask = format!("'{program}' -y -f '{key}' </dev/null #");
        git(dir, &["config", "core.sshCommand", &ask]);
        for output in [
            computer.on_desktop("commit fetch"),
            computer.in_terminal("commit fetch"),
        ] {
            assert!(output.contains("could not be signed"), "{output}");
            assert!(output.contains("[fetch] failed"), "{output}");
        }
    }
}

/// Alasan Gitok memasang `SSH_ASKPASS` di Windows. Bila tes ini gagal, SSH
/// bawaan Windows sudah berubah dan pengalihannya mungkin tidak perlu lagi.
#[cfg(windows)]
#[test]
fn windows_ssh_waits_on_a_hidden_console() {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let computer = Computer::new();
    for program in ssh_programs().iter().skip(1) {
        let key = computer.key(program, "locked", "secret");
        let mut child = Command::new(program)
            .args(["-y", "-f", &key])
            .env_remove("DISPLAY")
            .env_remove("SSH_ASKPASS")
            .env_remove("SSH_ASKPASS_REQUIRE")
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        thread::sleep(Duration::from_secs(3));
        let status = child.try_wait().unwrap();
        let _ = child.kill();
        let _ = child.wait();
        assert!(status.is_none(), "{status:?}");
    }
}

#[cfg(unix)]
#[test]
fn questions_from_gpg_and_ssh_are_refused() {
    let computer = Computer::new();
    let dir = computer.repo.path();
    write(dir, "a.txt", "edit\n");
    // GPG membaca terminal yang disebut `GPG_TTY`, bukan `/dev/tty`.
    computer.tool(
        "gpg",
        "[ -n \"$GPG_TTY\" ] && read passphrase <\"$GPG_TTY\"\n\
         echo 'gpg: signing failed: Inappropriate ioctl for device' >&2\nexit 2",
    );
    git(dir, &["config", "commit.gpgsign", "true"]);
    let output = computer.in_terminal("stage commit");
    assert!(output.contains("could not be signed"), "{output}");

    // Begitu juga SSH yang meminta persetujuan.
    computer.tool(
        "ssh",
        "read answer </dev/tty\necho 'Host key verification failed.' >&2\nexit 255",
    );
    git(dir, &["remote", "add", "origin", "ssh://test/app.git"]);
    let output = computer.in_terminal("fetch");
    assert!(
        output.contains("Verify the SSH host fingerprint"),
        "{output}"
    );
    assert!(!output.contains("is not known yet"), "{output}");
}

#[test]
fn a_missing_git_is_explained() {
    let computer = Computer::new();
    let mut command = computer.probe("open");
    command
        .env("TERM", "xterm")
        .env("PATH", computer.tools().as_os_str() as &OsStr);
    let output = run(command);
    assert!(output.contains("Git was not found"), "{output}");
}

#[test]
fn startup_needs_git_but_never_invokes_gh() {
    for git in [false, true] {
        for gh in [false, true] {
            let computer = Computer::new();
            if git {
                #[cfg(unix)]
                computer.tool("git", "echo git version 2.40.1");
                #[cfg(windows)]
                fs::write(
                    computer.tools().join("git.cmd"),
                    "@echo git version 2.40.1\r\n",
                )
                .unwrap();
            }
            if gh {
                #[cfg(unix)]
                computer.tool("gh", r#"echo called > "$HOME/gh-called""#);
                #[cfg(windows)]
                fs::write(
                    computer.tools().join("gh.cmd"),
                    "@echo called > \"%HOME%\\gh-called\"\r\n",
                )
                .unwrap();
            }
            for terminal in [true, false] {
                let mut probe = computer.probe("check");
                probe.env("PATH", computer.tools()).env_remove("SHELL");
                if terminal {
                    probe.env("TERM", "xterm");
                } else {
                    probe.env_remove("TERM");
                }
                let result = run(probe);
                assert_eq!(result.contains("[check] ok"), git, "{result}");
                assert!(!computer.home.path().join("gh-called").exists());
            }
        }
    }
}

#[cfg(unix)]
#[test]
fn check_again_reads_a_changed_desktop_path() {
    let computer = Computer::new();
    let shell = computer.home.path().join("shell");
    computer.tool("git", "echo git version 2.41.0");
    computer.tool("claude", r#"test "$1" = "--help" && agent-runtime"#);
    computer.tool("agent-runtime", "exit 0");
    hook(
        &shell,
        r#"
        if test -f "$HOME/first"; then
            PATH="$HOME/my tools:$PATH"
        else
            PATH="$HOME/empty"
            echo first > "$HOME/first"
        fi
        printenv() { echo "$PATH"; }
        eval "$4"
    "#,
    );
    let mut command = computer.probe("check agent retry");
    command.env("PATH", "/usr/bin:/bin").env("SHELL", shell);
    let result = run(command);
    assert!(
        result.contains("[check] failed")
            && result.contains("[agent] ok")
            && result.contains("[retry] ok"),
        "{result}"
    );
}
