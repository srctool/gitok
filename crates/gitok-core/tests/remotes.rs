//! Fetch, pull, dan push terhadap remote sungguhan di folder sementara.

mod common;

use std::{
    fs,
    io::{Read as _, Write as _},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use common::{Remotes, commit, configure, fetch, git, hook, pull, push, save, status};

use gitok_core::{
    Cancel, GitError, Ongoing, Pulled, PushTarget, Workspace, fetch_unasked, push as push_chosen,
    stage,
};

/// (ahead, behind)
fn distance(dir: &Path) -> (u32, u32) {
    let branch = status(dir).branch;
    (branch.ahead, branch.behind)
}

fn head(dir: &Path) -> String {
    git(dir, &["rev-parse", "HEAD"])
}

/// Pull yang selesai, dan melaporkan apa yang sekarang bisa dikirim.
fn pull_all(dir: &Path) {
    let done = pull(dir).unwrap();
    let target = status(dir).branch.push_target().unwrap();
    assert_eq!(done, Pulled::Done(target));
}

#[test]
fn fetch_only_updates_the_counters() {
    let remotes = Remotes::new(&["app"]);
    let (first, second) = remotes.pair("app");
    save(&first, "b.txt", "new\n");
    push(&first).unwrap();

    assert_eq!(distance(&second), (0, 0));
    let before = head(&second);
    fetch(&second).unwrap();
    assert_eq!(distance(&second), (0, 1));
    assert_eq!(head(&second), before);
    assert!(!second.join("b.txt").exists());

    pull_all(&second);
    assert_eq!(distance(&second), (0, 0));
    assert!(second.join("b.txt").exists());
}

/// Alamat server di komputer ini yang menyerahkan setiap sambungan ke `answer`,
/// dan kabar setiap kali ada yang tersambung.
fn serve(answer: impl Fn(TcpStream) + Send + 'static) -> (String, Receiver<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, connected) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let _ = sender.send(());
            answer(stream.unwrap());
        }
    });
    (format!("http://{address}/app.git"), connected)
}

/// Selalu meminta kata sandi, dan menolak semuanya.
fn ask_for_a_password(mut stream: TcpStream) {
    let mut request = Vec::new();
    let mut byte = [0];
    while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) > 0 {
        request.extend(byte);
    }
    let answer = "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"test\"\r\n\
                  Content-Length: 0\r\nConnection: close\r\n\r\n";
    let _ = stream.write_all(answer.as_bytes());
}

/// Repo dengan remote di `url`, tanpa kredensial dan proxy milik komputer ini.
fn with_remote(url: &str) -> tempfile::TempDir {
    let repo = common::repository(&[("a.txt", b"initial\n")]);
    for (key, value) in [
        ("remote.origin.url", url),
        ("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*"),
        ("credential.helper", ""),
        ("http.proxy", ""),
    ] {
        git(repo.path(), &["config", key, value]);
    }
    repo
}

#[test]
fn an_unasked_fetch_only_updates_the_counters() {
    let remotes = Remotes::new(&["app"]);
    let (first, second) = remotes.pair("app");
    save(&first, "b.txt", "new\n");
    push(&first).unwrap();
    // Pengguna sedang memakai ini di terminal.
    let kept = second.join(".git/FETCH_HEAD");
    fs::write(&kept, "user-owned\n").unwrap();

    let before = head(&second);
    assert_eq!(fetch_unasked(&second, &Cancel::default()), Ok(true));
    assert_eq!(distance(&second), (0, 1));
    assert_eq!(head(&second), before);
    assert_eq!(fs::read_to_string(&kept).unwrap(), "user-owned\n");

    let cancel = Cancel::default();
    cancel.request();
    assert_eq!(fetch_unasked(&second, &cancel), Ok(false));

    fs::rename(remotes.url("app"), remotes.url("moved")).unwrap();
    let error = fetch_unasked(&second, &Cancel::default()).unwrap_err();
    assert!(matches!(error, GitError::Failed(_)), "{error}");
}

