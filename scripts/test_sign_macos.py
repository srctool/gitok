"""Exercise the release gates without signing or uploading any binary."""
import base64
import importlib.util
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch


spec = importlib.util.spec_from_file_location("sign_macos", Path(__file__).with_name("sign-macos.py"))
signing = importlib.util.module_from_spec(spec)
spec.loader.exec_module(signing)
CERT = "A" * 40
LISTING = f'  1) {CERT} "Developer ID Application: Example (TEAM123456)"'
SECRET = base64.b64encode(b"test only").decode()
ENV = {name: SECRET for name in signing.REQUIRED}
ENV.update(GITHUB_REF_TYPE="tag", APPLE_TEAM_ID="TEAM123456")


class Signing(unittest.TestCase):
    def test_only_one_matching_application_certificate(self):
        self.assertEqual(signing.identity(LISTING, "TEAM123456"), CERT)
        for listing in ("", LISTING.replace("Application", "Installer"),
                        LISTING.replace("TEAM123456", "OTHER"), LISTING + "\n" + LISTING):
            with self.subTest(listing=listing), self.assertRaises(RuntimeError):
                signing.identity(listing, "TEAM123456")

    def test_no_ad_hoc_fallback(self):
        with patch.object(signing.sys, "platform", "darwin"), patch.object(signing, "run") as run:
            for env in ({"GITHUB_REF_TYPE": "tag"}, {**ENV, "GITHUB_REF_TYPE": "branch"}):
                with patch.dict(signing.os.environ, env, clear=True), self.assertRaises(RuntimeError):
                    signing.main(Path("."))
            run.assert_not_called()

    def test_rejected_or_pending_submission_cannot_be_stapled(self):
        for response in ('{"status":"Invalid","id":"1"}', '{"status":"In Progress"}',
                         '{"status":"Accepted"}', 'broken'):
            with patch.object(signing, "run", return_value=response) as run:
                with self.assertRaises((RuntimeError, ValueError)):
                    signing.notarize(Path("test.zip"), Path("Test.app"), ())
                self.assertEqual(run.call_count, 1)

    def test_signing_order_and_cleanup(self):
        for fail_at in (None, "import", "submit", "validate"):
            calls = []

            def fake(*args, capture=False):
                calls.append(args)
                self.assertFalse(set(signing.REQUIRED).intersection(signing.os.environ))
                if fail_at and fail_at in args:
                    raise RuntimeError(fail_at)
                if args[0] == "lipo":
                    return "x86_64 arm64"
                if args[1] == "find-identity":
                    return LISTING
                if "submit" in args:
                    return '{"status":"Accepted","id":"example"}'

            with self.subTest(failure=fail_at), patch("builtins.print"), \
                    patch.object(signing.sys, "platform", "darwin"), \
                    patch.dict(signing.os.environ, ENV, clear=True), patch.object(signing, "run", fake), \
                    tempfile.TemporaryDirectory() as folder:
                stage = Path(folder)
                if fail_at:
                    with self.assertRaisesRegex(RuntimeError, fail_at):
                        signing.main(stage)
                else:
                    signing.main(stage)
                self.assertEqual(calls[-1][:2], ("security", "delete-keychain"))
                self.assertFalse(calls[-1][-1].parent.exists())
                if fail_at:
                    self.assertFalse(any(c[0].endswith("create-macos-dmg.sh") for c in calls))
                    continue
                sign = [c for c in calls if c[0] == "codesign" and "--sign" in c]
                self.assertEqual([c[-1].suffix for c in sign], [".app", ".dmg"])
                self.assertIn("runtime", sign[0])
                self.assertTrue(all("--timestamp" in c and CERT in c for c in sign))
                steps = [(c[2], c[3].suffix) for c in calls if c[0] == "xcrun"]
                self.assertEqual(steps, [("submit", ".zip"), ("staple", ".app"), ("validate", ".app"),
                                         ("submit", ".dmg"), ("staple", ".dmg"), ("validate", ".dmg")])

    def test_security_failure_does_not_print_password(self):
        with patch.object(signing.subprocess, "run", return_value=subprocess.CompletedProcess([], 1)):
            with self.assertRaises(RuntimeError) as failure:
                signing.run("security", "import", "-P", "private-password")
            self.assertNotIn("private-password", str(failure.exception))

    def test_tag_rejects_local_packaging_before_build(self):
        result = subprocess.run(["sh", "scripts/package-macos.sh"], cwd=Path(__file__).resolve().parents[1],
                                env={**signing.os.environ, "GITHUB_REF_TYPE": "tag"},
                                capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("requires --distribution", result.stderr)
