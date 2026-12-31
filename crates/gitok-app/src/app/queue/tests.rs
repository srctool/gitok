use std::{fs, process::Command};

use gitok_core::{RepoStatus, Workspace};
use tempfile::TempDir;

use super::*;

impl Operations {
    fn add(&mut self, repo: PathBuf, action: Action) -> Option<LaneKey> {
        self.enqueue(Job::new(Path::new("project"), repo, action))
    }

    fn add_batch(&mut self, repo: PathBuf, action: Action) -> Option<LaneKey> {
        self.enqueue(Job::batch(Path::new("project"), repo, action))
    }
}

fn target(branch: &str) -> PushTarget {
    PushTarget {
        branch: branch.into(),
        commit: format!("commit on {branch}"),
        push_config: Default::default(),
    }
}

fn commit() -> Action {
    Action::Commit {
        message: "message".into(),
        during: None,
    }
}

fn pull(then_push: bool) -> Action {
    Action::Pull {
        branch: "main".into(),
        then_push: then_push.then(Default::default),
        strategy: None,
    }
}

fn stage() -> Action {
    Action::Stage(Vec::new())
}

/// Tambahkan dan kembalikan jalurnya, yang harus belum dipakai.
fn begin(all: &mut Operations, repo: &str, action: Action) -> LaneKey {
    let lane = all
        .add(repo.into(), action)
        .expect("the lane should be empty");
    all.next(&lane).unwrap();
    lane
}

/// Seolah-olah pengguna memintanya lebih lama lagi.
fn age(all: &mut Operations, lane: &LaneKey, by: Duration) {
    let job = all.lanes.get_mut(lane).and_then(VecDeque::front_mut);
    let job = job
        .and_then(Arc::get_mut)
        .expect("job should have no other owners");
    job.asked -= by;
}

fn names(all: &Operations, lane: &LaneKey) -> Vec<&'static str> {
    let queue = all.lanes.get(lane).into_iter().flatten();
    queue.map(|job| job.action.name()).collect()
}

#[test]
fn one_repository_works_in_the_order_of_the_clicks() {
    let mut all = Operations::default();
    let lane = begin(&mut all, "a", stage());
    assert_eq!(all.add("a".into(), Action::Unstage(Vec::new())), None);
    assert_eq!(all.add("a".into(), commit()), None);
    assert_eq!(names(&all, &lane), ["stage", "unstage", "commit"]);
    assert_eq!(all.waiting(), 2);

    for left in [&["unstage", "commit"][..], &["commit"], &[]] {
        let finished = all.finish(&lane, Ending::Done);
        all.has_been_read(Instant::now(), |_| true);
        assert_eq!(names(&all, &lane), left);
        assert_eq!(finished.is_stale, left.is_empty());
        assert!(finished.dropped.is_empty() && finished.then.is_none());
    }
    assert!(all.is_idle() && all.next(&lane).is_none());
}

#[test]
fn a_failure_only_drops_what_was_waiting_for_it() {
    let mut all = Operations::default();
    let lane = begin(&mut all, "a", stage());
    all.add("a".into(), commit());
    let push = begin(&mut all, "a", Action::Fetch);
    let other = begin(&mut all, "b", stage());
    all.add("b".into(), commit());

    let finished = all.finish(&lane, Ending::Stopped);
    assert_eq!(finished.dropped, ["commit"]);
    assert!(finished.is_stale);
    assert_eq!(names(&all, &push), ["fetch"]);
    assert_eq!(names(&all, &other), ["stage", "commit"]);
}

#[test]
fn independent_repositories_and_lanes_run_side_by_side() {
    let mut all = Operations::default();
    begin(&mut all, "a", Action::Push(target("main")));
    // `begin` gagal bila harus menunggu.
    begin(&mut all, "a", stage());
    begin(&mut all, "a", Action::RemoveWorktree("w".into()));
    begin(&mut all, "b", Action::Push(target("main")));
    begin(&mut all, "b", pull(false));
    assert_eq!(all.active().count(), 5);
    assert_eq!(all.waiting(), 0);
}

#[test]
fn every_action_knows_what_it_has_to_wait_for() {
    use Kind::*;
    const ALL: [Kind; 11] = [
        Edit, Compose, Commit, Checkout, Initialize, Stash, DropStash, Pull, Fetch, Push, Worktree,
    ];
    for kind in ALL.into_iter().chain([Rewrite, Create, Config, SmartSync]) {
        assert!(kind.excludes(SmartSync));
        assert!(SmartSync.excludes(kind));
        assert!(kind.excludes(Rewrite));
        assert!(Rewrite.excludes(kind));
        assert!(kind.excludes(Create));
        assert!(Create.excludes(kind));
        assert!(kind.excludes(Config));
        assert!(Config.excludes(kind));
    }
    let moving = [Compose, Commit, Checkout, Initialize, Pull, Fetch, Push];
    // Yang tidak boleh menyusul selama yang di kiri belum selesai.
    for (active, refused) in [
        (Edit, &[Compose][..]),
        (Compose, &[Compose, Commit]),
        (Commit, &moving),
        (Checkout, &moving),
        (Initialize, &moving),
        (Stash, &[Compose, Stash, DropStash]),
        (DropStash, &[Compose, Stash, DropStash]),
        (Pull, &moving),
        (Fetch, &[Pull, Fetch, Push]),
        (Push, &[Pull, Fetch, Push]),
        (Worktree, &[Worktree]),
    ] {
        let found = ALL
            .into_iter()
            .filter(|new| active.excludes(*new))
            .collect::<Vec<_>>();
        assert_eq!(found, refused, "while {active:?} is active");
    }
}

#[test]
fn creating_a_repository_reserves_only_its_destination() {
    let mut all = Operations::default();
    let lane = begin(
        &mut all,
        "new",
        Action::Clone("https://example.org/repo".into()),
    );
    assert!(all.refusal("new".as_ref(), Kind::Create).is_some());
    assert_eq!(all.refusal("other".as_ref(), Kind::Create), None);
    assert!(all.next(&lane).unwrap().can_cancel());
    all.cancel("new".as_ref());
    assert!(all.next(&lane).unwrap().cancel.is_requested());
    all.finish(&lane, Ending::Stopped);
    let lane = begin(&mut all, "new", Action::Init);
    assert!(!all.next(&lane).unwrap().can_cancel());
    all.close();
    assert_eq!(
        all.refusal("other".as_ref(), Kind::Create),
        Some(IS_CLOSING)
    );
    all.finish(&lane, Ending::Done);
    assert!(all.is_idle());
}