#[test]
fn an_unasked_fetch_never_asks_for_a_password() {
    let (url, _connected) = serve(ask_for_a_password);
    let repo = with_remote(&url);
    let script = repo.path().join("ask.sh");
    let asked = repo.path().join("prompted");
    hook(
        &script,
        r#"echo yes >> "$(dirname "$0")/prompted"; echo secret"#,
    );
    git(
        repo.path(),
        &["config", "core.askPass", script.to_str().unwrap()],
    );

    let error = fetch_unasked(repo.path(), &Cancel::default()).unwrap_err();
    assert!(matches!(error, GitError::Failed(_)), "{error}");
    assert!(!asked.exists(), "the user must not be prompted");
    // Yang diminta pengguna tetap boleh bertanya.
    fetch(repo.path()).unwrap_err();
    if std::env::var_os("GIT_ASKPASS").is_none() {
        assert!(asked.exists(), "the test never triggered a prompt");
    }
}

#[test]
fn an_unasked_fetch_never_asks_through_ssh() {
    let repo = with_remote("ssh://test@example.invalid/app.git");
    let script = repo.path().join("ssh.sh");
    hook(
        &script,
        r#"echo "$SSH_ASKPASS $SSH_ASKPASS_REQUIRE" > "$(dirname "$0")/ssh"; exit 1"#,
    );
    // Dijalankan lewat shell, yang membuang garis miring terbalik.
    let command = format!("'{}'", script.to_str().unwrap().replace('\\', "/"));
    git(repo.path(), &["config", "core.sshCommand", &command]);
    fetch_unasked(repo.path(), &Cancel::default()).unwrap_err();
    let seen = fs::read_to_string(repo.path().join("ssh")).unwrap();
    assert_eq!(seen.trim(), "false force");
}

#[test]
fn an_unasked_fetch_makes_way_at_once() {
    let (url, connected) = serve(|stream| {
        // Tersambung, lalu diam.
        thread::sleep(Duration::from_secs(60));
        drop(stream);
    });
    let repo = with_remote(&url);
    let cancel = Cancel::default();
    let fetching = {
        let (path, cancel) = (repo.path().to_owned(), cancel.clone());
        thread::spawn(move || fetch_unasked(&path, &cancel))
    };
    connected.recv_timeout(Duration::from_secs(30)).unwrap();
    let asked = Instant::now();
    assert!(cancel.request());
    assert_eq!(fetching.join().unwrap(), Ok(false));
    assert!(asked.elapsed() < Duration::from_secs(5));
}

#[test]
fn diverged_branches_are_merged_then_pushed() {
    let remotes = Remotes::new(&["app"]);
    let (first, second) = remotes.pair("app");
    if ["pull.rebase", "pull.ff"].iter().any(|key| {
        let output = Command::new("git")
            .args(["config", "--global", key])
            .output();
        output.unwrap().status.success()
    }) {
        eprintln!("skipped: this computer already has a pull strategy");
        return;
    }
    save(&first, "b.txt", "first\n");
    push(&first).unwrap();
    save(&second, "c.txt", "second\n");

    // Remote punya commit yang belum ada di sini: tidak boleh tertimpa.
    let error = push(&second).unwrap_err().to_string();
    assert!(error.contains("The remote has 1 commit"), "{error}");
    assert_eq!(distance(&second), (1, 1));
    assert_eq!(
        git(&first, &["ls-remote", "origin", "main"])[..40],
        head(&first)
    );

    pull_all(&second);
    assert_eq!(distance(&second), (2, 0));
    push(&second).unwrap();
    assert_eq!(distance(&second), (0, 0));
    pull(&first).unwrap();
    assert_eq!(head(&first), head(&second));
}

