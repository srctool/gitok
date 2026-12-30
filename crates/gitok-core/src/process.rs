//! Menjalankan program lain sampai selesai, dibatalkan, atau terlalu lama.

use std::{
    io::{self, ErrorKind, Seek as _, Write as _},
    process::{Child, Command, ExitStatus, Output, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};

use crate::{
    cancel::Cancel,
    environment,
    git::console::{CommandLog, Stream},
};

/// Proses yang sudah selesai.
pub(crate) struct Ran {
    pub(crate) output: Output,
    /// Dihentikan karena melewati batas waktu.
    pub(crate) timed_out: bool,
}

/// Jalankan `command` dengan `input` sebagai stdin. Bila bisa dihentikan, lewat
/// `cancel` atau `timeout`, siapkan lebih dulu dengan [`environment::own_group`].
pub(crate) fn run(
    command: Command,
    input: &[u8],
    cancel: Option<&Cancel>,
    timeout: Option<Duration>,
) -> io::Result<Ran> {
    run_logged(command, input, cancel, timeout, None)
}

pub(crate) fn run_logged(
    mut command: Command,
    input: &[u8],
    cancel: Option<&Cancel>,
    timeout: Option<Duration>,
    log: Option<CommandLog>,
) -> io::Result<Ran> {
    if !input.is_empty() {
        command.stdin(complete(input)?);
    }
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = environment::hearing_signals(|| command.spawn())?;
    let stdout = child
        .stdout
        .take()
        .map(|source| Collected::start(source, log.clone().map(|l| Stream::new(l, "stdout"))));
    let stderr = child
        .stderr
        .take()
        .map(|source| Collected::start(source, log.map(|l| Stream::new(l, "stderr"))));
    let (status, timed_out) = wait(&mut child, cancel, timeout)?;
    Ok(Ran {
        output: Output {
            status,
            stdout: stdout.map(Collected::finish).unwrap_or_default(),
            stderr: stderr.map(Collected::finish).unwrap_or_default(),
        },
        timed_out,
    })
}

/// Masukan yang sudah lengkap sebelum git dijalankan. Lewat pipa, git yang
/// ditinggal mati oleh Gitok akan mengira potongan yang diterimanya sudah
/// semuanya: pesan commit terpotong, atau path terakhir menjadi nama folder dan
/// seluruh isinya ikut dibuang.
fn complete(input: &[u8]) -> io::Result<Stdio> {
    let mut file = tempfile::tempfile()?;
    file.write_all(input)?;
    file.rewind()?;
    Ok(file.into())
}

/// Tunggu sampai selesai, atau hentikan bila diminta atau terlalu lama. Yang
/// kedua ditandai dengan `true`.
fn wait(
    child: &mut Child,
    cancel: Option<&Cancel>,
    timeout: Option<Duration>,
) -> io::Result<(ExitStatus, bool)> {
    /// Git biasanya berhenti seketika. Yang menahannya adalah hook atau alat
    /// lain yang mengabaikan permintaan.
    const PATIENCE: Duration = Duration::from_secs(5);
    const LONGEST: Duration = Duration::from_millis(50);

    if cancel.is_none() && timeout.is_none() {
        return Ok((child.wait()?, false));
    }
    let deadline = timeout.map(|timeout| Instant::now() + timeout);
    let mut timed_out = false;
    let mut pause = Duration::from_millis(1);
    let mut asked = None;
    loop {
        if let Some(status) = child.try_wait()? {
            // Git berhenti lebih dulu daripada hook yang mengabaikan permintaan.
            if let Some(time) = asked {
                environment::stop_rest(child, time + PATIENCE);
            }
            return Ok((status, timed_out));
        }
        match asked {
            None => {
                let is_late = deadline.is_some_and(|deadline| Instant::now() > deadline);
                if is_late || cancel.is_some_and(Cancel::is_requested) {
                    timed_out = is_late;
                    environment::stop(child, false);
                    asked = Some(Instant::now());
                }
            }
            Some(time) if time.elapsed() > PATIENCE => {
                environment::stop(child, true);
                return Ok((child.wait()?, timed_out));
            }
            Some(_) => {}
        }
        thread::sleep(pause);
        pause = (pause * 2).min(LONGEST);
    }
}

/// Keluaran sebuah proses, dibaca sambil prosesnya berjalan.
struct Collected {
    bytes: Arc<Mutex<Vec<u8>>>,
    done: Receiver<()>,
}

impl Collected {
    fn start(mut source: impl io::Read + Send + 'static, mut log: Option<Stream>) -> Self {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let (sender, done) = mpsc::channel();
        let target = bytes.clone();
        thread::spawn(move || {
            let mut chunk = [0; 8192];
            loop {
                match source.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(length) => {
                        if let Some(stream) = &mut log {
                            stream.feed(&chunk[..length]);
                        }
                        target
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .extend_from_slice(&chunk[..length]);
                    }
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            if let Some(stream) = &mut log {
                stream.finish();
            }
            let _ = sender.send(());
        });
        Self { bytes, done }
    }

    /// Dipanggil setelah prosesnya selesai. Program latar belakang yang
    /// dijalankan hook bisa menahan keluarannya tetap terbuka, dan itu bukan
    /// alasan untuk ikut menunggunya.
    fn finish(self) -> Vec<u8> {
        const LEFTOVERS: Duration = Duration::from_millis(500);
        let _ = self.done.recv_timeout(LEFTOVERS);
        std::mem::take(&mut *self.bytes.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::{mem::MaybeUninit, os::unix::process::ExitStatusExt as _, ptr};

    use super::*;

    /// Seperti thread yang dipakai GPUI di macOS untuk pekerjaan latar belakang.
    fn block_signals() {
        let mut all = MaybeUninit::uninit();
        // SAFETY: `all` diisi `sigfillset` sebelum dibaca.
        unsafe {
            libc::sigfillset(all.as_mut_ptr());
            libc::pthread_sigmask(libc::SIG_SETMASK, all.as_ptr(), ptr::null_mut());
        }
    }

    fn is_blocked(signal: i32) -> bool {
        let mut now = MaybeUninit::uninit();
        // SAFETY: tanpa masker baru, `now` hanya diisi dengan yang berlaku.
        unsafe {
            libc::pthread_sigmask(libc::SIG_SETMASK, ptr::null(), now.as_mut_ptr());
            libc::sigismember(now.as_ptr(), signal) == 1
        }
    }

    #[test]
    fn a_request_to_stop_is_heard_from_any_thread() {
        let stop = || {
            block_signals();
            let mut command = Command::new("sleep");
            command.arg("30").stdin(Stdio::null());
            // Seperti git dan agent, dari terminal maupun peluncur desktop.
            environment::detach(&mut command);
            environment::own_group(&mut command);
            let cancel = Cancel::default();
            cancel.request();
            let started = Instant::now();
            let ran = run(command, &[], Some(&cancel), None).unwrap();
            assert!(
                is_blocked(libc::SIGTERM),
                "this thread's signal mask must stay unchanged"
            );
            (ran.output.status.signal(), started.elapsed())
        };
        let (signal, time) = thread::spawn(stop).join().unwrap();
        assert_eq!(signal, Some(libc::SIGTERM), "forcefully stopped");
        assert!(time < Duration::from_secs(3), "{time:?}");
    }
}
