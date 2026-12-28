//! Menyamakan keadaan git, dari mana pun Gitok dibuka.
//!
//! Aplikasi yang dibuka dari Finder atau Dock hanya mendapat PATH bawaan
//! sistem. Git LFS, GPG, dan program yang dipanggil hook biasanya terpasang di
//! luar itu, sehingga git gagal padahal di terminal berjalan. PATH yang benar
//! hanya diketahui oleh shell login pengguna.
//!
//! Sebaliknya, dari terminal git dan hook bisa bertanya di sana dan menunggu
//! selamanya, padahal pengguna sedang melihat jendela Gitok.

use std::{
    env,
    ffi::{OsStr, OsString},
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{OnceLock, mpsc},
    thread,
    time::{Duration, Instant},
};

/// Shell yang macet tidak boleh menahan aplikasi.
const TIMEOUT: Duration = Duration::from_secs(5);
/// Pembatas, karena file konfigurasi shell boleh mencetak apa saja.
const MARKER: &str = "__GITOK_PATH__";

/// Git di Windows dihentikan paksa dan tidak sempat menghapus kuncinya, sehingga
/// commit yang dibatalkan akan mengunci reponya.
pub const CAN_CANCEL_COMMIT: bool = cfg!(unix);

static PATH: OnceLock<Option<OsString>> = OnceLock::new();

/// Mulai mencari PATH di latar belakang, supaya sudah siap saat dibutuhkan.
pub fn prepare() {
    thread::spawn(path);
}

