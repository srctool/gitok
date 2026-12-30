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
    let failure = push(&first).unwrap_err();
    assert_eq!(
        failure.access_problem(),
        Some(gitok_core::health::AccessProblem::BranchRule)
    );
    let error = failure.to_string();
    assert!(error.contains("This branch is protected"), "{error}");
    assert!(error.contains("pull request"), "{error}");
    assert!(!error.contains("before pulling"), "{error}");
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
    let comparison = chosen.compare_last_fetch(&repo).unwrap();
    assert_eq!(
        comparison.before().oid,
        git(&repo, &["rev-parse", "origin/main"])
    );
    assert_eq!(comparison.after().oid, chosen.commit);
    for (key, value) in [
        ("branch.main.pushRemote", "fork"),
        ("remote.pushDefault", "fork"),
        ("remote.origin.pushurl", fork.as_str()),
        ("remote.origin.push", "main:refs/heads/other"),
        ("push.default", "matching"),
    ] {
        git(&repo, &["config", key, value]);
        assert!(
            chosen
                .compare_last_fetch(&repo)
                .unwrap_err()
                .to_string()
                .contains("destination changed"),
            "{key}"
        );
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

#[test]
fn previews_follow_pull_and_push_separately_without_touching_refs() {
    use gitok_core::GraphFilter::{Incoming, Outgoing};
    let remotes = Remotes::new(&["team", "fork"]);
    let (other, repo) = remotes.pair("team");
    git(&repo, &["remote", "add", "personal", &remotes.url("fork")]);
    git(&repo, &["config", "branch.main.pushRemote", "personal"]);
    assert!(
        Outgoing
            .log(&repo, 10)
            .unwrap_err()
            .to_string()
            .contains("Fetch")
    );
    git(&repo, &["push", "personal", "main"]);
    assert!(Outgoing.log(&repo, 10).unwrap().commits.is_empty());
    save(&other, "team", "incoming");
    push(&other).unwrap();
    fetch(&repo).unwrap();
    save(&repo, "first", "one");
    let first = head(&repo);
    save(&repo, "second", "two");
    let refs = git(&repo, &["show-ref"]);
    let (incoming, time) = Incoming.log_with_fetch_time(&repo, 10).unwrap();
    assert!(time.is_some());
    assert!(Outgoing.log_with_fetch_time(&repo, 10).unwrap().1.is_none());
    assert_eq!(git(&repo, &["show-ref"]), refs);
    git(&repo, &["fetch", "personal"]);
    let refs = git(&repo, &["show-ref"]);
    assert!(Incoming.log_with_fetch_time(&repo, 10).unwrap().1.is_none());
    assert!(Outgoing.log_with_fetch_time(&repo, 10).unwrap().1.is_some());
    assert_eq!(incoming.commits.len(), 1);
    assert_eq!(incoming.commits[0].oid, head(&other));
    assert!(Outgoing.log(&repo, 1).unwrap().has_more);
    let outgoing = Outgoing.log(&repo, 10).unwrap();
    assert_eq!(outgoing.commits.len(), 2);
    assert_eq!(outgoing.commits[0].oid, head(&repo));
    assert_eq!(outgoing.commits[1].oid, first);
    git(
        &repo,
        &["config", "remote.personal.pushurl", &remotes.url("team")],
    );
    assert!(Outgoing.log(&repo, 10).is_err());
    assert_eq!(git(&repo, &["show-ref"]), refs);
}

#[test]
fn push_counts_and_sends_only_the_fork_branch() {
    let remotes = Remotes::new(&["team", "fork"]);
    let (_, repo) = remotes.pair("team");
    git(&repo, &["remote", "add", "personal", &remotes.url("fork")]);
    git(&repo, &["push", "personal", "main"]);
    save(&repo, "team.txt", "shared\n");
    push(&repo).unwrap();
    git(&repo, &["config", "remote.pushDefault", "origin"]);
    git(&repo, &["config", "branch.main.pushRemote", "personal"]);
    let branch = status(&repo).branch;
    assert_eq!((branch.ahead, branch.outgoing), (0, Some(1)));
    assert!(branch.push_config.summary().starts_with("personal/main"));
    assert_eq!(Workspace::open(&repo).unwrap().push_targets().len(), 1);
    push(&repo).unwrap();
    assert_eq!(status(&repo).branch.outgoing, Some(0));
    let team = git(&repo, &["rev-parse", "origin/main"]);
    save(&repo, "fork.txt", "personal\n");
    push(&repo).unwrap();
    let branch = status(&repo).branch;
    assert_eq!((branch.ahead, branch.outgoing), (1, Some(0)));
    assert!(Workspace::open(&repo).unwrap().push_targets().is_empty());
    assert_eq!(git(&repo, &["rev-parse", "origin/main"]), team);
    assert_eq!(git(&repo, &["rev-parse", "personal/main"]), head(&repo));
    assert_eq!(branch.upstream.as_deref(), Some("origin/main"));
}

#[test]
fn push_refspec_is_pinned_and_never_includes_extra_tags() {
    let remotes = Remotes::new(&["team"]);
    let (_, repo) = remotes.pair("team");
    let original = head(&repo);
    save(&repo, "review", "candidate");
    git(&repo, &["tag", "-a", "private", "-m", "private"]);
    git(&repo, &["config", "push.followTags", "true"]);
    git(
        &repo,
        &[
            "config",
            "remote.origin.push",
            "refs/heads/main:refs/heads/review/one",
        ],
    );
    let branch = status(&repo).branch;
    assert!(
        branch
            .push_config
            .summary()
            .starts_with("origin/review/one")
    );
    push(&repo).unwrap();
    let remote = remotes.path().join("team.git");
    assert_eq!(git(&remote, &["rev-parse", "main"]), original);
    assert_eq!(git(&remote, &["rev-parse", "review/one"]), head(&repo));
    assert!(git(&remote, &["tag"]).is_empty());
    assert_eq!(status(&repo).branch.outgoing, Some(0));
}

#[test]
fn quick_push_blocks_multiple_addresses_refs_and_implicit_fanout() {
    let remotes = Remotes::new(&["team", "copy"]);
    let (_, repo) = remotes.pair("team");
    let original = git(&repo, &["ls-remote", "origin"]);
    save(&repo, "review", "candidate");
    for (key, values) in [
        (
            "remote.origin.pushurl",
            vec![remotes.url("team"), remotes.url("copy")],
        ),
        (
            "remote.origin.push",
            vec!["main:review".into(), "main:other".into()],
        ),
        ("push.default", vec!["matching".into()]),
        ("push.default", vec!["nothing".into()]),
        ("remote.origin.mirror", vec!["true".into()]),
    ] {
        for value in &values {
            git(&repo, &["config", "--add", key, value]);
        }
        let branch = status(&repo).branch;
        let reason = branch.push_config.problem().unwrap();
        assert!(reason.contains("Quick Push"), "{reason}");
        if values.len() > 1 {
            for value in &values {
                // Alamat lokal boleh menyamarkan direktori pribadi, tetapi
                // kedua repo dan setiap refspec harus tetap dapat dibedakan.
                let visible = if key == "remote.origin.pushurl" {
                    Path::new(value).file_name().unwrap().to_str().unwrap()
                } else {
                    value.as_str()
                };
                assert!(reason.contains(visible), "{reason}");
            }
        }
        assert!(push(&repo).is_err());
        git(&repo, &["config", "--unset-all", key]);
        assert_eq!(git(&repo, &["ls-remote", "origin"]), original);
        assert!(git(Path::new(&remotes.url("copy")), &["branch", "--list"]).is_empty());
    }
}

#[test]
fn upstream_and_current_modes_resolve_different_branch_names() {
    let remotes = Remotes::new(&["team"]);
    let (_, repo) = remotes.pair("team");
    git(&repo, &["branch", "-m", "local"]);
    save(&repo, "local.txt", "change");
    let original = git(&repo, &["rev-parse", "origin/main"]);
    assert!(push(&repo).is_err(), "simple must refuse different names");
    git(&repo, &["config", "push.default", "current"]);
    push(&repo).unwrap();
    assert_eq!(git(&repo, &["rev-parse", "origin/main"]), original);
    assert_eq!(git(&repo, &["rev-parse", "origin/local"]), head(&repo));
    git(&repo, &["config", "push.default", "upstream"]);
    let branch = status(&repo).branch;
    assert_eq!(branch.push_config.label().as_deref(), Some("origin/main"));
    assert_eq!(branch.outgoing, Some(1));
    push(&repo).unwrap();
    assert_eq!(git(&repo, &["rev-parse", "origin/main"]), head(&repo));
}

#[test]
fn push_preview_hides_credentials_and_rechecks_url_rewrites() {
    let remotes = Remotes::new(&["team"]);
    let (_, repo) = remotes.pair("team");
    save(&repo, "next", "candidate");
    let key = "url.https://user:dummy_secret@example.invalid/.insteadOf";
    git(&repo, &["config", key, "alias:"]);
    git(
        &repo,
        &[
            "config",
            "remote.origin.pushurl",
            "alias:project.git?access_token=dummy_key",
        ],
    );
    let target = status(&repo).branch.push_target().unwrap();
    let preview = format!("{target:?} {}", target.push_config.summary());
    assert!(preview.contains("example.invalid/project.git"));
    assert!(!preview.contains("dummy_"));
    git(&repo, &["config", "--unset", key]);
    git(
        &repo,
        &["config", "remote.origin.pushurl", &remotes.url("team")],
    );
    assert!(push_chosen(&repo, &target, &Cancel::default()).is_err());
    assert_ne!(head(&remotes.path().join("team.git")), head(&repo));
}

#[test]
fn checking_push_reads_the_original_push_url_without_changing_local_refs() {
    use gitok_core::{PushReceipt::*, check_push};
    let remotes = Remotes::new(&["team", "fork"]);
    let (_, repo) = remotes.pair("team");
    let fork = remotes.url("fork");
    git(&repo, &["config", "remote.origin.pushurl", &fork]);
    save(&repo, "candidate", "local");
    let target = status(&repo).branch.push_target().unwrap();
    let fetch_head = repo.join(".git/FETCH_HEAD");
    fs::write(&fetch_head, "mine\n").unwrap();
    let check = || {
        // The intervening pushes can update remote-tracking refs.
        let before = git(&repo, &["show-ref"]);
        let result = check_push(&repo, &target).unwrap();
        assert_eq!(git(&repo, &["show-ref"]), before);
        assert_eq!(fs::read_to_string(&fetch_head).unwrap(), "mine\n");
        result
    };
    assert_eq!(check(), BranchMissing);
    git(&repo, &["push", &fork, "main"]);
    assert_eq!(check(), Found);
    save(&repo, "later", "next");
    git(&repo, &["push", &fork, "main"]);
    assert_eq!(check(), Found);
    let other = remotes.clone("fork", "third");
    save(&other, "unknown", "next");
    push(&other).unwrap();
    assert_eq!(check(), Unknown);
    fs::rename(&fork, remotes.url("moved")).unwrap();
    assert_eq!(check(), Unknown);
    git(&repo, &["config", "--unset", "remote.origin.pushurl"]);
    assert!(check_push(&repo, &target).is_err());
}

#[test]
fn manual_push_selects_one_branch_without_changing_pull_or_push_config() {
    let remotes = Remotes::new(&["source", "mine"]);
    let (_, repo) = remotes.pair("source");
    git(&repo, &["remote", "add", "team", &remotes.url("mine")]);
    git(&repo, &["config", "remote.team.push", "main:extra"]);
    git(
        &repo,
        &["config", "--add", "remote.team.push", "main:also-extra"],
    );
    let before = git(&repo, &["config", "--local", "--list"]);
    let remote = gitok_core::remotes(&repo)
        .unwrap()
        .into_iter()
        .find(|r| r.name == "team")
        .unwrap();
    let default = status(&repo).branch.push_target().unwrap();
    for invalid in ["", "--all", "refs/tags/tag", "a:b", "HEAD", "foo..bar"] {
        assert!(default.for_remote(&repo, &remote, invalid).is_err());
    }
    let (target, count) = default.for_remote(&repo, &remote, "new/review").unwrap();
    assert_eq!(count, None);
    assert_eq!(
        target.push_config.label().as_deref(),
        Some("team/new/review")
    );
    push_chosen(&repo, &target, &Cancel::default()).unwrap();
    let mine = remotes.path().join("mine.git");
    assert_eq!(
        git(&mine, &["for-each-ref", "--format=%(refname)"]),
        "refs/heads/new/review"
    );
    assert_eq!(git(&repo, &["config", "--local", "--list"]), before);
    assert_eq!(
        default.for_remote(&repo, &remote, "new/review").unwrap().1,
        Some(0)
    );
    assert_eq!(
        gitok_core::check_push(&repo, &target).unwrap(),
        gitok_core::PushReceipt::Found
    );
    let (stale, _) = default.for_remote(&repo, &remote, "next").unwrap();
    git(
        &repo,
        &["config", "remote.team.pushurl", &remotes.url("source")],
    );
    assert!(push_chosen(&repo, &stale, &Cancel::default()).is_err());
    assert!(git(&repo, &["ls-remote", "origin", "next"]).is_empty());
    assert!(default.for_remote(&repo, &remote, "next").is_err());
}

#[test]
fn saved_destination_survives_refresh_without_changing_git_defaults() {
    use gitok_core::set_push_choice;
    let remotes = Remotes::new(&["source", "publish"]);
    let (_, repo) = remotes.pair("source");
    git(&repo, &["remote", "add", "work", &remotes.url("publish")]);
    let remote = gitok_core::remotes(&repo)
        .unwrap()
        .into_iter()
        .find(|r| r.name == "work")
        .unwrap();
    let original = git(
        &repo,
        &[
            "rev-parse",
            "--symbolic-full-name",
            "@{push}",
            "@{upstream}",
        ],
    );
    let branch = || status(&repo).branch;
    let initial = branch().push_target().unwrap();
    let (manual, _) = initial.for_remote(&repo, &remote, "review").unwrap();
    set_push_choice(&repo, &manual, true).unwrap();
    let target = branch().push_target().unwrap();
    assert!(target.push_config.remembered());
    assert_eq!(target.push_config.label().as_deref(), Some("work/review"));
    assert!(git(&repo, &["ls-remote", "work"]).is_empty());
    assert!(push_chosen(&repo, &initial, &Cancel::default()).is_err());
    push(&repo).unwrap();
    assert_eq!(git(&repo, &["rev-parse", "work/review"]), head(&repo));
    assert_eq!(branch().outgoing, Some(0));
    assert_eq!(
        git(
            &repo,
            &[
                "rev-parse",
                "--symbolic-full-name",
                "@{push}",
                "@{upstream}"
            ]
        ),
        original
    );
    git(&repo, &["switch", "-qc", "independent"]);
    assert!(!branch().push_config.remembered());
    git(&repo, &["switch", "-q", "main"]);
    set_push_choice(&repo, &target, false).unwrap();
    assert_eq!(branch().push_target().unwrap(), initial);
    assert!(push_chosen(&repo, &target, &Cancel::default()).is_err());
}

#[test]
fn pull_request_uses_the_actual_push_endpoint_and_the_pull_base() {
    let remotes = Remotes::new(&["app"]);
    let (_, repo) = remotes.pair("app");
    git(
        &repo,
        &["remote", "set-url", "origin", "git@github.com:team/app.git"],
    );
    git(
        &repo,
        &[
            "config",
            "remote.origin.pushurl",
            "https://test:dummy_password@github.com/author/app.git",
        ],
    );
    git(
        &repo,
        &[
            "config",
            "remote.origin.push",
            "main:refs/heads/feature/x#2",
        ],
    );
    let branch = status(&repo).branch;
    let link = branch.push_config.pull_request().unwrap();
    assert_eq!(link.from, "author/app:feature/x#2");
    assert_eq!(link.to, "team/app:main");
    assert_eq!(
        link.url,
        "https://github.com/team/app/compare/main...author:feature/x%232?expand=1"
    );
    assert!(!format!("{branch:?}").contains("dummy_password"));
    git(
        &repo,
        &[
            "config",
            "remote.origin.pushurl",
            "https://github.com.example.invalid/author/app.git",
        ],
    );
    assert!(status(&repo).branch.push_config.pull_request().is_none());
}

#[test]
fn push_counts_use_the_configured_fetch_refspec_and_respect_exclusions() {
    let remotes = Remotes::new(&["team", "personal"]);
    let (_, repo) = remotes.pair("team");
    git(&repo, &["remote", "add", "fork", &remotes.url("personal")]);
    git(
        &repo,
        &[
            "config",
            "remote.fork.fetch",
            "+refs/heads/*:refs/remotes/alternate/*",
        ],
    );
    git(&repo, &["config", "branch.main.pushRemote", "fork"]);
    git(&repo, &["push", "fork", "main"]);
    let branch = status(&repo).branch;
    assert_eq!(
        branch.push_config.tracking_ref(),
        Some("refs/remotes/alternate/main")
    );
    assert_eq!(branch.outgoing, Some(0));
    git(
        &repo,
        &["config", "--add", "remote.fork.fetch", "^refs/heads/main"],
    );
    let branch = status(&repo).branch;
    assert_eq!(branch.push_config.tracking_ref(), None);
    assert_eq!(branch.outgoing, None);
}

#[test]
fn publishing_after_remote_rename_keeps_the_approved_pull_source() {
    let remotes = Remotes::new(&["team", "personal"]);
    let (_, repo) = remotes.pair("team");
    git(&repo, &["remote", "rename", "origin", "upstream"]);
    git(
        &repo,
        &["remote", "add", "origin", &remotes.url("personal")],
    );
    git(&repo, &["switch", "-qc", "feature/a"]);
    git(&repo, &["config", "branch.feature/a.pushRemote", "origin"]);
    let target = status(&repo).branch.push_target().unwrap();
    assert_eq!(
        target.push_config.label().as_deref(),
        Some("origin/feature/a")
    );
    git(&repo, &["remote", "rename", "origin", "publish"]);
    assert!(push_chosen(&repo, &target, &Cancel::default()).is_err());
    assert!(git(&repo, &["ls-remote", "publish"]).is_empty());
    git(&repo, &["config", "branch.feature/a.pushRemote", "publish"]);
    push(&repo).unwrap();
    assert_eq!(
        status(&repo).branch.upstream.as_deref(),
        Some("publish/feature/a")
    );
    assert_eq!(git(&repo, &["config", "branch.main.remote"]), "upstream");
    assert!(git(&repo, &["ls-remote", "upstream", "refs/heads/feature/a"]).is_empty());
}

#[test]
fn pull_checks_the_fetched_tree_and_never_auto_stashes() {
    let remotes = Remotes::new(&["app"]);
    let (first, repo) = remotes.pair("app");
    let before = head(&repo);
    git(&repo, &["config", "merge.autoStash", "true"]);
    git(&repo, &["config", "rebase.autoStash", "true"]);
    let file = "new file.txt";
    save(&first, file, "incoming\n");
    push(&first).unwrap();
    fs::write(repo.join(file), "draft\n").unwrap();
    let error = pull(&repo).unwrap_err();
    assert!(
        matches!(&error, GitError::WouldOverwrite {path, destination} if path == Path::new(file) && destination == "origin/main"),
        "{error}"
    );
    assert_eq!(head(&repo), before);
    assert_eq!(git(&repo, &["rev-parse", "origin/main"]), head(&first));
    assert_eq!(fs::read_to_string(repo.join(file)).unwrap(), "draft\n");
    fs::rename(repo.join(file), repo.join("elsewhere.txt")).unwrap();
    fs::write(repo.join("a.txt"), "unstaged\n").unwrap();
    pull(&repo).unwrap();
    assert_eq!(head(&repo), head(&first));
    assert_eq!(
        fs::read_to_string(repo.join("a.txt")).unwrap(),
        "unstaged\n"
    );
    assert_eq!(
        fs::read_to_string(repo.join("elsewhere.txt")).unwrap(),
        "draft\n"
    );
    assert!(git(&repo, &["stash", "list"]).is_empty());
}

#[test]
fn diverged_pull_only_flags_local_edits_on_incoming_paths() {
    let remotes = Remotes::new(&["app"]);
    let (friend, repo) = remotes.pair("app");
    save(&repo, "mine.txt", "committed here\n");
    let before = head(&repo);
    save(&friend, "a.txt", "remote\n");
    push(&friend).unwrap();
    git(&repo, &["config", "merge.autoStash", "true"]);
    fs::write(repo.join("mine.txt"), "another local edit\n").unwrap();
    fs::write(repo.join("a.txt"), "draft\n").unwrap();
    let error = pull(&repo).unwrap_err();
    assert!(
        matches!(&error, GitError::WouldOverwrite {path, ..} if path == Path::new("a.txt")),
        "{error}"
    );
    assert_eq!(head(&repo), before);
    assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "draft\n");
    git(&repo, &["restore", "a.txt"]);
    pull(&repo).unwrap();
    assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "remote\n");
    assert_eq!(
        fs::read_to_string(repo.join("mine.txt")).unwrap(),
        "another local edit\n"
    );
    assert!(git(&repo, &["stash", "list"]).is_empty());
}