#[test]
fn a_refusal_only_concerns_its_own_repository() {
    let mut all = Operations::default();
    begin(&mut all, "a", commit());
    let ask = |repo: &str, kind| all.refusal(repo.as_ref(), kind);
    assert_eq!(ask("a", Kind::Push), Some("Wait for the commit to finish"));
    assert_eq!(ask("a", Kind::Edit), None);
    assert_eq!(ask("b", Kind::Push), None);
}

/// Data di layar masih yang lama sampai repo dibaca ulang. Tombol yang memakainya
/// tidak boleh aktif sebentar di antaranya.
#[test]
fn nothing_uses_what_was_shown_before_the_last_commit() {
    let mut all = Operations::default();
    let ask = |all: &Operations, repo: &str| {
        let kinds = [Kind::Compose, Kind::Commit, Kind::Push, Kind::Edit];
        kinds.map(|kind| all.refusal(repo.as_ref(), kind))
    };
    let lane = begin(&mut all, "a", commit());
    let before = Instant::now();
    assert!(all.finish(&lane, Ending::Done).is_stale);
    let waiting = Some(OUTDATED);
    assert_eq!(ask(&all, "a"), [waiting, waiting, waiting, None]);
    assert_eq!(ask(&all, "b"), [None; 4]);
    // Membaca proyek lain tidak menyegarkan repo ini.
    assert!(!all.has_been_read(Instant::now(), |repo| repo == Path::new("b")));
    assert_eq!(ask(&all, "a"), [waiting, waiting, waiting, None]);
    // Yang mulai dibaca sebelum commit selesai belum tentu memuatnya.
    assert!(!all.has_been_read(before, |_| true));
    assert_eq!(ask(&all, "a"), [waiting, waiting, waiting, None]);
    assert!(all.has_been_read(Instant::now(), |_| true));
    assert_eq!(ask(&all, "a"), [None; 4]);

    // Yang gagal tidak mengubah apa pun, jadi bisa langsung diulangi.
    let lane = begin(&mut all, "a", commit());
    all.finish(&lane, Ending::Stopped);
    assert_eq!(ask(&all, "a"), [None; 4]);
}

#[test]
fn quick_actions_never_mention_their_progress() {
    let mut all = Operations::default();
    let shown = |all: &Operations| all.shown("a".as_ref()).map(|(job, _)| job.progress());
    let push = begin(&mut all, "a", Action::Push(target("main")));
    assert_eq!(shown(&all), None);
    age(&mut all, &push, QUIET);
    assert_eq!(shown(&all).unwrap(), "Pushing...");
    // Yang baru dimulai belum menggantikan yang sudah terlihat.
    let staging = begin(&mut all, "a", stage());
    assert_eq!(shown(&all).unwrap(), "Pushing...");
    age(&mut all, &staging, QUIET);
    assert_eq!(shown(&all).unwrap(), "Staging...");
}

#[test]
fn progress_announcements_skip_elapsed_seconds_and_duplicate_batch_updates() {
    let project = Path::new("project");
    let job = Job::new(project, "a".into(), Action::Fetch);
    job.started.set(Instant::now() - SLOW).unwrap();
    assert!(job.progress().starts_with("Fetching... 0:"));
    assert_eq!(job.progress_announcement().as_deref(), Some("Fetching..."));
    assert!(job.cancel.request());
    assert_eq!(
        job.progress_announcement().as_deref(),
        Some("Cancelling...")
    );
    let batch = Job::batch(project, "a".into(), Action::Fetch);
    assert!(batch.progress_announcement().is_none());
}

#[test]
fn success_is_told_in_the_words_of_the_request() {
    let told =
        |action, outcome| Job::new(Path::new("project"), "a".into(), action).success(&outcome);
    let sent = || Action::Push(target("main"));
    let committed = Outcome::Committed(Some("1a2b3c4".into()));
    assert_eq!(told(commit(), committed).unwrap(), "Committed 1a2b3c4");
    let unknown = Outcome::Committed(None);
    assert_eq!(told(commit(), unknown).unwrap(), "Committed");
    assert_eq!(
        told(sent(), Outcome::Done).unwrap(),
        "Pushed main to the remote"
    );
    // Yang langsung terlihat di halamannya tidak perlu disebut.
    assert_eq!(told(stage(), Outcome::Done), None);

    // Sync baru berhasil setelah push-nya.
    let mut all = Operations::default();
    let lane = begin(&mut all, "a", pull(true));
    let job = all.next(&lane).unwrap();
    assert_eq!(job.success(&Outcome::Pulled(target("main"))), None);
    let then = all.finish(&lane, Ending::Pulled(target("main"))).then;
    let text = then.unwrap().success(&Outcome::Done).unwrap();
    assert_eq!(text, "Synced main with the remote");
}

fn auto_commit(agent: Option<Agent>) -> Action {
    Action::Compose {
        scope: Scope::Tracked,
        agent,
        style: Default::default(),
        replaces: String::new(),
    }
}