#[test]
fn a_conflicting_pull_is_finished_with_a_commit() {
    let remotes = Remotes::new(&["app"]);
    let (first, second) = remotes.pair("app");
    git(&second, &["config", "pull.rebase", "false"]);
    save(&first, "a.txt", "from the first\n");
    push(&first).unwrap();
    save(&second, "a.txt", "from the second\n");

    let Ok(Pulled::Conflicts { message }) = pull(&second) else {
        panic!("expected a conflict");
    };
    assert!(message.starts_with("Merge branch 'main' of "), "{message}");
    assert!(
        !message.contains('#') && !message.contains("a.txt"),
        "{message}"
    );
    let conflicted = status(&second);
    assert!(conflicted.ongoing == Some(Ongoing::Merge));
    assert_eq!(conflicted.conflicts.len(), 1);

    // Bentrok yang belum dibereskan dilaporkan apa adanya oleh git.
    assert!(matches!(pull(&second), Err(GitError::Failed(_))));
    assert_eq!(status(&second).conflicts, conflicted.conflicts);

    // Hasilnya sama persis dengan versi di sini, jadi tidak ada yang di-stage,
    // tetapi merge-nya tetap harus bisa diselesaikan.
    fs::write(second.join("a.txt"), "from the second\n").unwrap();
    stage(&second, &conflicted.conflicts).unwrap();
    let resolved = status(&second);
    assert_eq!(resolved.change_count(), 0);
    assert!(resolved.ongoing.is_some() && !resolved.is_clean());
    commit(&second, &message).unwrap();

    let done = status(&second);
    assert!(done.ongoing.is_none() && done.is_clean());
    assert_eq!(
        git(&second, &["rev-list", "--parents", "-n1", "HEAD"])
            .split(' ')
            .count(),
        3
    );
    assert_eq!(git(&second, &["log", "-1", "--format=%B"]), message);
    push(&second).unwrap();
    assert_eq!(distance(&second), (0, 0));
}

#[test]
fn a_conflicting_rebase_leaves_everything_as_it_was() {
    let remotes = Remotes::new(&["app"]);
    let (first, second) = remotes.pair("app");
    git(&second, &["config", "pull.rebase", "true"]);
    save(&first, "a.txt", "from the first\n");
    push(&first).unwrap();
    save(&second, "a.txt", "from the second\n");
    let before = head(&second);

    let error = pull(&second).unwrap_err().to_string();
    assert!(error.contains("the rebase was undone"), "{error}");
    assert_eq!(head(&second), before);
    let after = status(&second);
    assert_eq!(after.branch.label(), "main");
    assert!(after.is_clean());
    assert!(!second.join(".git/rebase-merge").exists());

    // Tanpa bentrok, pilihan rebase milik pengguna tetap dipakai.
    git(&second, &["reset", "-q", "--hard", "HEAD~1"]);
    save(&second, "c.txt", "second\n");
    pull_all(&second);
    assert_eq!(git(&second, &["rev-list", "--merges", "HEAD"]), "");
    assert_eq!(distance(&second), (1, 0));
}

#[test]
fn pull_never_overwrites_uncommitted_work() {
    let remotes = Remotes::new(&["app"]);
    let (first, second) = remotes.pair("app");
    save(&first, "a.txt", "from the first\n");
    push(&first).unwrap();
    fs::write(second.join("a.txt"), "not committed\n").unwrap();

    let error = pull(&second).unwrap_err().to_string();
    assert!(error.contains("a.txt"), "{error}");
    assert_eq!(
        fs::read_to_string(second.join("a.txt")).unwrap(),
        "not committed\n"
    );
}

