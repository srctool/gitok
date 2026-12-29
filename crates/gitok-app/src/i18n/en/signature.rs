use gitok_core::{Signature, SignatureProblem};
pub(crate) const VERIFY: &str = "Verify signature";
pub(crate) const CHECKING: &str = "Verifying…";
pub(crate) fn label(result: Signature, detail: bool) -> &'static str {
    match result {
        Signature::Unsigned => "Unsigned",
        Signature::Valid => "Valid signature",
        Signature::Invalid => "Invalid signature",
        Signature::Unverified(_) if !detail => "Unverified",
        Signature::Unverified(reason) => match reason {
            SignatureProblem::Key => {
                "Unverified · Check the public key or SSH allowed signers file."
            }
            SignatureProblem::Tool => {
                "Unverified · Git could not run the configured GPG or SSH tool."
            }
            SignatureProblem::Expired => "Unverified · The key or signature has expired.",
            SignatureProblem::Trust => {
                "Unverified · The signer does not meet the local trust policy."
            }
            SignatureProblem::Timeout => "Unverified · Verification timed out.",
            SignatureProblem::Other => "Unverified · Git could not check this signature.",
        },
    }
}