#[test]
fn auto_commit_only_writes_and_lets_staging_continue() {
    let temp = repository();
    let dir = temp.path();
    let repo = dir.to_str().unwrap();
    fs::write(dir.join("a.txt"), "edit\n").unwrap();
    let everything = || {
        let files = git(dir, &["ls-files", "--stage"]);
        (files, git(dir, &["log", "--format=%H"]))
    };
    let before = everything();
    let mut all = Operations::default();
    let lane = begin(&mut all, repo, auto_commit(None));
    let job = all.next(&lane).unwrap();
    let result = job.run();
    assert!(matches!(&result, Ok(Outcome::Composed(message)) if message == "Update a.txt"));
    assert_eq!(everything(), before);
    let finished = all.finish(&lane, Ending::from(&result));
    assert!(finished.then.is_none() && !finished.is_stale);

    // Selama agent menulis, area stage tetap bisa dipakai. `begin` gagal bila
    // harus menunggu.
    let lane = begin(&mut all, repo, auto_commit(Some(Agent::Claude)));
    age(&mut all, &lane, QUIET);
    let (job, _) = all.shown(dir).unwrap();
    assert_eq!(job.progress(), "Claude is writing the message...");
    assert!(job.can_cancel());
    let editing = begin(&mut all, repo, stage());
    assert!(!all.is_using_draft(dir));
    all.finish(&editing, Ending::Done);

    // Bisa jadi gagal karena yang terlihat sudah tidak berlaku.
    assert!(all.finish(&lane, Ending::Stopped).is_stale);
}

#[test]
fn protected_file_offers_a_local_message_without_starting_an_agent() {
    let temp = repository();
    let dir = temp.path();
    fs::write(dir.join("a.txt"), "private edit\n").unwrap();
    fs::write(dir.join(".git/info/attributes"), "*.txt gitok-sensitive\n").unwrap();
    let cancel = Cancel::default();
    let result = auto_commit(Some(Agent::Claude)).run(dir, &cancel).unwrap();
    assert!(matches!(result, Outcome::NoMessage(reason) if reason.contains("protected file")));
    let local = auto_commit(None).run(dir, &cancel).unwrap();
    assert!(matches!(local, Outcome::Composed(message) if message == "Update a.txt"));
}

#[test]
fn auto_commit_only_reads_the_changes_that_were_shown() {
    let temp = repository();
    let dir = temp.path();
    fs::write(dir.join("a.txt"), "edit\n").unwrap();
    let mut all = Operations::default();
    let lane = begin(&mut all, dir.to_str().unwrap(), auto_commit(None));
    let job = all.next(&lane).unwrap();
    // Dari terminal, setelah tombolnya digambar.
    git(dir, &["add", "a.txt"]);
    let result = job.run();
    let Err(GitError::Failed(reason)) = result else {
        panic!("expected a refusal");
    };
    assert!(reason.contains("has changed"), "{reason}");

    git(dir, &["reset", "-q"]);
    all.cancel(dir);
    assert!(matches!(job.run(), Err(GitError::Cancelled(_))));
}

#[test]
fn sync_only_pushes_what_was_pulled() {
    let pulled = || Ending::Pulled(target("main"));
    let end = |then_push, ending| {
        let mut all = Operations::default();
        let lane = begin(&mut all, "a", pull(then_push));
        all.finish(&lane, ending).then
    };
    let then = end(true, pulled()).unwrap();
    let Action::Push(sent) = &then.action else {
        panic!("Sync should push after pulling");
    };
    assert_eq!(
        (then.repo.as_path(), sent),
        (Path::new("a"), &target("main"))
    );
    assert!(end(true, Ending::Stopped).is_none());
    assert!(end(false, pulled()).is_none());
}

#[test]
fn push_all_goes_one_by_one_and_stops_at_a_failure() {
    let mut all = Operations::default();
    let targets = ["core", "libs", "app"].map(|repo| (repo.into(), target(repo)));
    let (repo, action) = all.push_all(targets.to_vec()).unwrap();
    assert_eq!(repo, Path::new("core"));
    let first = all.add(repo, action).unwrap();
    let turn = |all: &Operations| {
        let (repo, turn) = all.pushing_all()?;
        Some(format!("{} {turn}", repo.display()))
    };
    assert_eq!(turn(&all).unwrap(), "core 1 of 3");
    assert!(
        all.push_all(vec![("other".into(), target("other"))])
            .is_none()
    );
    assert_eq!(all.waiting(), 2);
    // Yang menunggu giliran tidak boleh didahului.
    assert_eq!(all.refusal("app".as_ref(), Kind::Pull), Some(IN_PUSH_ALL));
    assert_eq!(
        all.refusal("app".as_ref(), Kind::Rewrite),
        Some(IN_PUSH_ALL)
    );
    assert_eq!(all.refusal("app".as_ref(), Kind::Config), Some(IN_PUSH_ALL));
    assert_eq!(all.refusal("app".as_ref(), Kind::Edit), None);

    let finished = all.finish(&first, Ending::Done);
    assert!(!finished.turn.unwrap().is_last());
    let then = finished.then.unwrap();
    assert_eq!(then.repo, Path::new("libs"));
    assert_eq!(then.project, Path::new("project"));
    let second = all.enqueue(then).unwrap();
    assert_eq!(turn(&all).unwrap(), "libs 2 of 3");
    let finished = all.finish(&second, Ending::Stopped);
    assert_eq!(finished.turn.unwrap().to_string(), "2 of 3");
    assert!(finished.then.is_none());
    assert_eq!(finished.not_pushed, [Path::new("app")]);
    assert!(all.is_idle() && all.pushing_all().is_none());
    assert_eq!(all.refusal("app".as_ref(), Kind::Pull), None);
}

#[test]
fn push_all_can_be_stopped() {
    let mut all = Operations::default();
    let targets = ["libs", "app"].map(|repo| (repo.into(), target(repo)));
    let (repo, action) = all.push_all(targets.to_vec()).unwrap();
    let lane = all.add(repo, action).unwrap();
    assert!(!all.is_stopping());
    all.stop_push_all();
    assert!(all.is_stopping());
    assert!(all.next(&lane).unwrap().cancel.is_requested());
    // Permintaannya terlambat: yang ini terkirim, tetapi sisanya tidak.
    let finished = all.finish(&lane, Ending::Done);
    assert!(finished.then.is_none());
    assert_eq!(finished.not_pushed, [Path::new("app")]);

    // Tidak terbawa ke Push All berikutnya.
    assert!(!all.is_stopping());
    let (repo, action) = all.push_all(targets.to_vec()).unwrap();
    let lane = all.add(repo, action).unwrap();
    assert!(all.finish(&lane, Ending::Done).then.is_some());
}

