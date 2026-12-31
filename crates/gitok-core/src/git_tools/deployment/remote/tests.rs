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

// A single read-only FTP connection, including an actual passive data socket.
// Any unexpected command, upload, deletion or directory creation fails the test.
fn serve(listener: TcpListener, body: Option<&str>, login: bool) {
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
            "QUIT" => break,
            _ => panic!("unexpected FTP operation"),
        };
        write!(conn, "{response}\r\n").unwrap();
    }
    if body.is_some() {
        assert!(retrieved);
    }
}

fn with_server<T>(
    body: Option<&str>,
    login: bool,
    read: impl FnOnce(&Path, &Destination, &Path) -> T,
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
        scope.spawn(|| serve(listener, body, login));
        read(temp.path(), &dest, &netrc)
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
        .verify_server(missing, missing, &changed, missing, &stop)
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