#[test]
fn new_branches_are_published() {
    let remotes = Remotes::new(&["app"]);
    let (_, dir) = remotes.pair("app");
    git(&dir, &["switch", "-qc", "feature/new"]);
    let branch = status(&dir).branch;
    assert_eq!(
        (branch.upstream, branch.has_remote, branch.ahead),
        (None, true, 0)
    );
    save(&dir, "b.txt", "b\n");
    assert_eq!(distance(&dir), (1, 0));

    // Remote yang dipilih pengguna didahulukan dari `origin`.
    git(&dir, &["remote", "add", "backup", &remotes.url("app")]);
    git(&dir, &["config", "remote.pushDefault", "backup"]);
    push(&dir).unwrap();
    let branch = status(&dir).branch;
    assert_eq!(branch.upstream.as_deref(), Some("backup/feature/new"));
    assert_eq!(branch.ahead, 0);
}

#[test]
fn repositories_without_a_place_to_push_are_explained() {
    let remotes = Remotes::new(&["empty"]);
    // Klon repo kosong: upstream sudah disetel, tetapi belum ada di remote.
    let dir = remotes.clone("empty", "clone");
    assert_eq!(status(&dir).branch.upstream, None);
    save(&dir, "a.txt", "a\n");
    save(&dir, "b.txt", "b\n");
    let branch = status(&dir).branch;
    assert_eq!(
        (branch.upstream, branch.has_remote, branch.ahead),
        (None, true, 2)
    );
    push(&dir).unwrap();
    assert_eq!(status(&dir).branch.upstream.as_deref(), Some("origin/main"));

    git(&dir, &["checkout", "-q", "--detach"]);
    save(&dir, "c.txt", "c\n");
    let branch = status(&dir).branch;
    assert_eq!((branch.has_remote, branch.ahead), (true, 0));
    let error = push(&dir).unwrap_err().to_string();
    assert!(error.contains("HEAD is detached"), "{error}");

    git(&dir, &["switch", "-qc", "own"]);
    git(&dir, &["remote", "add", "other", "/does/not/exist"]);
    git(&dir, &["remote", "rename", "origin", "source"]);
    let error = push(&dir).unwrap_err().to_string();
    assert!(error.contains("other, source"), "{error}");

    git(&dir, &["remote", "remove", "other"]);
    git(&dir, &["remote", "remove", "source"]);
    let branch = status(&dir).branch;
    assert_eq!((branch.has_remote, branch.ahead), (false, 0));
    let error = push(&dir).unwrap_err().to_string();
    assert!(error.contains("no remote"), "{error}");
}

#[test]
fn a_parent_waits_for_its_submodules() {
    let remotes = Remotes::new(&["app", "auth"]);
    let auth = remotes.clone("auth", "auth");
    save(&auth, "a.txt", "initial\n");
    push(&auth).unwrap();
    let app = remotes.clone("app", "app");
    git(
        &app,
        &[
            "submodule",
            "--quiet",
            "add",
            &remotes.url("auth"),
            "libs/auth",
        ],
    );
    git(&app, &["commit", "-qm", "submodule"]);
    push(&app).unwrap();
    let other = remotes.clone("app", "other");
    git(&other, &["submodule", "--quiet", "update", "--init"]);

    let submodule = app.join("libs/auth");
    configure(&submodule);
    save(&submodule, "a.txt", "new\n");
    git(&app, &["commit", "-qam", "pointer"]);
    let error = push(&app).unwrap_err().to_string();
    assert!(error.ends_with("Push these first: libs/auth"), "{error}");
    assert_eq!(distance(&app), (1, 0));

    push(&submodule).unwrap();
    push(&app).unwrap();
    assert_eq!(distance(&app), (0, 0));

    // Pull di induk membawa commit submodule-nya, tetapi tidak menggeser
    // submodule yang mungkin sedang dikerjakan.
    let before = head(&other.join("libs/auth"));
    pull_all(&other);
    assert_eq!(head(&other.join("libs/auth")), before);
    let workspace = Workspace::open(&other).unwrap();
    let drift = workspace.repos[1].drift.unwrap();
    assert_eq!((drift.ahead, drift.behind), (0, 1));
    assert_eq!(workspace.repos[1].status().unwrap().ongoing, None);
}