#[test]
fn missing_tracking_ref_is_not_proof_the_branch_needs_publishing() {
    let remotes = Remotes::new(&["team", "fork"]);
    let (_, repo) = remotes.pair("team");
    git(&repo, &["remote", "add", "personal", &remotes.url("fork")]);
    git(&repo, &["push", "personal", "main"]);
    git(&repo, &["config", "branch.main.pushRemote", "personal"]);
    let config = git(&repo, &["config", "--local", "--list"]);
    git(&repo, &["update-ref", "-d", "refs/remotes/origin/main"]);
    let branch = status(&repo).branch;
    assert_eq!(branch.upstream, None);
    use gitok_core::UpstreamPresence::{Absent, Present, Unknown};
    assert_eq!(branch.missing_upstream.as_deref(), Some("origin/main"));
    assert_eq!(branch.check_upstream(&repo).unwrap(), Present);
    assert!(git(&repo, &["for-each-ref", "refs/remotes/origin"]).is_empty());
    git(
        Path::new(&remotes.url("team")),
        &["update-ref", "-d", "refs/heads/main"],
    );
    assert_eq!(branch.check_upstream(&repo).unwrap(), Absent);
    assert_eq!(
        gitok_core::check_push(&repo, &branch.push_target().unwrap()).unwrap(),
        gitok_core::PushReceipt::Found
    );
    git(&repo, &["switch", "-qc", "new"]);
    assert_eq!(branch.check_upstream(&repo).unwrap(), Unknown);
    let new = status(&repo).branch;
    assert!(new.missing_upstream.is_none() && new.upstream.is_none());
    git(&repo, &["switch", "-q", "main"]);
    assert_eq!(branch.outgoing, Some(0));
    assert_eq!(branch.push_config.label().as_deref(), Some("personal/main"));
    assert_eq!(git(&repo, &["config", "--local", "--list"]), config);
}