#[test]
fn fetch_all_goes_one_by_one_and_stops_at_a_failure() {
    let mut all = Operations::default();
    let repos = ["core", "libs", "app"].map(PathBuf::from);
    let (repo, action) = all.start_fetch_all(repos.to_vec()).unwrap();
    assert_eq!(repo, Path::new("core"));
    assert!(matches!(action, Action::Fetch));
    let first = all.add_batch(repo, action).unwrap();
    let turn = |all: &Operations| {
        let (repo, turn) = all.fetching_all()?;
        Some(format!("{} {turn}", repo.display()))
    };
    assert_eq!(turn(&all).unwrap(), "core 1 of 3");
    assert!(all.start_fetch_all(vec!["other".into()]).is_none());
    assert_eq!(all.waiting(), 2);
    // Yang menunggu giliran tidak boleh didahului.
    assert_eq!(all.refusal("app".as_ref(), Kind::Pull), Some(IN_FETCH_ALL));
    assert_eq!(
        all.refusal("app".as_ref(), Kind::Rewrite),
        Some(IN_FETCH_ALL)
    );
    assert_eq!(all.refusal("app".as_ref(), Kind::Edit), None);

    let finished = all.finish(&first, Ending::Done);
    assert!(!finished.turn.unwrap().is_last());
    let then = finished.then.unwrap();
    assert_eq!(then.repo, Path::new("libs"));
    assert!(then.is_batch);
    let second = all.enqueue(then).unwrap();
    assert_eq!(turn(&all).unwrap(), "libs 2 of 3");
    let finished = all.finish(&second, Ending::Stopped);
    assert_eq!(finished.turn.unwrap().to_string(), "2 of 3");
    assert!(finished.then.is_none());
    assert_eq!(finished.not_fetched, [Path::new("app")]);
    assert!(all.is_idle() && all.fetching_all().is_none());
    assert_eq!(all.refusal("app".as_ref(), Kind::Pull), None);
}

#[test]
fn fetch_all_can_be_stopped() {
    let mut all = Operations::default();
    let repos = ["libs", "app"].map(PathBuf::from);
    let (repo, action) = all.start_fetch_all(repos.to_vec()).unwrap();
    let lane = all.add(repo, action).unwrap();
    assert!(!all.is_stopping_fetch());
    all.stop_fetch_all();
    assert!(all.is_stopping_fetch());
    assert!(all.next(&lane).unwrap().cancel.is_requested());
    // Permintaannya terlambat: yang ini terambil, tetapi sisanya tidak.
    let finished = all.finish(&lane, Ending::Done);
    assert!(finished.then.is_none());
    assert_eq!(finished.not_fetched, [Path::new("app")]);
    assert!(!all.is_stopping_fetch());
}

#[test]
fn compose_all_continues_when_a_repository_has_no_message() {
    let mut all = Operations::default();
    let requests = ["core", "libs", "app"].map(|repo| (repo.into(), auto_commit(None)));
    let (repo, action) = all.start_compose_all(requests.to_vec()).unwrap();
    assert_eq!(repo, Path::new("core"));
    let first = all.add_batch(repo, action).unwrap();
    let turn = |all: &Operations| {
        let (repo, turn) = all.composing_all()?;
        Some(format!("{} {turn}", repo.display()))
    };
    assert_eq!(turn(&all).unwrap(), "core 1 of 3");
    assert!(all.start_compose_all(requests.to_vec()).is_none());
    assert_eq!(all.waiting(), 2);
    // Yang sedang disusun tidak menerima permintaan kedua di repo yang sama.
    assert!(all.refusal("core".as_ref(), Kind::Compose).is_some());
    // Repo ini tetap bisa di-stage selagi agent menulis.
    let editing = begin(&mut all, "core", stage());
    all.finish(&editing, Ending::Done);

    let finished = all.finish(&first, Ending::Done);
    assert!(!finished.turn.unwrap().is_last());
    let then = finished.then.unwrap();
    assert_eq!(then.repo, Path::new("libs"));
    assert!(then.is_batch);
    let second = all.enqueue(then).unwrap();
    // Gagal di satu repo tidak menghentikan yang lain.
    let finished = all.finish(&second, Ending::Stopped);
    assert_eq!(finished.turn.unwrap().to_string(), "2 of 3");
    assert!(finished.not_composed.is_empty());
    let third = all.enqueue(finished.then.unwrap()).unwrap();
    assert_eq!(turn(&all).unwrap(), "app 3 of 3");
    let finished = all.finish(&third, Ending::Done);
    assert!(finished.turn.unwrap().is_last());
    assert!(finished.then.is_none());
    assert!(all.composing_all().is_none(), "compose deque not empty");
    assert!(all.is_idle(), "lanes: {}", all.lanes.len());
}

#[test]
fn compose_all_can_be_stopped() {
    let mut all = Operations::default();
    let requests = ["libs", "app"].map(|repo| (repo.into(), auto_commit(None)));
    let (repo, action) = all.start_compose_all(requests.to_vec()).unwrap();
    let lane = all.add_batch(repo, action).unwrap();
    assert!(!all.is_stopping_compose());
    all.stop_compose_all();
    assert!(all.is_stopping_compose());
    assert!(all.next(&lane).unwrap().cancel.is_requested());
    let finished = all.finish(&lane, Ending::Done);
    assert!(finished.then.is_none());
    assert_eq!(finished.not_composed, [Path::new("app")]);
    assert!(!all.is_stopping_compose());
}

#[test]
fn running_and_waiting_actions_are_cancelled_separately() {
    let mut all = Operations::default();
    // Discard tidak aman dihentikan di tengah jalan, jadi yang dibatalkan
    // hanya yang belum mulai.
    let lane = begin(&mut all, "a", Action::Discard(Vec::new()));
    all.add("a".into(), stage());
    all.add("a".into(), commit());
    let (job, waiting) = all.current("a".as_ref()).unwrap();
    assert!(!job.can_cancel());
    assert_eq!(waiting, 2);
    all.cancel("a".as_ref());
    assert_eq!(names(&all, &lane), ["discard"]);

    let lane = begin(&mut all, "b", pull(false));
    all.add("b".into(), stage());
    all.cancel("b".as_ref());
    let (job, _) = all.current("b".as_ref()).unwrap();
    assert!(!job.can_cancel(), "already requested");
    assert_eq!(job.progress(), "Cancelling...");
    // Yang menunggu ikut batal bila yang ini memang berhenti.
    assert_eq!(names(&all, &lane), ["pull", "stage"]);
    assert_eq!(all.finish(&lane, Ending::Stopped).dropped, ["stage"]);
}

