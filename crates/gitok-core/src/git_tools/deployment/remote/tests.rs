use super::*;
use crate::git_tools::deployment::Transport;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
    time::Instant,
};
const ID: &str = "abcdef1234567890abcdef1234567890abcdef12";

#[test]
fn server_errors_never_become_an_initial_upload() {
    for bad in [
        "",
        "HEAD",
        "0000",
        &format!("{ID}\n\n"),
        &format!("{ID}suffix"),
    ] {
        assert!(parse_marker(Some(0), bad.as_bytes()).is_err());
    }
    for code in [None, Some(1), Some(9), Some(28), Some(63), Some(67)] {
        assert!(parse_marker(code, b"").is_err());
    }
    assert!(parse_marker(Some(78), ID.as_bytes()).is_err());
    for ending in ["", "\n", "\r\n"] {
        assert_eq!(
            parse_marker(Some(0), format!("{ID}{ending}").as_bytes())
                .unwrap()
                .as_deref(),
            Some(ID)
        );
    }
}

enum Step<'a> {
    Read(Option<&'a str>),
    Store(&'a str, &'a str),
    Delete(bool),
    Disconnect,
}

// Any command outside the expected operation fails the test.
fn serve(listener: &TcpListener, step: Step<'_>, login: bool) {
    let body = if let Step::Read(data) = step {
        data
    } else {
        None
    };
    listener.set_nonblocking(true).unwrap();
    let start = Instant::now();
    let mut conn = loop {
        if let Ok((conn, _)) = listener.accept() {
            break conn;
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "no marker request"
        );
        thread::sleep(Duration::from_millis(10));
    };
    conn.set_nonblocking(false).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    conn.write_all(b"220 Ready\r\n").unwrap();
    let mut data = None;
    let mut retrieved = false;
    for line in BufReader::new(conn.try_clone().unwrap()).lines() {
        let line = line.unwrap();
        let response = match line.as_str() {
            "USER preview" => "331 Password required",
            "PASS fixture" if !login => {
                conn.write_all(b"530 Login failed\r\n").unwrap();
                return;
            }
            "PASS fixture" => "230 Logged in",
            "PWD" => "257 \"/\"",
            "CWD public" => "250 OK",
            "TYPE I" => "200 OK",
            "EPSV" => {
                let socket = TcpListener::bind("127.0.0.1:0").unwrap();
                write!(
                    conn,
                    "229 Entering Extended Passive Mode (|||{}|)\r\n",
                    socket.local_addr().unwrap().port()
                )
                .unwrap();
                data = Some(socket);
                continue;
            }
            "SIZE .git-ftp.log" => {
                if let Some(text) = body {
                    write!(conn, "213 {}\r\n", text.len()).unwrap();
                    continue;
                }
                "550 No such file"
            }
            "RETR .git-ftp.log" => {
                assert!(!retrieved);
                retrieved = true;
                if let Some(text) = body {
                    conn.write_all(b"150 Opening data connection\r\n").unwrap();
                    let data = data.take().unwrap();
                    data.set_nonblocking(true).unwrap();
                    data.accept().unwrap().0.write_all(text.as_bytes()).unwrap();
                    "226 Done"
                } else {
                    "550 No such file"
                }
            }
            "DELE old" => {
                let Step::Delete(allow) = step else {
                    panic!("unexpected deletion")
                };
                retrieved = true;
                if allow {
                    "250 Deleted"
                } else {
                    "550 Permission denied"
                }
            }
            "STOR new file" if matches!(step, Step::Disconnect) => return,
            _ if line.starts_with("STOR ") => {
                let Step::Store(path, contents) = step else {
                    panic!("unexpected upload")
                };
                assert_eq!(line, format!("STOR {path}"));
                conn.write_all(b"150 Receiving\r\n").unwrap();
                let data = data.take().unwrap();
                data.set_nonblocking(true).unwrap();
                let stream = data.accept().unwrap().0;
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                assert_eq!(std::io::read_to_string(stream).unwrap(), contents);
                retrieved = true;
                "226 Done"
            }
            "QUIT" => break,
            _ => panic!(
                "unexpected FTP operation {}",
                line.split_whitespace().next().unwrap_or("")
            ),
        };
        write!(conn, "{response}\r\n").unwrap();
    }
    if !matches!(step, Step::Read(None)) {
        assert!(retrieved);
    }
}

fn with_server<T>(
    body: Option<&str>,
    login: bool,
    read: impl FnOnce(&Path, &Destination, &Credentials) -> T,
) -> T {
    let temp = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dest = Destination::new(
        "Local",
        Transport::PlainFtp,
        "127.0.0.1",
        listener.local_addr().unwrap().port().try_into().ok(),
        "/public",
    )
    .unwrap();
    let netrc = temp.path().join("fixture.netrc");
    fs::write(&netrc, "machine 127.0.0.1 login preview password fixture\n").unwrap();
    thread::scope(|scope| {
        scope.spawn(|| serve(&listener, Step::Read(body), login));
        read(temp.path(), &dest, &Credentials::netrc(netrc))
    })
}