#[test]
fn rejected_fork_push_compares_the_actual_destination_and_ff_only_uses_the_team() {
    let storage = Remotes::new(&["team", "fork"]);
    let (team, repo) = storage.pair("team");
    git(&repo, &["remote", "add", "personal", &storage.url("fork")]);
    git(&repo, &["push", "personal", "main"]);
    git(&repo, &["config", "branch.main.pushRemote", "personal"]);
    let fork = storage.clone("fork", "outside");
    let stale = git(&repo, &["rev-parse", "origin/main"]);
    save(&fork, "fork.txt", "outside");
    push(&fork).unwrap();
    save(&team, "team.txt", "team");
    push(&team).unwrap();
    save(&repo, "mine.txt", "mine");
    let config = git(&repo, &["config", "--local", "--list"]);
    let before = head(&repo);
    let error = push(&repo).unwrap_err().to_string();
    assert!(
        error.contains("personal/main")
            && error.contains("Incoming (1)")
            && error.contains("Outgoing (1)")
            && error.contains(&head(&fork)[..7])
            && error.contains(&before[..7]),
        "{error}"
    );
    assert!(!error.contains("Pull first") && !error.contains("git pull"));
    assert_eq!(git(&repo, &["rev-parse", "origin/main"]), stale);
    assert_eq!(git(&repo, &["rev-parse", "personal/main"]), head(&fork));
    let error = gitok_core::pull(
        &repo,
        "main",
        Some(gitok_core::PullStrategy::FastForward),
        &Cancel::default(),
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("origin/main")
            && error.contains(&head(&team)[..7])
            && error.contains(&before[..7]),
        "{error}"
    );
    assert_eq!(head(&repo), before);
    assert_eq!(git(&repo, &["config", "--local", "--list"]), config);
    assert_eq!(
        git(&repo, &["ls-remote", "personal", "main"])[..40],
        head(&fork)
    );
}