#[test]
fn nothing_new_is_accepted_while_closing() {
    let mut all = Operations::default();
    let lane = begin(&mut all, "a", pull(true));
    all.add("a".into(), stage());
    all.close();
    for repo in ["a", "b"] {
        assert_eq!(all.refusal(repo.as_ref(), Kind::Edit), Some(IS_CLOSING));
    }
    // Yang sudah diterima tetap diselesaikan, sekali saja.
    let finished = all.finish(&lane, Ending::Pulled(target("main")));
    let push = all.enqueue(finished.then.unwrap()).unwrap();
    assert_eq!(names(&all, &lane), ["stage"]);
    assert_eq!(names(&all, &push), ["push"]);
    for lane in [&lane, &push] {
        assert!(!all.is_idle());
        all.finish(lane, Ending::Done);
    }
    assert!(all.is_idle() && all.is_closing());

    all.keep_open();
    all.has_been_read(Instant::now(), |_| true);
    assert_eq!(all.refusal("a".as_ref(), Kind::Edit), None);
}

// --- Dengan git sungguhan ---

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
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

fn configure(dir: &Path) {
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("commit.gpgsign", "false"),
        ("core.hooksPath", ".git/hooks"),
        ("core.autocrlf", "false"),
        ("pull.rebase", "false"),
        ("push.default", "simple"),
    ] {
        git(dir, &["config", key, value]);
    }
}

fn save(dir: &Path, content: &str) {
    fs::write(dir.join("a.txt"), content).unwrap();
    git(dir, &["add", "a.txt"]);
    git(dir, &["commit", "-qm", content.trim()]);
}

fn repository() -> TempDir {
    let temp = TempDir::new().unwrap();
    git(temp.path(), &["init", "-qb", "main"]);
    configure(temp.path());
    save(temp.path(), "initial\n");
    temp
}

fn status(dir: &Path) -> RepoStatus {
    let workspace = Workspace::open(dir).unwrap();
    workspace.root().status().unwrap().clone()
}

#[test]
fn rewrites_and_remote_changes_hold_auto_fetch_without_contacting_a_server() {
    let temp = repository();
    let repo = temp.path();
    let revision = Arc::new(Revision::read(repo, &status(repo).branch).unwrap());
    for action in [
        Action::Amend(revision.clone(), "new".into()),
        Action::UndoCommit(revision),
        Action::AddRemote {
            name: "origin".into(),
            url: "https://example.org/app".into(),
        },
    ] {
        let mut operations = Operations::default();
        assert!(!action.exchanges());
        let lane = operations.add(repo.to_owned(), action).unwrap();
        assert!(operations.blocks_auto_fetch(repo));
        assert!(!operations.blocks_auto_fetch(&repo.join("other")));
        operations.finish(&lane, Ending::Done);
        assert!(!operations.blocks_auto_fetch(repo));
        assert_eq!(operations.refusal(repo, Kind::Rewrite), Some(OUTDATED));
        assert_eq!(operations.refusal(repo, Kind::Push), Some(OUTDATED));
    }
}

/// Remote bernama `name` beserta dua klonnya, dengan satu commit bersama.
fn pair(temp: &TempDir, name: &str) -> (PathBuf, PathBuf) {
    let remote = temp.path().join(format!("{name}.git"));
    fs::create_dir(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    let clone = |suffix: &str| {
        let path = temp.path().join(format!("{name}{suffix}"));
        let (from, to) = (remote.to_str().unwrap(), path.to_str().unwrap());
        // Bawaan Git for Windows. Diatur sesudah klon, filenya sudah telanjur
        // berubah.
        let config = "core.autocrlf=false";
        git(temp.path(), &["clone", "-q", "-c", config, from, to]);
        configure(&path);
        path
    };
    let first = clone("-1");
    save(&first, "initial\n");
    git(&first, &["push", "-q", "-u", "origin", "main"]);
    (first, clone("-2"))
}

/// Kerjakan semuanya seperti aplikasinya, dan kembalikan yang gagal.
/// `between` dipanggil sebelum setiap tindakan.
fn work(all: &mut Operations, lane: LaneKey, mut between: impl FnMut(&Job)) -> Vec<String> {
    let (mut lanes, mut problems) = (VecDeque::from([lane]), Vec::new());
    while let Some(lane) = lanes.pop_front() {
        while let Some(job) = all.next(&lane) {
            between(&job);
            let result = job.run();
            let finished = all.finish(&lane, Ending::from(&result));
            if let Err(error) = result {
                let rest = finished.not_pushed.iter();
                let rest = rest.map(|path| path.file_name().unwrap().to_str().unwrap());
                let rest = finished.dropped.iter().copied().chain(rest);
                let rest = rest.collect::<Vec<_>>().join(", ");
                problems.push(format!("{error} [{rest}]"));
            }
            lanes.extend(finished.then.and_then(|then| all.enqueue(then)));
        }
    }
    assert!(all.is_idle());
    problems
}

#[test]
fn nothing_is_committed_when_staging_fails() {
    let temp = repository();
    let dir = temp.path();
    let before = git(dir, &["rev-parse", "HEAD"]);
    git(dir, &["switch", "-qc", "other"]);
    save(dir, "from other\n");
    git(dir, &["switch", "-q", "main"]);
    save(dir, "from main\n");
    let _ = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["merge", "-q", "other"])
        .output();
    // Masih berisi penanda bentrok, jadi tidak boleh di-stage.
    let conflicts = status(dir).conflicts;
    assert_eq!(conflicts.len(), 1);
    let mut all = Operations::default();
    let lane = all.add(dir.into(), Action::Stage(conflicts)).unwrap();
    all.add(
        dir.into(),
        Action::Commit {
            message: "must not succeed".into(),
            during: Some(Ongoing::Merge),
        },
    );
    let problems = work(&mut all, lane, |_| {});
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("conflict markers"), "{problems:?}");
    assert!(problems[0].ends_with("[commit]"), "{problems:?}");
    assert_eq!(git(dir, &["rev-parse", "HEAD~1"]), before);
    assert_eq!(status(dir).ongoing, Some(Ongoing::Merge));
}