#[test]
fn a_refusal_by_the_server_keeps_its_reason() {
    let remotes = Remotes::new(&["app"]);
    let (first, _) = remotes.pair("app");
    hook(
        &remotes.path().join("app.git/hooks/pre-receive"),
        "echo 'This branch is protected'\nexit 1",
    );
    save(&first, "b.txt", "b\n");
    let error = push(&first).unwrap_err().to_string();
    assert!(error.contains("This branch is protected"), "{error}");
    assert_eq!(distance(&first), (1, 0));
}

/// Yang dipilih pengguna sudah berubah saat gilirannya tiba.
#[test]
fn a_push_only_sends_what_was_chosen() {
    let remotes = Remotes::new(&["app"]);
    let (dir, _) = remotes.pair("app");
    save(&dir, "b.txt", "b\n");
    let chosen = status(&dir).branch.push_target().unwrap();
    let send = || push_chosen(&dir, &chosen, &Cancel::default());
    let remote = || git(&dir, &["ls-remote", "origin"]);
    let before = remote();

    git(&dir, &["switch", "-qc", "secret"]);
    let error = send().unwrap_err().to_string();
    assert_eq!(
        error,
        "This repository is on secret now, not main, so nothing was pushed."
    );
    git(&dir, &["switch", "-q", "main"]);
    save(&dir, "c.txt", "not ready\n");
    let error = send().unwrap_err().to_string();
    assert!(error.contains("main has changed since"), "{error}");
    git(&dir, &["checkout", "-q", "--detach"]);
    let error = send().unwrap_err().to_string();
    assert!(error.contains("HEAD is detached"), "{error}");
    assert_eq!(remote(), before);

    // Kembali seperti yang dipilih.
    git(&dir, &["switch", "-q", "main"]);
    git(&dir, &["reset", "-q", "--hard", "HEAD~1"]);
    send().unwrap();
    assert_ne!(remote(), before);
}

#[test]
fn a_pull_only_changes_the_chosen_branch() {
    let remotes = Remotes::new(&["app"]);
    let (first, second) = remotes.pair("app");
    save(&first, "b.txt", "new\n");
    push(&first).unwrap();
    git(&second, &["switch", "-qc", "other"]);
    let before = head(&second);
    let error = gitok_core::pull(&second, "main", None, &Cancel::default());
    let error = error.unwrap_err().to_string();
    assert!(error.contains("is on other now, not main"), "{error}");
    assert_eq!(head(&second), before);
}

/// Submodule di dalam submodule: yang terdalam harus dikirim lebih dulu.
#[test]
fn nested_submodules_are_pushed_from_the_inside_out() {
    let remotes = Remotes::new(&["app", "libs", "core"]);
    for name in ["core", "libs", "app"] {
        let dir = remotes.clone(name, name);
        save(&dir, "a.txt", "initial\n");
        push(&dir).unwrap();
    }
    let add = |dir: &Path, name: &str| {
        let url = remotes.url(name);
        git(dir, &["submodule", "--quiet", "add", &url, name]);
        git(dir, &["commit", "-qm", name]);
        push(dir).unwrap();
    };
    add(&remotes.path().join("libs"), "core");
    let app = remotes.path().join("app");
    add(&app, "libs");
    git(
        &app,
        &["submodule", "--quiet", "update", "--init", "--recursive"],
    );
    let (libs, core_repo) = (app.join("libs"), app.join("libs/core"));
    for dir in [&libs, &core_repo] {
        configure(dir);
        git(dir, &["switch", "-q", "main"]);
    }
    save(&core_repo, "a.txt", "new\n");
    git(&libs, &["commit", "-qam", "pointer core"]);
    git(&app, &["commit", "-qam", "pointer libs"]);

    let targets = || {
        let workspace = Workspace::open(&app).unwrap();
        let all = workspace.push_targets().into_iter();
        all.map(|(repo, target)| (repo.path.clone(), target))
            .collect::<Vec<_>>()
    };
    let all = targets();
    let order = all.iter().map(|(path, _)| path).collect::<Vec<_>>();
    assert_eq!(order, [&core_repo, &libs, &app]);

    // Yang terdalam ditolak: induknya tidak boleh menyusul.
    let refuse = remotes.path().join("core.git/hooks/pre-receive");
    hook(&refuse, "exit 1");
    let send =
        |(path, target): &(PathBuf, PushTarget)| push_chosen(path, target, &Cancel::default());
    assert!(send(&all[0]).is_err());
    let error = send(&all[1]).unwrap_err().to_string();
    assert!(error.ends_with("Push these first: core"), "{error}");
    assert_eq!(targets(), all);
    fs::remove_file(refuse).unwrap();
    for target in &all {
        send(target).unwrap();
    }
    assert_eq!(targets(), []);
}

