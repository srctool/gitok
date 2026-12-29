//! Peluncur sementara untuk matriks prasyarat GUI.
#[cfg(any(windows, target_os = "macos"))]
use super::PathBuf;
#[cfg(windows)]
use super::env;
#[cfg(not(windows))]
use super::fs;
use super::{Command, Path};

#[cfg(target_os = "macos")]
pub(super) fn desktop_bundle(gitok: &Path, root: &Path) -> PathBuf {
    let app = root.join("Gitok Dev Test.app");
    let contents = app.join("Contents");
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    fs::copy(gitok, contents.join("MacOS/gitok")).unwrap();
    fs::write(
        contents.join("Info.plist"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>local.gitok.dev.prerequisites</string>
<key>CFBundleExecutable</key><string>gitok</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>"#,
    )
    .unwrap();
    app
}

#[cfg(target_os = "macos")]
pub(super) fn launch_desktop(bundle: &Path, app: &Command, case: &Path) -> bool {
    let log = case.join("window.log");
    let errors = case.join("errors.log");
    let mut open = Command::new("/usr/bin/open");
    open.args(["-n", "-W", "--stdout"])
        .arg(&log)
        .arg("--stderr")
        .arg(&errors);
    for (key, value) in app.get_envs() {
        if let Some(value) = value
            && key != "TERM"
            && key != "SHELL"
        {
            let mut assignment = key.to_owned();
            assignment.push("=");
            assignment.push(value);
            open.arg("--env").arg(assignment);
        }
    }
    // Shell kosong mencegah login shell memulihkan PATH pengguna dalam tes.
    let result = open
        .env_remove("TERM")
        .args([
            "--env",
            "SHELL=",
            "--env",
            "GITOK_CHECK_PREREQUISITES=desktop",
        ])
        .arg(bundle)
        .arg("--args")
        .args(app.get_args())
        .status()
        .unwrap();
    // open -W menunggu aplikasi, tetapi tidak mengembalikan kode keluar Gitok.
    let ready = fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .any(|line| line == "Prerequisites verified");
    if !result.success() || !ready {
        eprintln!(
            "Desktop prerequisite check failed: {}",
            fs::read_to_string(errors).unwrap_or_default()
        );
        return false;
    }
    true
}

/// Launcher desktop dapat selesai lebih dulu dari proses yang diluncurkannya.
#[cfg(not(target_os = "macos"))]
pub(super) fn launch_shortcut(app: &Command, case: &Path) -> bool {
    let mut launcher = shortcut(app, case);
    for (key, value) in app.get_envs() {
        if let Some(value) = value {
            launcher.env(key, value);
        }
    }
    launcher.env_remove("TERM").env_remove("SHELL");
    if !launcher
        .status()
        .expect("launch desktop shortcut")
        .success()
    {
        return false;
    }
    for _ in 0..600 {
        if case.join("verified").is_file() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    eprintln!("The desktop application did not verify its prerequisites");
    false
}

#[cfg(not(any(windows, target_os = "macos")))]
fn shortcut(app: &Command, case: &Path) -> Command {
    let file = case.join("Gitok Dev.desktop");
    // Hanya path absolut dan argumen tetap. Tolak karakter khusus Exec.
    let args = std::iter::once(app.get_program())
        .chain(app.get_args())
        .map(|arg| {
            let text = arg.to_str().unwrap();
            assert!(!text.contains(['\n', '\r', '"', '\\', '$', '`', '%']));
            format!("\"{text}\"")
        })
        .collect::<Vec<_>>()
        .join(" ");
    fs::write(
        &file,
        format!(
            "[Desktop Entry]\nType=Application\nName=Gitok Dev Test\nTerminal=false\nExec={args}\n"
        ),
    )
    .unwrap();
    let mut launch = Command::new("/usr/bin/gio");
    launch.arg("launch").arg(file);
    launch
}

#[cfg(windows)]
fn shortcut(app: &Command, case: &Path) -> Command {
    // Jangan masukkan path ke kode PowerShell. Shell Windows membaca shortcut
    // dari folder sementara, tanpa mengubah Desktop atau Start Menu pengguna.
    let system = PathBuf::from(env::var_os("SystemRoot").unwrap());
    let mut launch = Command::new(system.join("System32/WindowsPowerShell/v1.0/powershell.exe"));
    launch
        .env("GITOK_TEST_PROGRAM", app.get_program())
        .env("GITOK_TEST_PROJECT", app.get_args().nth(1).unwrap())
        .env("GITOK_TEST_LINK", case.join("Gitok Dev.lnk"))
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"
$ErrorActionPreference = 'Stop'
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($env:GITOK_TEST_LINK)
$link.TargetPath = $env:GITOK_TEST_PROGRAM
$link.Arguments = '--check-flows "' + $env:GITOK_TEST_PROJECT + '"'
$link.Save()
Start-Process -FilePath $env:GITOK_TEST_LINK
"#,
        ]);
    launch
}