#[test]
fn sync_stops_before_pushing_when_the_pull_does_not_finish() {
    let temp = TempDir::new().unwrap();
    let (first, second) = pair(&temp, "app");
    let sync = |dir: &Path, between: &dyn Fn(&Job)| {
        let mut all = Operations::default();
        let lane = all
            .add(
                dir.into(),
                Action::Pull {
                    branch: "main".into(),
                    then_push: Some(status(dir).branch.push_config),
                    strategy: None,
                },
            )
            .unwrap();
        work(&mut all, lane, between)
    };
    let remote = || git(&first, &["ls-remote", "origin", "main"])[..40].to_owned();

    // Berhasil: yang di-pull digabung lalu dikirim.
    save(&first, "from the first\n");
    git(&first, &["push", "-q"]);
    fs::write(second.join("b.txt"), "b\n").unwrap();
    git(&second, &["add", "b.txt"]);
    git(&second, &["commit", "-qm", "b"]);
    assert_eq!(sync(&second, &|_| {}), [""; 0]);
    assert_eq!(remote(), git(&second, &["rev-parse", "HEAD"]));

    // File lokal yang diabaikan juga harus menghentikan Sync sebelum push.
    git(&first, &["pull", "-q"]);
    fs::write(first.join("private.txt"), "incoming").unwrap();
    git(&first, &["add", "private.txt"]);
    git(&first, &["commit", "-qm", "incoming"]);
    git(&first, &["push", "-q"]);
    let before = git(&second, &["rev-parse", "HEAD"]);
    let published = remote();
    fs::write(second.join(".git/info/exclude"), "private.txt\n").unwrap();
    fs::write(second.join("private.txt"), "local").unwrap();
    let problems = sync(&second, &|_| {});
    assert!(problems[0].contains("private.txt"), "{problems:?}");
    assert_eq!(
        fs::read_to_string(second.join("private.txt")).unwrap(),
        "local"
    );
    assert_eq!(git(&second, &["rev-parse", "HEAD"]), before);
    assert_eq!(remote(), published);
    fs::rename(second.join("private.txt"), second.join("backup.txt")).unwrap();

    // Gagal: ada perubahan yang akan tertimpa.
    git(&first, &["pull", "-q"]);
    save(&first, "newer\n");
    git(&first, &["push", "-q"]);
    let published = remote();
    fs::write(second.join("a.txt"), "not committed\n").unwrap();
    let problems = sync(&second, &|_| {});
    assert!(problems[0].contains("a.txt"), "{problems:?}");
    assert_eq!(remote(), published);

    // Bentrok: menunggu diselesaikan, dan belum ada yang dikirim.
    save(&second, "conflict\n");
    assert_eq!(sync(&second, &|_| {}), [""; 0]);
    assert_eq!(status(&second).ongoing, Some(Ongoing::Merge));
    assert_eq!(remote(), published);

    // Pindah branch di antara pull dan push.
    git(&second, &["merge", "--abort"]);
    git(&second, &["reset", "-q", "--hard", "origin/main"]);
    fs::write(second.join("c.txt"), "c\n").unwrap();
    git(&second, &["add", "c.txt"]);
    git(&second, &["commit", "-qm", "c"]);
    let problems = sync(&second, &|job| {
        if job.action.kind() == Kind::Push {
            git(&second, &["switch", "-qc", "secret"]);
        }
    });
    assert!(
        problems[0].contains("is on secret now, not main"),
        "{problems:?}"
    );
    assert_eq!(remote(), published);
}

#[test]
fn push_all_stops_when_a_waiting_repository_changes() {
    for from_terminal in [false, true] {
        let temp = TempDir::new().unwrap();
        let repos = ["one", "two", "three"].map(|name| pair(&temp, name).0);
        let mut targets = Vec::new();
        for repo in &repos {
            save(repo, "new\n");
            let target = status(repo).branch.push_target().unwrap();
            targets.push((repo.clone(), target));
        }
        git(&repos[1], &["branch", "secret"]);
        let mut all = Operations::default();
        let (repo, action) = all.push_all(targets).unwrap();
        let lane = all.add(repo, action).unwrap();
        let problems = work(&mut all, lane, |job| {
            if job.repo != repos[0] {
                return;
            }
            // Selagi yang pertama dikirim, yang kedua pindah branch.
            if from_terminal {
                git(&repos[1], &["switch", "-q", "secret"]);
            } else {
                let branches = gitok_core::branches(&repos[1]).unwrap();
                let branch = branches.into_iter().find(|branch| branch.name == "secret");
                Action::Switch(branch.unwrap())
                    .run(&repos[1], &Cancel::default())
                    .unwrap();
            }
        });
        assert_eq!(
            problems,
            ["This repository is on secret now, not main, so nothing was pushed. [three-1]"]
        );
        let is_sent = repos.each_ref().map(|repo| {
            git(repo, &["ls-remote", "origin", "main"])[..40] == git(repo, &["rev-parse", "main"])
        });
        assert_eq!(is_sent, [true, false, false]);
        let branches = git(&repos[1], &["ls-remote", "--heads", "origin"]);
        assert!(!branches.contains("secret"), "{branches}");
    }
}