#[test]
fn a_fork_refusal_does_not_fetch_or_recommend_pulling_from_the_team() {
    for separate_remote in [true, false] {
        let remotes = Remotes::new(&["team", "fork"]);
        let (team, repo) = remotes.pair("team");
        let fork = remotes.url("fork");
        git(&repo, &["push", &fork, "main"]);
        if separate_remote {
            git(&repo, &["remote", "add", "fork", &fork]);
            git(&repo, &["config", "branch.main.pushRemote", "fork"]);
        } else {
            git(&repo, &["config", "remote.origin.pushurl", &fork]);
        }
        let before = git(&repo, &["rev-parse", "origin/main"]);
        save(&team, "team.txt", "team\n");
        push(&team).unwrap();
        hook(
            &remotes.path().join("fork.git/hooks/pre-receive"),
            "echo 'Fork denied' >&2\necho 'Accès refusé: https://user:dummy_pass@example.invalid/fork' >&2\necho 'Authorization: Bearer dummy_token' >&2\nexit 1",
        );
        save(&repo, "work.txt", "work\n");
        let message = push(&repo).unwrap_err().to_string();
        assert!(message.contains("Fork denied"), "{message}");
        assert!(message.contains("Accès refusé"), "{message}");
        assert!(!message.contains("dummy_"));
        assert!(message.contains("[hidden]"));
        assert!(!message.contains("Pull first"), "{message}");
        assert_eq!(git(&repo, &["rev-parse", "origin/main"]), before);
        assert_eq!(git(Path::new(&fork), &["rev-parse", "main"]), before);
    }
}

#[test]
fn a_queued_push_stops_if_its_destination_changes() {
    let remotes = Remotes::new(&["team", "fork"]);
    let (_, repo) = remotes.pair("team");
    let fork = remotes.url("fork");
    git(&repo, &["remote", "add", "fork", &fork]);
    save(&repo, "new.txt", "queued\n");
    let original = git(&repo, &["ls-remote", "origin"]);
    let chosen = status(&repo).branch.push_target().unwrap();
    for (key, value) in [
        ("branch.main.pushRemote", "fork"),
        ("remote.pushDefault", "fork"),
        ("remote.origin.pushurl", fork.as_str()),
        ("remote.origin.push", "main:refs/heads/other"),
        ("push.default", "matching"),
    ] {
        git(&repo, &["config", key, value]);
        let error = push_chosen(&repo, &chosen, &Cancel::default()).unwrap_err();
        assert!(
            error.to_string().contains("Review the destination"),
            "{key}: {error}"
        );
        git(&repo, &["config", "--unset", key]);
        assert_eq!(git(&repo, &["ls-remote", "origin"]), original);
        assert!(git(&repo, &["ls-remote", "fork"]).is_empty());
    }
    git(&repo, &["config", "push.default", "simple"]);
    push_chosen(&repo, &chosen, &Cancel::default()).unwrap();
}
