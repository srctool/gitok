"""Release publication against a fake GitHub CLI. Never create real tags."""
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import textwrap
import unittest
from unittest.mock import patch

import release_assets as release

TAG = "v0.2.4"
SHA = "a" * 40
ROOT = Path(__file__).resolve().parents[1]
WORKFLOW = (ROOT / ".github/workflows/release.yml").read_text()


class Assets(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        root = Path(folder.name)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(root)
        self.assets = None
        self.uploads = []
        self.bad = set()
        self.actual = SHA
        self.env = dict(GH_REPO="srctool/gitok", GITHUB_OUTPUT=str(root / "output"))
        for context in (patch.object(sys, "stdout", io.StringIO()),
                        patch.dict(os.environ, self.env),
                        patch.object(subprocess, "run", self.gh),
                        patch.object(subprocess, "check_output", self.commit)):
            context.start()
            self.addCleanup(context.stop)
        for platform in release.SUFFIXES:
            directory = Path("dist", platform)
            directory.mkdir(parents=True)
            for name in release.packages(TAG, platform) + release.packages(TAG, platform, True):
                (directory / name).write_bytes(b"verified")

    def commit(self, args, **kwargs):
        self.assertEqual(args, ["gh", "api", f"repos/srctool/gitok/commits/{TAG}", "--jq", ".sha"])
        return self.actual

    def gh(self, args, **kwargs):
        self.assertEqual(args[:2], ["gh", "release"])
        self.assertEqual(args[3], TAG)
        self.assertNotIn("--clobber", args)
        if args[2] == "view":
            if self.assets is None:
                return subprocess.CompletedProcess(args, 1, "", "release not found\n")
            return subprocess.CompletedProcess(args, 0, json.dumps({"assets": [
                dict(name=name, size=32, state="uploaded") for name in self.assets]}), "")
        if self.assets is None:
            self.assertEqual(args[2], "create")
            self.assertIn("--verify-tag", args)
            self.assets = set()
        else:
            self.assertEqual(args[2], "upload")
        for arg in args[4:]:
            if not arg.startswith("dist/"):
                continue
            path = Path(arg.split("#")[0])
            self.assertNotIn(path.name, self.assets)
            if path.name in self.bad:
                raise subprocess.CalledProcessError(1, args)
            self.uploads.append(arg)
            self.assets.add(path.name)
        return subprocess.CompletedProcess(args, 0)

    def test_missing_mac_does_not_block_windows_and_linux_then_retry_only_adds_mac(self):
        release.publish(TAG, SHA, ["windows", "linux"], False)
        self.assertEqual(len(self.assets), 8)
        release.plan(TAG, False)
        self.assertEqual(Path("output").read_text().splitlines(),
                         ["windows=false", "linux=false", "macos=true"])
        release.publish(TAG, SHA, release.SUFFIXES, False)
        release.publish(TAG, SHA, release.SUFFIXES, False)
        self.assertEqual(len(self.uploads), 11)
        self.assertEqual(len(self.assets), 11)

    def test_finder_archive_is_extra_and_missing_only_it_preserves_the_updater_and_dmg(self):
        prefix = f"Gitok-{TAG[1:]}-macos-universal"
        self.assets = {prefix + ".zip", prefix + ".dmg"}
        with patch.dict(os.environ, REPAIR_TAG=TAG):
            release.publish_platform(TAG, SHA, "macos", False)
            self.assertEqual(self.uploads, [])
        release.publish_platform(TAG, SHA, "macos", False)
        release.publish_platform(TAG, SHA, "macos", False)
        self.assertEqual(self.uploads, ["dist/macos/" + prefix + ".dmg.zip"])

    def test_interrupted_upload_preserves_existing_files_and_tries_next_platform(self):
        linux = release.packages(TAG, "linux")
        self.assets = {"notes.txt", linux[0]}
        self.bad.add(linux[2])
        with self.assertRaisesRegex(SystemExit, "linux"):
            release.publish(TAG, SHA, ["linux", "windows"], False)
        self.assertTrue(set(release.packages(TAG, "windows")) <= self.assets)
        self.bad.clear()
        release.publish(TAG, SHA, ["linux"], False)
        self.assertEqual(len(self.uploads), 7)
        self.assertIn("notes.txt", self.assets)

    def test_invalid_files_block_only_the_affected_platform(self):
        path = Path("dist/windows", release.packages(TAG, "windows")[-1])
        path.write_bytes(b"")
        with self.assertRaisesRegex(SystemExit, "windows"):
            release.publish(TAG, SHA, ["windows", "macos"], False)
        self.assertEqual(self.assets, set(release.packages(TAG, "macos")))

    def test_moved_tag_and_inventory_errors_never_create_a_release(self):
        self.actual = "b" * 40
        with self.assertRaisesRegex(RuntimeError, "no longer"):
            release.publish_platform(TAG, SHA, "windows", False)
        with patch.object(subprocess, "run", return_value=subprocess.CompletedProcess([], 1, "", "503")):
            with self.assertRaisesRegex(RuntimeError, "503"):
                release.publish_platform(TAG, SHA, "windows", False)
        self.assertIsNone(self.assets)

    def test_ad_hoc_is_labeled_and_cannot_be_mistaken_for_a_signed_update(self):
        release.publish(TAG, SHA, ["macos"], True)
        self.assertTrue(all("-ad-hoc." in a and "no Developer ID" in a for a in self.uploads))
        self.assertFalse(set(release.packages(TAG, "macos")) & self.assets)
        release.publish(TAG, SHA, ["macos"], False)
        self.assertEqual(len(self.assets), 5)
        self.assets = set(release.packages(TAG, "macos"))
        release.publish(TAG, SHA, ["macos"], True)
        self.assertEqual(len(self.assets), 3)
        self.assets.pop()
        with self.assertRaisesRegex(RuntimeError, "Restore signing"):
            release.publish_platform(TAG, SHA, "macos", True)

    def test_repair_never_creates_a_missing_release(self):
        with patch.dict(os.environ, REPAIR_TAG=TAG):
            with self.assertRaisesRegex(RuntimeError, "no longer exists"):
                release.publish_platform(TAG, SHA, "macos", False)
        self.assertIsNone(self.assets)

    def test_incomplete_asset_needs_manual_review(self):
        name = release.packages(TAG, "windows")[0]
        with self.assertRaisesRegex(RuntimeError, "not be overwritten"):
            release.missing(TAG, "windows", {name: False}, False)


class Workflow(unittest.TestCase):
    def test_only_an_entirely_unconfigured_mac_can_build_ad_hoc(self):
        step = WORKFLOW.split("      - name: Select macOS distribution mode")[1].split("      - name:")[0]
        script = textwrap.dedent(step.split("        run: |\n")[1])
        flags = [line.strip().split(":")[0] for line in step.splitlines() if "HAS_SIGNING_" in line
                 and line.strip().startswith("HAS_SIGNING_")]
        self.assertEqual(len(flags), 5)
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder, "result")
            for count in range(6):
                out.write_text("")
                env = {name: str(i < count).lower() for i, name in enumerate(flags)}
                subprocess.run(["bash", "-eo", "pipefail", "-c", script], check=True, capture_output=True,
                               env=dict(env, GITHUB_OUTPUT=str(out), PATH=os.environ["PATH"]))
                self.assertEqual(out.read_text().strip(), "ad_hoc=" + str(count == 0).lower())

    def test_repair_requires_main_and_only_signed_mac_assets(self):
        env = dict(os.environ, GITHUB_REF="refs/heads/main", REPAIR_TAG=TAG,
                   GITHUB_EVENT_NAME="workflow_dispatch", AD_HOC="false", MACOS="success",
                   WINDOWS="skipped", LINUX="skipped")
        for key, value in [("GITHUB_REF", "refs/heads/test"), ("AD_HOC", "true"),
                           ("GITHUB_EVENT_NAME", "push"), ("WINDOWS", "success"),
                           ("MACOS", "failure"), ("LINUX", "success")]:
            with self.subTest(key=key):
                result = subprocess.run([sys.executable, ROOT / "scripts/release_assets.py", "publish"],
                                        env={**env, key: value}, capture_output=True, text=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("Only a signed macOS repair", result.stderr)

    def test_branch_run_cannot_publish(self):
        result = subprocess.run([sys.executable, ROOT / "scripts/release_assets.py", "publish"],
                                env=dict(os.environ, GITHUB_REF_NAME="main", GITHUB_REF_TYPE="branch"),
                                capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Expected a release tag", result.stderr)