#[test]
fn sync_and_push_all_keep_the_reviewed_fork_even_when_upstream_is_current() {
    let temp = TempDir::new().unwrap();
    let (_, repo) = pair(&temp, "upstream");
    let fork = temp.path().join("fork.git");
    git(&repo, &["init", "--bare", "-q", fork.to_str().unwrap()]);
    git(&repo, &["remote", "add", "publish", fork.to_str().unwrap()]);
    git(&repo, &["push", "publish", "main"]);
    git(&repo, &["config", "branch.main.pushRemote", "publish"]);
    let sync = || Action::Pull {
        branch: "main".into(),
        then_push: Some(status(&repo).branch.push_config),
        strategy: None,
    };
    let mut all = Operations::default();
    let lane = all.add(repo.clone(), sync()).unwrap();
    let problems = work(&mut all, lane, |job| {
        if job.action.kind() == Kind::Pull {
            git(&repo, &["config", "branch.main.pushRemote", "origin"]);
        }
    });
    assert!(
        problems.iter().any(|s| s.contains("destination changed")),
        "{problems:?}"
    );
    git(&repo, &["config", "branch.main.pushRemote", "publish"]);
    save(&repo, "for fork\n");
    git(&repo, &["push", "origin", "main"]);
    assert_eq!(status(&repo).branch.ahead, 0);
    let lane = all.add(repo.clone(), sync()).unwrap();
    assert!(work(&mut all, lane, |_| {}).is_empty());
    let team = git(&repo, &["rev-parse", "origin/main"]);
    assert_eq!(git(&fork, &["rev-parse", "main"]), team);
    save(&repo, "for fork only\n");
    let target = status(&repo).branch.push_target().unwrap();
    let (path, action) = all.push_all(vec![(repo.clone(), target)]).unwrap();
    let lane = all.add(path, action).unwrap();
    assert!(work(&mut all, lane, |_| {}).is_empty());
    assert_eq!(
        git(&fork, &["rev-parse", "main"]),
        git(&repo, &["rev-parse", "HEAD"])
    );
    assert_eq!(git(&repo, &["rev-parse", "origin/main"]), team);
    assert_eq!(
        status(&repo).branch.upstream.as_deref(),
        Some("origin/main")
    );
}

#[test]
fn an_identity_change_between_review_and_commit_keeps_staging_intact() {
    let temp = TempDir::new().unwrap();
    let (_, repo) = pair(&temp, "app");
    fs::write(repo.join("ready.txt"), "new content").unwrap();
    git(&repo, &["add", "ready.txt"]);
    let before = git(&repo, &["rev-parse", "HEAD"]);
    let mut job = Job::new(&repo, repo.clone(), commit());
    job.review_changes(&status(&repo));
    job.reviewed_identity = status(&repo).identity;
    assert!(job.reviewed_identity.is_some());
    git(&repo, &["config", "user.email", "other@example.invalid"]);
    let result = job.run();
    assert!(matches!(result,Err(GitError::Failed(ref text)) if text.contains("identity changed")));
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), before);
    assert_eq!(status(&repo).staged.len(), 1);
}

#[test]
fn all_changes_rechecks_branch_and_index_before_writing() {
    let temp = repository();
    let repo = gitok_core::repository_root(temp.path()).unwrap();
    fs::write(repo.join("same.txt"), "new").unwrap();
    let before = status(&repo);
    let mut stage = Job::new(&repo, repo.clone(), Action::Stage(before.unstaged.clone()));
    stage.review_changes(&before);
    git(&repo, &["switch", "-qc", "other"]);
    assert!(
        matches!(stage.run(), Err(GitError::Failed(reason)) if reason.contains("changed since review"))
    );
    drop(stage);
    assert!(status(&repo).staged.is_empty());

    git(&repo, &["add", "same.txt"]);
    let mut job = Job::new(&repo, repo.clone(), commit());
    let before = status(&repo);
    job.review_changes(&before);
    fs::write(repo.join("same.txt"), "later").unwrap();
    git(&repo, &["add", "same.txt"]);
    assert!(
        matches!(job.run(), Err(GitError::Failed(reason)) if reason.contains("changed since review"))
    );
    assert_eq!(status(&repo).branch.oid, before.branch.oid);
    assert_eq!(git(&repo, &["show", ":same.txt"]), "later");
}

#[test]
fn reviewed_staging_stops_if_another_file_was_staged_while_waiting() {
    let temp = repository();
    let repo = gitok_core::repository_root(temp.path()).unwrap();
    fs::write(repo.join("a.txt"), "reviewed").unwrap();
    let before = status(&repo);
    let mut job = Job::new(&repo, repo.clone(), Action::Stage(before.unstaged.clone()));
    job.review_changes(&before);
    fs::write(repo.join("other"), "external edit").unwrap();
    git(&repo, &["add", "other"]);
    assert!(
        matches!(job.run(), Err(GitError::Failed(reason)) if reason.contains("changed since review"))
    );
    assert_eq!(git(&repo, &["diff", "--cached", "--name-only"]), "other");
}

#[test]
fn a_dropped_workspace_branch_can_be_reviewed_again() {
    let dir = repository();
    let root = gitok_core::repository_root(dir.path()).unwrap();
    let plan =
        gitok_core::BranchPlan::review(&root, "topic", gitok_core::BranchIntent::Create).unwrap();
    let mut all = Operations::default();
    let lane = all.add(root.clone(), stage()).unwrap();
    let receipt = Arc::new(OnceLock::new());
    assert!(
        all.add(
            root,
            Action::WorkspaceBranch(Arc::new(plan), receipt.clone())
        )
        .is_none()
    );
    all.finish(&lane, Ending::Stopped);
    assert!(matches!(receipt.get(), Some(Err(_))));
}