#[test]
fn interrupted_push_verification_never_replays_or_follows_a_changed_url() {
    use gitok_core::{PushCheckpoint, PushReceipt::*};
    let store = Remotes::new(&["team", "other"]);
    let (_, repo) = store.pair("team");
    save(&repo, "work", "mine");
    let capture = || PushCheckpoint::capture(&status(&repo).branch.push_target().unwrap()).unwrap();
    let json = serde_json::to_string(&capture()).unwrap();
    assert!(!json.contains("team.git"));
    let pending: PushCheckpoint = serde_json::from_str(&json).unwrap();
    let original = head(&repo);
    let before = git(&repo, &["ls-remote", "origin", "main"]);
    assert_eq!(pending.verify(&repo), Missing);
    assert_eq!(git(&repo, &["ls-remote", "origin", "main"]), before);
    push(&repo).unwrap();
    assert_eq!(pending.verify(&repo), Found);
    git(&repo, &["remote", "set-url", "origin", &store.url("other")]);
    assert_eq!(pending.verify(&repo), Unknown);
    git(
        &repo,
        &["remote", "set-url", "origin", &store.url("offline")],
    );
    assert_eq!(capture().verify(&repo), Unknown);
    git(
        &repo,
        &[
            "remote",
            "set-url",
            "origin",
            "https://user:dummy_pass@example.invalid/team.git",
        ],
    );
    assert!(
        !serde_json::to_string(&capture())
            .unwrap()
            .contains("dummy_pass")
    );
    assert_eq!(head(&repo), original);
}

