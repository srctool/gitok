//! Delegate verification to Git. Never classify a missing verifier or an
//! unknown signer as an unsigned commit, or display raw tool diagnostics.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signature {
    Unsigned,
    Valid,
    Invalid,
    Unverified(SignatureProblem),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureProblem {
    Tool,
    Key,
    Trust,
    Expired,
    Timeout,
    Other,
}

pub fn verify_signature(repo: &Path, oid: &str) -> Result<Signature, GitError> {
    if !matches!(oid.len(), 40 | 64) || !oid.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(GitError::Failed("Choose a full commit ID.".into()));
    }
    let (object, complete) = read_start(
        repo,
        ["--no-replace-objects", "cat-file", "commit", oid],
        256 * 1024,
        false,
    )?;
    let mut headers = object.split(|b| *b == b'\n');
    if !headers
        .by_ref()
        .take_while(|line| !line.is_empty())
        .any(|line| line.starts_with(b"gpgsig ") || line.starts_with(b"gpgsig-sha256 "))
    {
        return Ok(if complete || object.windows(2).any(|w| w == b"\n\n") {
            Signature::Unsigned
        } else {
            Signature::Unverified(SignatureProblem::Other)
        });
    }
    let mut command = reader(repo);
    command.args(["--no-replace-objects", "verify-commit", "--raw", oid]);
    environment::own_group(&mut command);
    environment::refuse_every_question(&mut command);
    let result =
        process::run(command, &[], None, Some(Duration::from_secs(15))).map_err(unavailable)?;
    if result.timed_out {
        return Ok(Signature::Unverified(SignatureProblem::Timeout));
    }
    Ok(classify(
        result.output.status.success(),
        &String::from_utf8_lossy(&result.output.stderr),
    ))
}

fn classify(success: bool, diagnostic: &str) -> Signature {
    use SignatureProblem::*;
    let status = |key: &str| {
        diagnostic
            .lines()
            .filter_map(|l| l.strip_prefix("[GNUPG:] "))
            .any(|line| line.split_ascii_whitespace().next() == Some(key))
    };
    let lower = diagnostic.to_ascii_lowercase();
    let mentions = |terms: &[&str]| terms.iter().any(|t| lower.contains(t));
    if status("BADSIG") || status("REVKEYSIG") {
        return Signature::Invalid;
    }
    if status("EXPKEYSIG") || status("EXPSIG") || status("KEYEXPIRED") {
        return Signature::Unverified(Expired);
    }
    if success {
        return Signature::Valid;
    }
    let reason = if mentions(&[
        "cannot run",
        "cannot spawn",
        "could not run",
        "not recognized",
        "permission denied",
        "failed to start",
    ]) {
        Tool
    } else if status("NO_PUBKEY")
        || mentions(&[
            "no public key",
            "allowedsignersfile",
            "allowed signers",
            "couldn't open",
            "no principal matched",
        ])
    {
        Key
    } else if status("VALIDSIG") || mentions(&["trust level", "untrusted"]) {
        Trust
    } else if mentions(&[
        "incorrect signature",
        "incorrect signature.",
        "signature verification failed",
        "bad signature",
    ]) {
        return Signature::Invalid;
    } else {
        Other
    };
    Signature::Unverified(reason)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_keys_and_tools_are_distinct_from_bad_signatures() {
        assert_eq!(
            classify(false, "[GNUPG:] NO_PUBKEY 123"),
            Signature::Unverified(SignatureProblem::Key)
        );
        assert_eq!(
            classify(false, "error: cannot run gpg"),
            Signature::Unverified(SignatureProblem::Tool)
        );
        assert_eq!(classify(false, "[GNUPG:] BADSIG abc"), Signature::Invalid);
        assert_eq!(
            classify(false, "[GNUPG:] VALIDSIG abc"),
            Signature::Unverified(SignatureProblem::Trust)
        );
        assert_eq!(
            classify(true, "[GNUPG:] EXPKEYSIG abc"),
            Signature::Unverified(SignatureProblem::Expired)
        );
        assert_eq!(classify(true, "[GNUPG:] VALIDSIG 123"), Signature::Valid);
    }
}