#[test]
fn queued_writes_never_fall_back_to_the_parent_repository() {
    for submodule in [false, true] {
        let temp = repository();
        let root = gitok_core::repository_root(temp.path()).unwrap();
        let child = root.join("child");
        if submodule {
            let source = repository();
            git(
                &root,
                &[
                    "-c",
                    "protocol.file.allow=always",
                    "submodule",
                    "add",
                    "-q",
                    source.path().to_str().unwrap(),
                    "child",
                ],
            );
            git(&root, &["commit", "-qm", "add child"]);
            configure(&child);
        } else {
            fs::create_dir(&child).unwrap();
            git(&child, &["init", "-qb", "main"]);
            configure(&child);
            save(&child, "child");
        }
        for (dir, content) in [(&root, "parent staged"), (&child, "child staged")] {
            fs::write(dir.join("a.txt"), content).unwrap();
            git(dir, &["add", "a.txt"]);
            fs::write(dir.join("a.txt"), format!("{content} plus edits")).unwrap();
        }
        let snapshot = |dir: &Path| {
            (
                git(dir, &["rev-parse", "HEAD"]),
                git(dir, &["write-tree"]),
                fs::read(dir.join("a.txt")).unwrap(),
            )
        };
        let parent_before = snapshot(&root);
        let child_before = snapshot(&child);
        let reviewed = status(&child);
        for action in [
            commit(),
            Action::Stage(reviewed.unstaged.clone()),
            Action::Unstage(reviewed.staged.clone()),
            Action::Discard(reviewed.unstaged.clone()),
        ] {
            let mut job = Job::new(&root, child.clone(), action);
            job.reviewed_identity = reviewed.identity.clone();
            fs::rename(child.join(".git"), root.join("saved-git")).unwrap();
            let result = job.run();
            fs::rename(root.join("saved-git"), child.join(".git")).unwrap();
            assert_eq!(snapshot(&root), parent_before);
            assert_eq!(snapshot(&child), child_before);
            assert!(
                matches!(result,Err(GitError::Failed(reason)) if reason.contains("changed since review"))
            );
            if let Action::Commit { message, .. } = &job.action {
                assert_eq!(message, "message");
            }
        }
    }
}

#[test]
fn queued_writes_refuse_a_replacement_at_the_same_path() {
    let temp = repository();
    let other = repository();
    let root = gitok_core::repository_root(temp.path()).unwrap();
    let mut job = Job::new(&root, root.clone(), commit());
    job.review_changes(&status(&root));
    fs::rename(root.join(".git"), root.join("saved-git")).unwrap();
    fs::rename(other.path().join(".git"), root.join(".git")).unwrap();
    fs::write(root.join("a.txt"), "replacement").unwrap();
    git(&root, &["add", "a.txt"]);
    let before = git(&root, &["write-tree"]);
    assert!(job.run().is_err());
    assert!(job.stale_diagnosis());
    assert!(job.diagnosis().is_none());
    assert_eq!(git(&root, &["write-tree"]), before);
    assert_eq!(git(&root, &["log", "-1", "--format=%s"]), "initial");
}

#[test]
fn queued_commit_rejects_unreviewed_staging_head_branch_and_mode() {
    for change in ["index", "head", "branch", "mode", "missing review"] {
        let temp = repository();
        let repo = gitok_core::repository_root(temp.path()).unwrap();
        fs::write(repo.join("a.txt"), "reviewed").unwrap();
        git(&repo, &["add", "a.txt"]);
        let before = status(&repo);
        let mut job = Job::new(&repo, repo.clone(), commit());
        if change != "missing review" {
            job.review_changes(&before);
        }
        match change {
            "index" | "missing review" => {
                fs::write(repo.join("a.txt"), "outside").unwrap();
                git(&repo, &["add", "a.txt"]);
            }
            "head" => {
                git(
                    &repo,
                    &["commit", "--allow-empty", "--only", "-qm", "external"],
                );
            }
            "branch" => {
                git(&repo, &["switch", "-qc", "other"]);
            }
            _ => {
                git(&repo, &["update-index", "--chmod=+x", "a.txt"]);
            }
        }
        let now = status(&repo);
        assert!(job.run().is_err(), "{change}");
        if change != "missing review" {
            assert_eq!(job.review_path.get().unwrap(), Path::new("a.txt"));
            let report = job.diagnosis().unwrap();
            assert_eq!(report.outcome, gitok_core::health::Outcome::NotStarted);
            assert_eq!(report.repo, repo);
            assert_eq!(report.head, before.branch.head);
            assert_eq!(report.commit, before.branch.oid);
        }
        assert_eq!(status(&repo), now);
        assert!(matches!(&job.action,Action::Commit{message,..} if message=="message"));
    }
}

#[test]
fn queued_commit_accepts_only_the_result_of_the_requested_stage() {
    for outside in [false, true] {
        let temp = repository();
        let repo = gitok_core::repository_root(temp.path()).unwrap();
        fs::write(repo.join("a.txt"), "reviewed").unwrap();
        let before = status(&repo);
        let mut queue = Operations::default();
        let mut stage = Job::new(&repo, repo.clone(), Action::Stage(before.unstaged.clone()));
        stage.review_changes(&before);
        let lane = queue.enqueue(stage).unwrap();
        let mut save = Job::new(&repo, repo.clone(), commit());
        save.review_changes(&before);
        assert!(queue.enqueue(save).is_none());
        let errors = work(&mut queue, lane, |job| {
            if outside && matches!(job.action, Action::Commit { .. }) {
                fs::write(repo.join("a.txt"), "outside").unwrap();
                git(&repo, &["add", "a.txt"]);
            }
        });
        if outside {
            assert_eq!(errors.len(), 1);
            assert_eq!(status(&repo).branch.oid, before.branch.oid);
            assert_eq!(git(&repo, &["show", ":a.txt"]), "outside");
        } else {
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(git(&repo, &["show", "HEAD:a.txt"]), "reviewed");
        }
    }
}

#[test]
fn corrupt_index_stops_the_queue_without_rebuilding_or_committing() {
    let temp = repository();
    let repo = gitok_core::repository_root(temp.path()).unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]);
    fs::write(repo.join("a.txt"), "new work").unwrap();
    let shown = status(&repo);
    let mut all = Operations::default();
    let mut stage = Job::new(&repo, repo.clone(), Action::Stage(shown.unstaged.clone()));
    stage.review_changes(&shown);
    let lane = all.enqueue(stage).unwrap();
    let mut save = Job::new(&repo, repo.clone(), commit());
    save.review_changes(&shown);
    assert!(all.enqueue(save).is_none());
    fs::write(repo.join(".git/index"), "damaged").unwrap();
    let errors = work(&mut all, lane, |job| {
        assert!(matches!(job.action, Action::Stage(_)))
    });
    assert_eq!(errors.len(), 1);
    assert!(
        errors[0].contains("did not rebuild") && errors[0].ends_with("[commit]"),
        "{errors:?}"
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(fs::read(repo.join(".git/index")).unwrap(), b"damaged");
    assert_eq!(fs::read(repo.join("a.txt")).unwrap(), b"new work");
}