fn fetch(body: Option<&str>, login: bool) -> Result<Option<String>, GitError> {
    with_server(body, login, |repo, dest, netrc| {
        marker(repo, dest, netrc, &Cancel::default())
    })
}

#[test]
fn changed_profile_or_server_requires_a_new_preview() {
    let original =
        Destination::new("Local", Transport::PlainFtp, "127.0.0.1", None, "/one").unwrap();
    let changed =
        Destination::new("Local", Transport::PlainFtp, "127.0.0.1", None, "/two").unwrap();
    let mut plan = Plan {
        destination: original,
        revision: "a".repeat(40),
        previous: None,
        uploads: vec![],
        deletions: vec![],
    };
    let missing = Path::new("missing");
    let stop = Cancel::default();
    let stale = plan
        .verify_server(
            missing,
            missing,
            &changed,
            &Credentials::netrc(missing.to_owned()),
            &stop,
        )
        .unwrap_err();
    assert!(stale.to_string().contains(STALE));
    if environment::find_program("curl").is_none() {
        return;
    }
    for (expected, actual, matches) in [
        (None, None, true),
        (Some(ID), Some(ID), true),
        (Some(ID), None, false),
        (None, Some(ID), false),
        (
            Some(ID),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            false,
        ),
    ] {
        let result = with_server(actual, true, |repo, dest, netrc| {
            plan.destination = dest.clone();
            plan.previous = expected.map(str::to_owned);
            plan.verify_marker(repo, dest, netrc, &stop)
        });
        assert_eq!(result.is_ok(), matches);
        if !matches {
            assert!(result.unwrap_err().to_string().contains(STALE));
        }
    }
}

#[test]
fn reads_the_marker_without_writing_or_exposing_server_output() {
    if environment::find_program("curl").is_none() {
        return;
    }
    assert_eq!(fetch(Some(ID), true).unwrap().as_deref(), Some(ID));
    assert_eq!(fetch(None, true).unwrap(), None);
    let corrupt = fetch(Some("untrusted server response"), true)
        .unwrap_err()
        .to_string();
    assert!(!corrupt.contains("untrusted"));
    let rejected = fetch(None, false).unwrap_err().to_string();
    assert!(rejected.contains("Login failed") && !rejected.contains("fixture"));
}

#[test]
fn sends_pinned_files_and_stops_on_delete_failure_before_updating_the_log() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let Some(program) = crate::git_tools::Tool::Ftp.check(root).unwrap() else {
        return;
    };
    let repo = root.join("project");
    fs::create_dir(&repo).unwrap();
    let git = |args: &[&str]| {
        String::from_utf8(crate::git::read(&repo, args).unwrap())
            .unwrap()
            .trim()
            .to_owned()
    };
    git(&["init", "--template=", "-q", "-b", "main"]);
    let commit = || {
        git(&["add", "-A"]);
        git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=.git/empty",
            "commit",
            "-qm",
            "fixture",
        ]);
        git(&["rev-parse", "HEAD"])
    };
    fs::write(repo.join("old"), "old").unwrap();
    let base = commit();
    fs::remove_file(repo.join("old")).unwrap();
    fs::write(repo.join("new file"), "reviewed").unwrap();
    let id = commit();
    let netrc = root.join("fixture.netrc");
    fs::write(&netrc, "machine 127.0.0.1 login preview password fixture\n").unwrap();
    let stop = Cancel::default();
    for (allow, disconnect) in [(false, false), (false, true), (true, false)] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let dest = Destination::new(
            "Test",
            Transport::PlainFtp,
            "127.0.0.1",
            listener.local_addr().unwrap().port().try_into().ok(),
            "/public",
        )
        .unwrap();
        let plan = Plan::preview(&repo, &program.path, &dest, &id, Some(&base), &stop).unwrap();
        assert_eq!(plan.uploads, ["new file"]);
        assert_eq!(plan.deletions, ["old"]);
        fs::write(repo.join("new file"), "newer").unwrap();
        if !allow && !disconnect {
            commit();
        }
        let result = thread::scope(|scope| {
            scope.spawn(|| {
                serve(&listener, Step::Read(Some(&base)), true);
                if disconnect {
                    serve(&listener, Step::Disconnect, true);
                    return;
                }
                serve(&listener, Step::Store("new file", "reviewed"), true);
                serve(&listener, Step::Delete(allow), true);
                if allow {
                    serve(
                        &listener,
                        Step::Store(".git-ftp.log", &format!("{id}\n")),
                        true,
                    );
                    serve(&listener, Step::Read(Some(&id)), true);
                }
            });
            let auth = if allow {
                Credentials::password("preview", "fixture").unwrap()
            } else {
                Credentials::netrc(netrc.clone())
            };
            plan.deploy(&repo, &program.path, &dest, &auth, &stop)
        });
        if allow {
            result.unwrap();
        } else {
            assert!(matches!(result, Err(TransferError::PossiblyPartial)));
        }
        assert!(listener.accept().is_err(), "unexpected retry");
    }
}
