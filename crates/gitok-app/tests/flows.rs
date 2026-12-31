//! Alur kerja sungguhan di aplikasi sungguhan, di repo sementara.
//!
//! ```sh
//! cargo test -p gitok-app --test flows -- run
//! GITOK_CHECK_AGENTS=1 cargo test -p gitok-app --test flows -- run
//! ```
//!
//! Butuh layar dan sekitar satu menit, jadi hanya berjalan bila diminta.
//! Skenarionya ada di `src/app/flows.rs`. Program ini menyiapkan proyeknya, lalu
//! menyamar sebagai `git` yang bisa diperlambat, supaya berpindah selagi git
//! berjalan bisa diuji di semua OS, sebagai agent dengan jawaban yang ditentukan
//! skenarionya, dan sebagai terminal dan editor. Program Gitok yang lain bisa disebut setelah
//! `run`.

#[path = "flows/desktop.rs"]
mod desktop;

use std::{
    env,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{self, Write as _},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    thread,
    time::Duration,
};

const REAL_GIT: &str = "GITOK_REAL_GIT";
const SLOW_GIT: &str = "GITOK_SLOW_GIT";
const FAKE_AGENT: &str = "GITOK_FAKE_AGENT";
const FAKE_PROGRAMS: &str = "GITOK_FAKE_PROGRAMS";
/// Terminal, editor dan pembanding tiruan dengan log masing-masing.
const PROGRAMS: [&str; 3] = [
    if cfg!(windows) { "wt" } else { "kitty" },
    "zed",
    "gitok-test-diff",
];

/// Tempat aplikasi mencari folder pengaturan pengguna.
const SETTINGS: &str = if cfg!(target_os = "macos") {
    "HOME"
} else if cfg!(windows) {
    "APPDATA"
} else {
    "XDG_CONFIG_HOME"
};

const CONFIG: &str = "\
[user]
	name = Test
	email = test@example.com
[init]
	defaultBranch = main
[core]
	autocrlf = false
[commit]
	gpgsign = false
[pull]
	rebase = false
[push]
	default = simple