#[test]
fn interrupted_push_verification_requires_the_original_worktree_and_manual_destination() {
    use gitok_core::{PushCheckpoint, PushReceipt::*};
    let store = Remotes::new(&["team", "mine"]);
    let (_, repo) = store.pair("team");
    git(&repo, &["remote", "add", "fork", &store.url("mine")]);
    let fork = gitok_core::remotes(&repo)
        .unwrap()
        .into_iter()
        .find(|r| r.name == "fork")
        .unwrap();
    let (target, _) = status(&repo)
        .branch
        .push_target()
        .unwrap()
        .for_remote(&repo, &fork, "review")
        .unwrap();
    let pending = PushCheckpoint::capture(&target).unwrap();
    assert_eq!(pending.verify(&repo), BranchMissing);
    push_chosen(&repo, &target, &Cancel::default()).unwrap();
    assert_eq!(pending.verify(&repo), Found);

    // Klon baru punya path, HEAD, dan tujuan yang sama.
    std::fs::rename(&repo, store.path().join("old")).unwrap();
    let replacement = store.clone("team", "second");
    git(&replacement, &["remote", "add", "fork", &store.url("mine")]);
    assert_eq!(head(&replacement), target.commit);
    assert_eq!(pending.verify(&replacement), Unknown);
}
