mod common;
use common::{git, repository};
use gitok_core::{Signature, verify_signature};

#[test]
fn message_text_does_not_count_as_a_signature() {
    let dir = repository(&[("file", b"ok")]);
    let path = dir.path();
    git(
        path,
        &["commit", "--allow-empty", "-qm", "title\n\ngpgsig fake"],
    );
    let oid = git(path, &["rev-parse", "HEAD"]);
    assert_eq!(verify_signature(path, &oid).unwrap(), Signature::Unsigned);
    assert!(verify_signature(path, "--all").is_err());
}

#[cfg(unix)]
#[test]
fn ssh_verification_uses_local_trust_and_leaves_history_unchanged() {
    use gitok_core::SignatureProblem;
    use std::{fs, process::Command};
    let dir = repository(&[("file", b"ok")]);
    let path = dir.path();
    let key = path.join("temporary-key");
    let allowed = path.join("allowed");
    let generated = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .status();
    if matches!(&generated,Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
        return;
    }
    assert!(generated.unwrap().success());
    git(path, &["config", "gpg.format", "ssh"]);
    git(path, &["config", "user.signingkey", key.to_str().unwrap()]);
    git(path, &["commit", "--allow-empty", "-S", "-qm", "signed"]);
    let oid = git(path, &["rev-parse", "HEAD"]);
    let public = fs::read_to_string(key.with_extension("pub")).unwrap();
    fs::write(&allowed, format!("tester@example.org {public}")).unwrap();
    git(
        path,
        &[
            "config",
            "gpg.ssh.allowedSignersFile",
            allowed.to_str().unwrap(),
        ],
    );
    assert_eq!(verify_signature(path, &oid).unwrap(), Signature::Valid);
    fs::write(&allowed, "").unwrap();
    assert_eq!(
        verify_signature(path, &oid).unwrap(),
        Signature::Unverified(SignatureProblem::Key)
    );
    git(
        path,
        &["config", "gpg.ssh.program", "missing-gitok-ssh-program"],
    );
    assert_eq!(
        verify_signature(path, &oid).unwrap(),
        Signature::Unverified(SignatureProblem::Tool)
    );
    assert_eq!(git(path, &["rev-parse", "HEAD"]), oid);
}
