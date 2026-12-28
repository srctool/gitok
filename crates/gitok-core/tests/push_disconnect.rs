//! Lepaskan koneksi HTTP sesaat sebelum atau setelah receive-pack bekerja.
//! Dari sisi klien kedua hasilnya sama-sama belum terkonfirmasi.
mod common;

use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use common::{Remotes, git, push, save, status};

fn receive(repo: &Path, mut stream: TcpStream, accept: bool) -> bool {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut request = BufReader::new(&stream);
    let mut line = String::new();
    request.read_line(&mut line).unwrap();
    let advertise = line.starts_with("GET /fork.git/info/refs?service=git-receive-pack ");
    assert!(
        advertise || line.starts_with("POST /fork.git/git-receive-pack "),
        "{line}"
    );
    let mut length = None;
    loop {
        line.clear();
        assert!(request.read_line(&mut line).unwrap() > 0);
        if line == "\r\n" {
            break;
        }
        if let Some(size) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = Some(size.trim().parse::<usize>().unwrap());
        }
    }
    let mut git = Command::new("git");
    git.arg("receive-pack").arg("--stateless-rpc");
    if advertise {
        let output = git.arg("--advertise-refs").arg(repo).output().unwrap();
        assert!(output.status.success());
        let mut body = b"001f# service=git-receive-pack\n0000".to_vec();
        body.extend(output.stdout);
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/x-git-receive-pack-advertisement\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).unwrap();
        stream.write_all(&body).unwrap();
        return false;
    }
    let mut input = vec![0; length.unwrap()];
    request.read_exact(&mut input).unwrap();
    if accept {
        let mut child = git
            .arg(repo)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(&input).unwrap();
        assert!(child.wait().unwrap().success());
    }
    // Tutup tanpa mengirim laporan status ke klien.
    true
}

fn disconnect(accept: bool) {
    let remotes = Remotes::new(&["team", "fork"]);
    let (_, repo) = remotes.pair("team");
    let fork = remotes.path().join("fork.git");
    git(&repo, &["remote", "add", "fork", &remotes.url("fork")]);
    git(&repo, &["push", "fork", "main"]);
    let initial = git(&repo, &["rev-parse", "HEAD"]);
    save(&repo, "next.txt", "ready\n");
    let sent = git(&repo, &["rev-parse", "HEAD"]);
    fs::write(repo.join("next.txt"), "new edit\n").unwrap();

    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/fork.git", server.local_addr().unwrap());
    for (key, value) in [
        ("branch.main.pushRemote", "fork"),
        ("remote.fork.pushurl", &url),
        ("http.proxy", ""),
        ("http.version", "HTTP/1.1"),
        ("credential.helper", ""),
    ] {
        git(&repo, &["config", key, value]);
    }
    let result = thread::scope(|scope| {
        let worker = scope.spawn(|| push(&repo));
        let mut attempts = 0;
        server.set_nonblocking(true).unwrap();
        while !worker.is_finished() {
            match server.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    attempts += usize::from(receive(&fork, stream, accept));
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5))
                }
                Err(e) => panic!("{e}"),
            }
        }
        assert_eq!(attempts, 1);
        worker.join().unwrap()
    });
    assert!(result.is_err(), "{result:?}");
    assert_eq!(
        git(&fork, &["rev-parse", "main"]),
        if accept {
            sent.as_str()
        } else {
            initial.as_str()
        }
    );
    assert_eq!(
        git(Path::new(&remotes.url("team")), &["rev-parse", "main"]),
        initial
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), sent);
    assert_eq!(
        status(&repo).branch.upstream.as_deref(),
        Some("origin/main")
    );
    assert_eq!(
        fs::read_to_string(repo.join("next.txt")).unwrap(),
        "new edit\n"
    );
}

#[test]
fn fork_disconnects_before_accepting_push() {
    disconnect(false);
}

#[test]
fn fork_disconnects_after_accepting_push() {
    disconnect(true);
}