[protocol \"file\"]
	allow = always
";

fn main() -> ExitCode {
    let program = env::current_exe().unwrap();
    match program.file_stem().and_then(|name| name.to_str()) {
        Some("git") => return pretend_to_be_git(),
        Some("actionlint") => {
            let marker = program.with_file_name("workflow-probe");
            if env::args().nth(1).as_deref() == Some("-version") {
                fs::write(marker, "checked").unwrap();
                println!("1.7.12");
                return ExitCode::SUCCESS;
            }
            let data = std::io::read_to_string(io::stdin()).unwrap();
            if data.contains("bogus: invalid") {
                println!(
                    "{}",
                    serde_json::json!([{"message":"Invalid step","kind":"syntax-check","line":6,"column":9}])
                );
                return ExitCode::FAILURE;
            }
            println!("[]");
            return ExitCode::SUCCESS;
        }
        Some("guide-gh") => {
            let request = std::io::read_to_string(io::stdin()).unwrap();
            let endpoint = env::args().nth(4).unwrap_or_default();
            if request.contains("query { viewer { login } }") {
                println!(
                    "{}",
                    serde_json::json!({"data":{"viewer":{"login":"tester"}}})
                );
                return ExitCode::SUCCESS;
            }
            if request.contains("pullRequests(first:25") {
                let data: serde_json::Value = serde_json::from_str(&request).unwrap();
                let name = data["variables"]["name"].as_str().unwrap();
                let more = data["variables"]["after"].is_null() && name == "app";
                let login = if program.with_file_name("switch-login").exists() {
                    "another"
                } else {
                    "tester"
                };
                let number = if more { 7 } else { 8 };
                let body = if more || name == "api" {
                    "Fixes team/common#42\nDepends on: team/docs#9"
                } else {
                    "Fixes #42"
                };
                println!(
                    "{}",
                    serde_json::json!({"data":{"viewer":{"login":login},"repository":{"pullRequests":{
                        "pageInfo":{"hasNextPage":more,"endCursor":"next"},"nodes":[{"number":number,"title":"Review","body":body,
                        "isDraft":false,"headRefName":"topic","headRefOid":"a".repeat(40),"headRepository":{"nameWithOwner":"team/app"},
                        "baseRefName":"main","reviewDecision":"APPROVED","commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"SUCCESS"}}}]}}]
                    }}}})
                );
                return ExitCode::SUCCESS;
            }
            if endpoint.starts_with("repos/team/app/actions/runs?") {
                println!(
                    "{}",
                    serde_json::json!({"total_count":1,"workflow_runs":[{"id":123,"name":"CI","status":"completed","conclusion":"failure","run_attempt":2,"created_at":"today","head_branch":"main","head_sha":"a".repeat(40)}]})
                );
                return ExitCode::SUCCESS;
            }
            if endpoint.starts_with("repos/team/app/actions/runs/123/attempts/2/jobs?") {
                println!(
                    "{}",
                    serde_json::json!({"total_count":1,"jobs":[{"id":9,"name":"Build","status":"completed","conclusion":"failure","steps":[{"number":2,"name":"Compile","conclusion":"failure"}]}]})
                );
                return ExitCode::SUCCESS;
            }
            let marker = program.with_file_name("pr-attempt");
            if request.contains("fromOwner") {
                assert!(!request.contains("Unsent title"));
                let oid = fs::read_to_string(program.with_file_name("pr-head")).unwrap();
                println!(
                    "{}",
                    serde_json::json!({"data":{"viewer":{"login":"tester"},"base":{"nameWithOwner":"team/app","ref":{"target":{"oid":"a".repeat(40)}}},"head":{"nameWithOwner":"author/app","ref":{"target":{"oid":oid}}}}})
                );
                return ExitCode::SUCCESS;
            }
            if endpoint.starts_with("repos/team/app/compare/") {
                println!("diff --git a/readme b/readme");
                return ExitCode::SUCCESS;
            }
            if endpoint == "repos/team/app/pulls" {
                let body: serde_json::Value = serde_json::from_str(&request).unwrap();
                assert_eq!(body["title"], "Unsent title");
                assert_eq!(body["draft"], true);
                fs::File::create_new(marker).unwrap();
                return ExitCode::FAILURE;
            }
            if request.contains("databaseId")
                && request.contains(r#""login":"ada""#)
                && !request.contains("release")
            {
                let result = r#"{"data":{"viewer":{"login":"viewer"},"user":{"login":"ada","name":"Ada","databaseId":42}}}"#;
                println!("{result}");
                return ExitCode::SUCCESS;
            }
            if !request.contains("repo:example/guide") || request.contains("newer draft") {
                return ExitCode::FAILURE;
            }
            let response = r#"{"data":{"viewer":{"login":"viewer"},"search":{"nodes":[{"__typename":"Issue","repository":{"nameWithOwner":"example/guide"},"number":7,"title":"Login failure"},{"__typename":"PullRequest","repository":{"nameWithOwner":"example/guide"},"number":8,"title":"Fix login"}]}}}"#;
            println!("{response}");
            return ExitCode::SUCCESS;
        }
        Some("gh") if env::var_os("GITOK_GH_MARKER").is_some() => {
            fs::File::create_new(env::var_os("GITOK_GH_MARKER").unwrap()).unwrap();
            return ExitCode::FAILURE;
        }
        Some("claude" | "opencode" | "hermes") => return pretend_to_be_agent(),
        Some(name) if PROGRAMS.contains(&name) => return pretend_to_be_program(name),
        _ => {}
    }
    if env::args_os()
        .nth(1)
        .is_none_or(|argument| argument != "run")
    {
        println!("skipped, run with `cargo test --test flows -- run`");
        return ExitCode::SUCCESS;
    }
    let gitok = env::args_os()
        .nth(2)
        .map_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_gitok")), PathBuf::from);
    assert!(gitok.is_file(), "{} is missing", gitok.display());
    let gitok = real(&gitok);

    let temp = tempfile::TempDir::new().unwrap();
    let root = real(temp.path());
    let git = find_git();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    // Keep the agent PATH filter below. Expose only the LFS executable in its own scenario.
    if env::var_os("GITOK_CHECK_LFS").is_some()
        && let Some(lfs) = gitok_core::find_program("git-lfs")
    {
        let name = format!("git-lfs{}", env::consts::EXE_SUFFIX);
        fs::copy(lfs, bin.join(name)).unwrap();
    }
    if env::var_os("GITOK_CHECK_WORKFLOWS").is_some() {
        fs::copy(
            &program,
            bin.join(format!("actionlint{}", env::consts::EXE_SUFFIX)),
        )
        .unwrap();
    }
    let compare_git = env::var_os("GITOK_BENCHMARK_GIT").is_some();
    let git_entry = bin.join(git.file_name().unwrap());
    // Isolated tools in the workflow checks run Git without the wrapper's environment.
    if compare_git
        || env::var_os("GITOK_LOAD_TEST").is_some()
        || env::var_os("GITOK_CHECK_WORKFLOWS").is_some()
    {
        // PATH tersaring bisa membuang direktori Git bersama CLI agent.
        // Pertahankan hanya Git yang dipilih untuk menyiapkan proyek.
        #[cfg(unix)]
        std::os::unix::fs::symlink(&git, &git_entry).unwrap();
    } else {
        fs::copy(&program, git_entry).unwrap();
    }
    fs::copy(
        &program,
        root.join(format!("guide-gh{}", env::consts::EXE_SUFFIX)),
    )
    .unwrap();
    // Agent baru dipasang oleh skenario Settings saat jendela sudah terbuka.
    for agent in gitok_core::Agent::ALL {
        let file = format!("{}{}", agent.id(), env::consts::EXE_SUFFIX);
        fs::copy(&program, root.join(file)).unwrap();
    }
    for name in PROGRAMS {
        let file = format!("{name}{}", env::consts::EXE_SUFFIX);
        fs::copy(&program, bin.join(file)).unwrap();
    }
    fs::write(root.join("gitconfig"), CONFIG).unwrap();
    fs::create_dir(root.join("settings")).unwrap();
    let path = env::var_os("PATH").unwrap_or_default();
    // Jangan pernah memilih CLI asli atau memakai akun pengguna dalam tes.
    let folders = env::split_paths(&path).filter(|folder| {
        !gitok_core::Agent::ALL.iter().any(|agent| {
            ["", ".exe", ".cmd", ".bat"]
                .iter()
                .any(|suffix| folder.join(format!("{}{suffix}", agent.id())).is_file())
        })
    });
    let path = env::join_paths([bin].into_iter().chain(folders)).unwrap();
    let environment: [(&str, OsString); 9] = [
        // Tidak bergantung pada konfigurasi git di komputer ini.
        ("GIT_CONFIG_GLOBAL", root.join("gitconfig").into()),
        ("GIT_CONFIG_NOSYSTEM", "1".into()),
        (REAL_GIT, git.into()),
        (SLOW_GIT, root.join("slow").into()),
        (FAKE_AGENT, root.join("agent").into()),
        (FAKE_PROGRAMS, root.join("program").into()),
        // Pilihan di komputer ini tidak ikut berubah.
        (SETTINGS, root.join("settings").into()),
        ("PATH", path),
        // Seperti dibuka dari terminal, supaya PATH di atas yang dipakai.
        ("TERM", "dumb".into()),
    ];
    prepare(&root, &environment);
    if env::var_os("GITOK_CHECK_PREREQUISITES").is_some() {
        return prerequisites(&gitok, &program, &root, &environment);
    }
    if env::var_os("GITOK_BENCHMARK_VERSION").is_some() {
        // Bandingkan biner yang sama dengan dan tanpa lingkungan uji GUI.
        // Penyiapan proyek dan kompilasi tidak masuk waktu peluncuran.
        let mut direct = Vec::new();
        let mut fixture = Vec::new();
        let mut version = None;
        let fixture_first = env::var("GITOK_BENCHMARK_VERSION").as_deref() == Ok("fixture");
        for round in 0..6 {
            let first = fixture_first ^ (round % 2 != 0);
            for isolated in [first, !first] {
                let mut app = Command::new(&gitok);
                app.arg("--version");
                if isolated {
                    app.envs(environment.iter().map(|(key, value)| (key, value)));
                }
                let start = std::time::Instant::now();
                let output = app.output().unwrap();
                let elapsed = start.elapsed().as_micros();
                assert!(output.status.success(), "{output:?}");
                let line = String::from_utf8(output.stdout).unwrap();
                let line = line.trim();
                assert!(line.contains(env!("CARGO_PKG_VERSION")));
                assert_eq!(version.get_or_insert_with(|| line.to_owned()), line);
                if isolated {
                    fixture.push(elapsed);
                } else {
                    direct.push(elapsed);
                }
            }
        }
        println!(
            "{}",
            serde_json::json!({
                "version": version, "os": env::consts::OS, "arch": env::consts::ARCH,
                "direct_us": direct, "fixture_us": fixture, "binary": gitok,
            })
        );
        return ExitCode::SUCCESS;
    }
    if compare_git {
        return compare_git_startup(&gitok, &program, &root, &environment);
    }
    if env::var_os("GITOK_CHECK_RECOVERY").is_some() {
        return crash_and_reopen(&gitok, &root, &environment);
    }
    let mut app = Command::new(&gitok);
    app.arg("--check-flows")
        .arg(root.join("project"))
        .envs(environment.iter().map(|(key, value)| (key, value)));
    if env::var_os("GITOK_LOAD_TEST").is_some()
        && let Some(trace) = env::var_os("GITOK_LOAD_TRACE")
    {
        app.env("GIT_TRACE2_EVENT", trace);
    }
    if env::var_os("GITOK_BENCHMARK").is_some() {
        let launch = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap();
        app.env("GITOK_LAUNCH_US", launch.as_micros().to_string());
    }
    let mut status = app.status().unwrap();
    if status.success() && env::var_os("GITOK_CHECK_SIDEBAR").is_some() {
        status = Command::new(gitok)
            .arg("--check-flows")
            .envs(environment)
            .env("GITOK_RESTORE_SIDEBAR", &root)
            .status()
            .unwrap();
    }
    if status.success() {
        ExitCode::SUCCESS
    } else {
        eprintln!("Gitok exited with {status}");
        ExitCode::FAILURE
    }
}

/// Hentikan hanya proses Gitok milik tes saat perintah Git masih berjalan.
fn crash_and_reopen(gitok: &Path, root: &Path, environment: &[(&str, OsString)]) -> ExitCode {
    let project = root.join("project");
    let mut app = Command::new(gitok);
    app.arg("--check-flows")
        .arg(&project)
        .envs(environment.iter().map(|(k, v)| (k, v)));
    if !interrupt(&mut app, root, "interrupt") {
        return ExitCode::FAILURE;
    }
    let auth = project.join("libs/auth");
    let git = |args: &[&str]| {
        let status = Command::new(&environment[2].1)
            .arg("-C")
            .arg(&auth)
            .args(args)
            .envs(environment.iter().map(|(k, v)| (k, v)))
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    };
    git(&["switch", "-qc", "after-crash"]);
    fs::write(auth.join("external.txt"), "staged after exit\n").unwrap();
    git(&["add", "external.txt"]);
    fs::write(auth.join("a.txt"), "edited after exit\n").unwrap();
    // Jalankan Gitok tanpa argumen folder agar preferensi buka proyek terakhir juga diuji.
    let mut app = Command::new(gitok);
    app.arg("--check-flows")
        .envs(environment.iter().map(|(k, v)| (k, v)));
    for phase in ["restore", "clean"] {
        if !app
            .env("GITOK_CHECK_RECOVERY", phase)
            .status()
            .unwrap()
            .success()
        {
            return ExitCode::FAILURE;
        }
    }
    for (phase, restore) in [
        ("before-push", "restore-missing"),
        ("after-push", "restore-found"),
    ] {
        if !interrupt(&mut app, root, phase)
            || !app
                .env("GITOK_CHECK_RECOVERY", restore)
                .status()
                .unwrap()
                .success()
        {
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn interrupt(app: &mut Command, root: &Path, phase: &str) -> bool {
    let mut child = app.env("GITOK_CHECK_RECOVERY", phase).spawn().unwrap();
    let started = std::time::Instant::now();
    while !root.join("slow.ready").exists() {
        if child.try_wait().unwrap().is_some() {
            return false;
        }
        if started.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("no active operation to interrupt");
        }
        thread::sleep(Duration::from_millis(25));
    }
    child.kill().unwrap();
    assert!(!child.wait().unwrap().success());
    fs::remove_file(root.join("slow.ready")).unwrap();
    // Tunggu Git anak selesai agar tes juga mencakup hasil yang tiba setelah aplikasi mati.
    let started = std::time::Instant::now();
    while !fs::read_to_string(root.join("slow.log"))
        .unwrap_or_default()
        .contains("finished")
    {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "interrupted command did not finish"
        );
        thread::sleep(Duration::from_millis(50));
    }
    true
}

/// Gunakan proyek yang sama, tetapi pengaturan baru untuk setiap peluncuran.
/// Salin hanya program yang biaya peluncuran pertamanya sedang diukur.
fn compare_git_startup(
    gitok: &Path,
    program: &Path,
    root: &Path,
    environment: &[(&str, OsString)],
) -> ExitCode {
    let value = |key| &environment.iter().find(|(name, _)| *name == key).unwrap().1;
    let git = Path::new(value(REAL_GIT));
    let path = value("PATH");
    let comparison = env::var("GITOK_BENCHMARK_GIT").unwrap();
    let compare_launch = matches!(comparison.as_str(), "launch" | "fixed");
    let fixed = root.join(gitok.file_name().unwrap());
    for round in 0..4 {
        let folder = root.join(format!("bin-{round}"));
        fs::create_dir(&folder).unwrap();
        let wrapper = folder.join(git.file_name().unwrap());
        let copy = if comparison == "fixed" {
            fixed.clone()
        } else {
            folder.join(gitok.file_name().unwrap())
        };
        let order: &[&str] = if compare_launch {
            if round == 0 || comparison != "fixed" {
                fs::copy(gitok, &copy).unwrap();
            }
            &["first", "repeat"]
        } else {
            fs::copy(program, &wrapper).unwrap();
            if round % 2 == 0 {
                &["direct", "fresh", "reused"]
            } else {
                &["fresh", "reused", "direct"]
            }
        };
        let wrapped = env::join_paths([folder].into_iter().chain(env::split_paths(path))).unwrap();
        for &mode in order {
            let settings = root.join(format!("settings-{round}-{mode}"));
            fs::create_dir(&settings).unwrap();
            let direct = compare_launch || mode == "direct";
            let mut app = Command::new(if compare_launch { &copy } else { gitok });
            app.arg("--check-flows")
                .arg(root.join("project"))
                .envs(environment.iter().map(|(key, value)| (key, value)))
                .env(SETTINGS, settings)
                .env("PATH", if direct { path } else { &wrapped })
                .env("GITOK_EXPECTED_GIT", if direct { git } else { &wrapper })
                .env("GITOK_BENCHMARK", "1")
                .env("GITOK_BENCHMARK_GIT", mode);
            let launch = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap();
            let status = app
                .env("GITOK_LAUNCH_US", launch.as_micros().to_string())
                .status()
                .unwrap();
            if !status.success() {
                eprintln!("Gitok exited with {status} in {mode}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

/// Teruskan ke git yang asli, setelah menunggu bila perintahnya cocok.
fn pretend_to_be_git() -> ExitCode {
    let arguments = env::args_os().skip(1).collect::<Vec<_>>();
    let mut command = Command::new(env::var_os(REAL_GIT).unwrap());
    command.args(&arguments);
    let slow = PathBuf::from(env::var_os(SLOW_GIT).unwrap());
    let is_slow = fs::read_to_string(&slow).is_ok_and(|rule| {
        let (time, parts) = rule.split_once('\t').unwrap();
        let line = arguments.join(" ".as_ref());
        let line = line.to_string_lossy();
        let matches = parts.split('\t').all(|part| line.contains(part));
        if matches {
            log(&slow, "started");
            thread::sleep(Duration::from_millis(time.parse().unwrap()));
        }
        matches
    });
    #[cfg(unix)]
    if !is_slow {
        use std::os::unix::process::CommandExt as _;
        // Tanpa proses tambahan, supaya pembatalan sampai langsung ke git.
        panic!("could not run git: {}", command.exec());
    }
    // Tahan balasan Git tepat sebelum atau sesudah Push diterima server lokal.
    if is_slow && let Ok(phase) = fs::read_to_string(slow.with_extension("push")) {
        if phase == "sync-before" || phase == "sync-after" {
            if phase == "sync-after" {
                // Simulasikan penerimaan di sisi server. Git versi baru juga
                // memperbarui tracking ref saat klien mendorong ke URL origin.
                let status = Command::new(env::var_os(REAL_GIT).unwrap())
                    .arg("-C")
                    .arg(slow.with_file_name("auth.git"))
                    .args(["fetch", "--quiet", "--no-recurse-submodules"])
                    .arg(slow.with_file_name("project").join("libs/auth"))
                    .arg("refs/heads/main:refs/heads/main")
                    .status()
                    .unwrap();
                assert!(status.success());
            }
            log(&slow, "finished");
            eprintln!("Connection closed before push confirmation");
            return ExitCode::FAILURE;
        }
        if phase == "after-push" {
            assert!(command.status().unwrap().success());
        }
        let ready = slow.with_extension("ready");
        fs::write(&ready, "ready").unwrap();
        let start = std::time::Instant::now();
        while ready.exists() && start.elapsed() < Duration::from_secs(30) {
            thread::sleep(Duration::from_millis(25));
        }
        log(&slow, "finished");
        return ExitCode::FAILURE;
    }
    let status = command.status().unwrap();
    if is_slow {
        log(&slow, "finished");
    }
    ExitCode::from(status.code().map_or(1, |code| code as u8))
}

/// Catat yang diterima, lalu jawab sesuai aturannya.
fn pretend_to_be_agent() -> ExitCode {
    if env::args_os().nth(1).is_some_and(|arg| arg == "--help") {
        return ExitCode::SUCCESS;
    }
    let rule = PathBuf::from(env::var_os(FAKE_AGENT).unwrap());
    log(&rule, "started");
    let answer = fs::read_to_string(&rule).unwrap();
    let input = io::read_to_string(io::stdin()).unwrap();
    // Ditukar sekaligus, karena keberadaannya berarti sudah lengkap.
    fs::write(rule.with_extension("new"), input).unwrap();
    fs::rename(rule.with_extension("new"), rule.with_extension("input")).unwrap();
    let mut parts = answer.splitn(3, '\t');
    let mut next = || parts.next().unwrap();
    thread::sleep(Duration::from_millis(next().parse().unwrap()));
    let code: u8 = next().parse().unwrap();
    println!("{}", next());
    ExitCode::from(code)
}

/// Catat folder kerja dan argumennya, satu per baris.
fn pretend_to_be_program(name: &str) -> ExitCode {
    let folder = env::current_dir().unwrap().into_os_string();
    let lines = [folder].into_iter().chain(env::args_os().skip(1));
    let lines = lines.map(|line| line.into_string().unwrap());
    let text = lines.collect::<Vec<_>>().join("\n");
    let file = PathBuf::from(env::var_os(FAKE_PROGRAMS).unwrap()).with_extension(name);
    // Ditukar sekaligus, karena keberadaannya berarti sudah lengkap.
    fs::write(file.with_extension("new"), text).unwrap();
    fs::rename(file.with_extension("new"), file).unwrap();
    ExitCode::SUCCESS
}

fn log(rule: &Path, word: &str) {
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(rule.with_extension("log"));
    writeln!(file.unwrap(), "{word}").unwrap();
}

fn find_git() -> PathBuf {
    let name = format!("git{}", env::consts::EXE_SUFFIX);
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .map(|folder| folder.join(&name))
        .find(|file| file.is_file())
        .expect("git must be on PATH")
}

/// Folder sementara di macOS adalah symlink, dan di Windows bisa disingkat.
fn real(path: &Path) -> PathBuf {
    let real = fs::canonicalize(path).unwrap();
    match real.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(plain) => plain.into(),
        None => real,
    }
}

/// `project` dengan submodule `libs/auth` dan `libs/core`, remote-nya masing-
/// masing, dan `friend` sebagai klon lain dari auth.
fn prepare(root: &Path, environment: &[(&str, OsString)]) {
    let git = |dir: &Path, arguments: &[&str]| {
        let output = Command::new(&environment[2].1)
            .arg("-C")
            .arg(dir)
            .args(arguments)
            .envs(environment.iter().map(|(name, value)| (name, value)))
            .output()
            .unwrap();
        let reason = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "git {arguments:?}: {reason}");
    };
    let long = |first: &str, last: &str| {
        let middle = (2..30).map(|line| format!("line {line}\n"));
        format!("{first}\n{}{last}\n", middle.collect::<String>())
    };
    for name in ["auth", "core", "app"] {
        let (remote, seed) = (format!("{name}.git"), root.join(format!("initial-{name}")));
        git(root, &["init", "--quiet", "--bare", &remote]);
        git(root, &["clone", "--quiet", &remote, seed.to_str().unwrap()]);
        fs::write(seed.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        fs::write(seed.join("long.txt"), long("initial", "end")).unwrap();
        git(&seed, &["add", "."]);
        git(
            &seed,
            &["commit", "--quiet", "-m", &format!("Initial {name}")],
        );
        if name == "app" {
            for sub in ["auth", "core"] {
                // Garis miring terbalik punya arti lain di .gitmodules.
                let url = root.join(format!("{sub}.git")).display().to_string();
                let url = url.replace('\\', "/");
                let path = format!("libs/{sub}");
                git(&seed, &["submodule", "--quiet", "add", &url, &path]);
            }
            git(&seed, &["commit", "--quiet", "-m", "Add submodule"]);
        }
        git(
            &seed,
            &["push", "--quiet", "--set-upstream", "origin", "main"],
        );
    }
    if env::var_os("GITOK_LOAD_TEST").is_some() {
        let repo = root.join("load");
        git(root, &["init", "-q", "-b", "seed", "load"]);
        let mut stream = Vec::new();
        for i in 1..=10_000 {
            let message = format!("Revision {i}");
            let time = 1_700_000_000 + i * 60;
            let len = message.len();
            writeln!(
                stream,
                "commit refs/heads/main\ncommitter Test <test@example.com> {time} +0000"
            )
            .unwrap();
            writeln!(
                stream,
                "data {len}\n{message}\nM 100644 inline revision.txt\ndata {len}\n{message}\n"
            )
            .unwrap();
        }
        let mut importer = Command::new(&environment[2].1)
            .current_dir(&repo)
            .args(["fast-import", "--quiet"])
            .envs(environment.iter().map(|(name, value)| (name, value)))
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        importer.stdin.take().unwrap().write_all(&stream).unwrap();
        assert!(importer.wait().unwrap().success());
        git(&repo, &["switch", "-q", "main"]);
        for i in 0..3000 {
            fs::write(repo.join(format!("item-{i:04}.txt")), "base\n").unwrap();
        }
        let mut modules = String::new();
        for i in 0..200 {
            let path = format!("libs/unit-{i:03}");
            git(&repo, &["clone", "-q", "../auth.git", &path]);
            modules.push_str(&format!(
                "[submodule \"{path}\"]\n\tpath = {path}\n\turl = ../auth.git\n"
            ));
        }
        fs::write(repo.join(".gitmodules"), modules).unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "--amend", "--no-edit"]);
        for i in 0..3000 {
            fs::write(repo.join(format!("item-{i:04}.txt")), "edited\n").unwrap();
        }
    }
    git(root, &["clone", "--quiet", "auth.git", "friend"]);
    git(
        root,
        &[
            "clone",
            "--quiet",
            "--recurse-submodules",
            "app.git",
            "project",
        ],
    );
    let project = root.join("project");
    for sub in ["libs/auth", "libs/core"] {
        git(&project.join(sub), &["switch", "--quiet", "main"]);
    }
    let changed = long("edited start", "edited end");
    fs::write(project.join("long.txt"), changed).unwrap();
    if env::var("GITOK_VISUAL").as_deref() == Ok("history") {
        for i in 1..=32 {
            git(
                &project,
                &[
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    &format!("Step {i:02} · Review changes across the selected repositories"),
                ],
            );
        }
        git(
            &project,
            &["branch", "review/long-branch-name-for-the-history-toolbar"],
        );
    }
    if env::var("GITOK_VISUAL").as_deref() == Ok("sidebar") {
        let name = "long-repository-name-with-unicode-東京-and-a-very-long-suffix";
        git(root, &["clone", "--quiet", "auth.git", name]);
        let repo = root.join(name);
        git(
            &repo,
            &[
                "switch",
                "-qc",
                "feature/a-very-long-branch-name-with-unicode-東京",
            ],
        );
        for i in 1..=12 {
            fs::write(repo.join(format!("item-{i:02}.txt")), "added\n").unwrap();
        }
    }
    if env::var("GITOK_VISUAL").as_deref() == Ok("changes") {
        let lines: String = (1..=48).map(|i| format!("Line {i:02}\n")).collect();
        fs::write(project.join("a.txt"), lines).unwrap();
        for i in 1..=38 {
            fs::write(project.join(format!("item-{i:02}.txt")), "added\n").unwrap();
        }
    }
}

/// Keempat kombinasi CLI memakai folder program dan pengaturan yang berbeda.
/// Binari tes yang menyamar sebagai Git meneruskan perintah ke Git asli.
fn prerequisites(
    gitok: &Path,
    program: &Path,
    root: &Path,
    environment: &[(&str, OsString)],
) -> ExitCode {
    let desktop = env::var("GITOK_CHECK_PREREQUISITES").as_deref() == Ok("desktop");
    #[cfg(target_os = "macos")]
    let bundle = desktop.then(|| desktop::desktop_bundle(gitok, root));
    for (git, gh) in [(false, false), (false, true), (true, false), (true, true)] {
        let case = root.join(format!("git-{git} gh-{gh}"));
        let bin = case.join("bin");
        let settings = case.join("settings");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir(&settings).unwrap();
        let called = case.join("gh-called");
        let tool = |name: &str| bin.join(format!("{name}{}", env::consts::EXE_SUFFIX));
        if git {
            fs::copy(program, tool("git")).unwrap();
        }
        if gh {
            fs::copy(program, tool("gh")).unwrap();
        }
        let mut app = Command::new(gitok);
        app.arg("--check-flows")
            .arg(root.join("project"))
            .envs(environment.iter().map(|(k, v)| (k, v)))
            .env(SETTINGS, &settings)
            .env("PATH", &bin)
            .env_remove("SHELL")
            .env("GITOK_GH_MARKER", &called)
            .env("GITOK_EXPECT_GIT", git.to_string())
            .env("GITOK_EXPECT_GH", gh.to_string());
        if !git {
            // Siapkan program di luar PATH untuk instalasi saat jendela terbuka.
            fs::copy(program, case.join("installer")).unwrap();
        }
        if desktop {
            #[cfg(target_os = "macos")]
            let started = desktop::launch_desktop(bundle.as_ref().unwrap(), &app, &case);
            #[cfg(not(target_os = "macos"))]
            let started = desktop::launch_shortcut(&app, &case);
            if !started || called.exists() {
                return ExitCode::FAILURE;
            }
            println!("ok       desktop startup git={git}, gh={gh}");
            continue;
        }
        if !app.status().unwrap().success() || called.exists() {
            eprintln!(
                "Failed prerequisites: git={git}, gh={gh}, invoked gh={}",
                called.exists()
            );
            return ExitCode::FAILURE;
        }
        println!("ok       startup git={git}, gh={gh}");
    }
    ExitCode::SUCCESS
}