/// Jalankan `command` tanpa terminal, supaya yang bertanya langsung gagal dan
/// alasannya bisa ditampilkan.
pub(crate) fn detach(command: &mut Command) {
    #[cfg(unix)]
    if in_terminal() {
        use std::os::unix::process::CommandExt as _;
        // SAFETY: `setsid` hanya system call, jadi aman setelah fork. Gagalnya
        // pun tidak berbahaya: terminalnya hanya tetap terhubung.
        unsafe {
            command.pre_exec(|| {
                let _ = rustix::process::setsid();
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // Tanpa ini, setiap perintah membuka jendela konsol sekejap.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
}

/// Di Windows git selalu mendapat konsol, walau tersembunyi: `git.exe` di PATH
/// hanya perantara yang membuatkannya. SSH bawaan Windows bertanya di sana dan
/// menunggu selamanya, kecuali diberi program lain untuk bertanya.
pub(crate) fn refuse_questions(command: &mut Command) {
    #[cfg(windows)]
    {
        // Milik pengguna biasanya membuka jendela, jadi tetap bisa dijawab.
        if env::var_os("SSH_ASKPASS").is_none() {
            // Ada di Git for Windows, dan artinya selalu tidak menjawab.
            command.env("SSH_ASKPASS", "false");
        }
        command.env("SSH_ASKPASS_REQUIRE", "force");
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Seperti [`refuse_questions`], juga bagi yang bertanya lewat jendela atau
/// browser. Untuk pekerjaan yang tidak diminta pengguna.
pub(crate) fn refuse_every_question(command: &mut Command) {
    command
        .env("SSH_ASKPASS", "false")
        .env("SSH_ASKPASS_REQUIRE", "force")
        // Kosong berarti tidak ada, dan mengalahkan `core.askPass`.
        .env("GIT_ASKPASS", "")
        // Git Credential Manager versi lama tidak membaca pengaturan git-nya.
        .env("GCM_INTERACTIVE", "false");
}

/// Jadikan `command` kepala dari kelompok prosesnya sendiri, supaya [`stop`]
/// juga sampai ke SSH dan hook yang dijalankannya.
pub(crate) fn own_group(command: &mut Command) {
    // `setsid` di atas sudah membuatkannya, dan gagal bila didahului ini.
    #[cfg(unix)]
    if !in_terminal() {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = command;
}

/// Jalankan `start`, yang memulai sebuah proses, supaya proses itu menerima
/// semua sinyal. Thread latar belakang di macOS memblokir hampir semuanya, dan
/// proses baru mewarisinya: git tidak bisa diminta berhenti dengan [`stop`], dan
/// hook pengguna tidak menerima sinyalnya sendiri.
#[cfg(unix)]
pub(crate) fn hearing_signals<T>(start: impl FnOnce() -> T) -> T {
    use std::{mem::MaybeUninit, ptr};
    let mut none = MaybeUninit::uninit();
    let mut before = MaybeUninit::uninit();
    // SAFETY: `none` diisi `sigemptyset`, yang tidak bisa gagal, sebelum
    // dibaca. Hanya thread ini yang berubah.
    let is_changed = unsafe {
        libc::sigemptyset(none.as_mut_ptr());
        libc::pthread_sigmask(libc::SIG_SETMASK, none.as_ptr(), before.as_mut_ptr()) == 0
    };
    let result = start();
    if is_changed {
        // SAFETY: `before` sudah diisi oleh panggilan yang berhasil di atas.
        unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, before.as_ptr(), ptr::null_mut()) };
    }
    result
}

#[cfg(not(unix))]
pub(crate) fn hearing_signals<T>(start: impl FnOnce() -> T) -> T {
    start()
}

/// Hentikan `child`, yang dijalankan dengan [`own_group`], beserta semua yang
/// dijalankannya. Tanpa `force`, git sempat menghapus file kuncinya.
#[cfg(unix)]
pub(crate) fn stop(child: &mut Child, force: bool) {
    use rustix::process::{Pid, Signal, kill_process_group};
    let signal = if force { Signal::KILL } else { Signal::TERM };
    // Nomornya belum bisa dipakai proses lain selama `child` belum ditunggu.
    let _ = kill_process_group(Pid::from_child(child), signal);
}

/// Yang dijalankan `child` bisa bertahan setelah `child` sendiri berhenti.
/// Tunggu sampai semuanya selesai, dan paksa yang belum pada `deadline`.
#[cfg(unix)]
pub(crate) fn stop_rest(child: &Child, deadline: Instant) {
    use rustix::process::{Pid, Signal, kill_process_group, test_kill_process_group};
    // Nomor ini tidak diberikan ke proses lain selama kelompoknya masih berisi.
    let group = Pid::from_child(child);
    while test_kill_process_group(group).is_ok() {
        if Instant::now() > deadline {
            let _ = kill_process_group(group, Signal::KILL);
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Di luar Unix, [`stop`] sudah menghentikan semuanya sekaligus.
#[cfg(not(unix))]
pub(crate) fn stop_rest(_: &Child, _: Instant) {}

/// Windows tidak punya permintaan berhenti yang halus untuk proses tanpa
/// jendela. `git.exe` di PATH juga hanya perantara, jadi yang dihentikan harus
/// beserta turunannya.
#[cfg(windows)]
pub(crate) fn stop(child: &mut Child, _: bool) {
    let mut command = Command::new("taskkill");
    command
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach(&mut command);
    if !command.status().is_ok_and(|status| status.success()) {
        let _ = child.kill();
    }
}

/// Aplikasi yang dibuka dari Finder atau Dock tidak mendapat `TERM`.
fn in_terminal() -> bool {
    env::var_os("TERM").is_some()
}

/// Perintah untuk program di komputer ini. Di Flatpak, program itu ada di host.
pub fn program_command(program: impl AsRef<OsStr>) -> Command {
    #[cfg(target_os = "linux")]
    if env::var_os("FLATPAK_ID").is_some() {
        let mut command = Command::new("flatpak-spawn");
        command.args(["--host", "--"]);
        command.arg(program);
        return command;
    }
    Command::new(program)
}

/// Mulai `command` sebagai program yang berdiri sendiri dan tetap hidup setelah
/// Gitok ditutup. Menunggu sebentar, supaya yang langsung gagal bisa dilaporkan.
pub fn launch(mut command: Command) -> io::Result<()> {
    const PATIENCE: Duration = Duration::from_secs(2);

    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach(&mut command);
    own_group(&mut command);
    if let Some(path) = path() {
        command.env("PATH", path);
    }
    let mut child = hearing_signals(|| command.spawn())?;
    let (sender, receiver) = mpsc::channel();
    // Harus ada yang menunggu selama program itu hidup. Bila tidak, yang sudah
    // selesai tertinggal di daftar proses.
    thread::spawn(move || {
        let _ = sender.send(child.wait());
    });
    match receiver.recv_timeout(PATIENCE) {
        Ok(status) => match status? {
            status if status.success() => Ok(()),
            status => Err(io::Error::other(format!("It stopped at once ({status})."))),
        },
        Err(_) => Ok(()),
    }
}

/// Lokasi program bernama `name` di PATH pengguna. Bisa perlu beberapa detik saat
/// pertama kali, karena PATH ditanyakan ke shell-nya.
pub fn find_program(name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    if env::var_os("FLATPAK_ID").is_some() {
        return find_on_host(name);
    }
    let folders = match path() {
        Some(path) => path.to_owned(),
        None => env::var_os("PATH")?,
    };
    find_in_path(name, &folders)
}

pub(crate) fn find_in_path(name: &str, folders: &OsStr) -> Option<PathBuf> {
    env::split_paths(folders)
        // Folder relatif menunjuk ke tempat yang berbeda-beda.
        .filter(|folder| folder.is_absolute())
        .find_map(|folder| program_in(&folder, name))
}

#[cfg(target_os = "linux")]
fn find_on_host(name: &str) -> Option<PathBuf> {
    let output = program_command("sh")
        .args(["-c", "command -v -- \"$1\"", "sh", name])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    path.is_absolute().then_some(path)
}

/// Program bernama `name` di `folder`, bila bisa dijalankan.
#[cfg(unix)]
pub(crate) fn program_in(folder: &Path, name: &str) -> Option<PathBuf> {
    use rustix::fs::{Access, access};
    let file = folder.join(name);
    (file.is_file() && access(&file, Access::EXEC_OK).is_ok()).then_some(file)
}

/// Windows mengenali program dari akhirannya. Yang dipasang lewat npm adalah
/// `.cmd`, dengan skrip shell tanpa akhiran di sebelahnya yang tidak bisa
/// dijalankan.
#[cfg(not(unix))]
pub(crate) fn program_in(folder: &Path, name: &str) -> Option<PathBuf> {
    let files = ["exe", "cmd", "bat"].map(|kind| folder.join(format!("{name}.{kind}")));
    files.into_iter().find(|file| file.is_file())
}

/// `None` bila PATH proses ini sudah benar atau shell tidak bisa ditanya.
pub(crate) fn path() -> Option<&'static OsStr> {
    PATH.get_or_init(|| {
        // Dari terminal, PATH-nya sudah ikut.
        if cfg!(not(unix)) || in_terminal() {
            return None;
        }
        login_path(&env::var_os("SHELL")?, TIMEOUT)
    })
    .as_deref()
}

fn login_path(shell: &OsStr, timeout: Duration) -> Option<OsString> {
    let mut command = Command::new(shell);
    command
        // Interaktif, karena banyak alat menambah PATH di .zshrc atau .bashrc.
        .args(["-l", "-i", "-c"])
        .arg(format!("echo {MARKER}; printenv PATH; echo {MARKER}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = hearing_signals(|| command.spawn()).ok()?;
    let stdout = child.stdout.take()?;
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(between_markers(stdout));
    });
    let path = receiver.recv_timeout(timeout);
    // Yang dibutuhkan sudah didapat, atau shell-nya macet.
    let _ = child.kill();
    let _ = child.wait();
    path.ok()?
}

/// Tidak menunggu sampai keluarannya ditutup: program latar belakang yang
/// dijalankan konfigurasi shell bisa menahannya selama komputer menyala.
fn between_markers(mut output: impl Read) -> Option<OsString> {
    let mut text = Vec::new();
    let mut chunk = [0; 1024];
    loop {
        let length = output.read(&mut chunk).ok().filter(|length| *length > 0)?;
        text.extend_from_slice(&chunk[..length]);
        let text = String::from_utf8_lossy(&text);
        let mut parts = text.split(MARKER).skip(1);
        if let (Some(path), Some(_)) = (parts.next(), parts.next()) {
            let path = path.trim();
            return (!path.is_empty()).then(|| path.into());
        }
    }
}

/// Cari lagi setelah instalasi. PATH dari shell saat peluncuran bisa usang.
/// Versi terminal menghormati urutan PATH proses yang memulai Gitok.
pub(crate) fn refreshed_path() -> Option<OsString> {
    if cfg!(not(unix)) || in_terminal() {
        return None;
    }
    #[cfg(target_os = "linux")]
    if env::var_os("FLATPAK_ID").is_some() {
        return None;
    }
    login_path(&env::var_os("SHELL")?, TIMEOUT)
}

pub(crate) fn rediscover_git() -> Option<PathBuf> {
    refreshed_path()
        .and_then(|path| find_in_path("git", &path))
        .or_else(|| find_program("git"))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Ditulis oleh proses lain. Bila ditulis di sini, proses yang dimulai tes
    /// lain bisa ikut memegang filenya, dan Linux menolak menjalankan program
    /// yang masih terbuka untuk ditulis.
    fn shell(body: &str) -> (tempfile::TempDir, OsString) {
        let temp = tempfile::TempDir::new().unwrap();
        let file = temp.path().join("shell");
        let status = Command::new("/bin/sh")
            .args([
                "-c",
                r#"printf '#!/bin/sh\n%s\n' "$2" > "$1"; chmod 755 "$1""#,
                "sh",
            ])
            .arg(&file)
            .arg(body)
            .status();
        assert!(status.unwrap().success());
        (temp, file.into_os_string())
    }

    #[test]
    fn path_is_found_between_shell_noise() {
        // Argumen keempat adalah perintahnya, seperti pada `sh -l -i -c`.
        let (_temp, shell) = shell("echo Welcome; PATH=/custom:/usr/bin:/bin; eval \"$4\"");
        assert_eq!(
            login_path(&shell, TIMEOUT),
            Some("/custom:/usr/bin:/bin".into())
        );
    }

    #[test]
    fn a_stuck_or_missing_shell_is_ignored() {
        let (_temp, shell) = shell("exec sleep 30");
        let start = Instant::now();
        assert_eq!(login_path(&shell, Duration::from_millis(200)), None);
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(login_path("/does/not/exist".as_ref(), TIMEOUT), None);
    }

    #[test]
    fn a_program_that_stops_at_once_is_reported() {
        let (_temp, program) = shell("exit 3");
        let error = launch(Command::new(program)).unwrap_err();
        assert!(error.to_string().contains("exit status: 3"), "{error}");
        assert!(launch(Command::new("/does/not/exist")).is_err());
    }

    #[test]
    fn a_program_that_keeps_running_is_left_alone() {
        let temp = tempfile::TempDir::new().unwrap();
        let (_temp, program) = shell(
            r#"i=0
while [ ! -f release ]; do
    i=$((i+1))
    [ "$i" -lt 200 ] || exit 1
    sleep 0.1
done
pwd > finished"#,
        );
        let mut command = Command::new(program);
        command.current_dir(temp.path());
        launch(command).unwrap();
        std::fs::write(temp.path().join("release"), b"").unwrap();
        let start = Instant::now();
        let done = temp.path().join("finished");
        while !done.exists() {
            assert!(start.elapsed() < Duration::from_secs(20));
            thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn a_background_program_does_not_hide_the_path() {
        let (_temp, shell) = shell("sleep 8 & PATH=/custom:/usr/bin:/bin; eval \"$4\"");
        assert_eq!(
            login_path(&shell, TIMEOUT),
            Some("/custom:/usr/bin:/bin".into())
        );
    }
}
