"""Release checks use a fake GitHub API and never touch real tags."""
import contextlib
import importlib.util
import io
import os
import shutil
import sys
from pathlib import Path
import subprocess
import tempfile
import textwrap
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("release", ROOT / "scripts/release-version.py")
release = importlib.util.module_from_spec(spec)
spec.loader.exec_module(release)
SHA = "a" * 40
MANIFEST = '[workspace.package]\r\nversion = "0.2.1"\r\n'
LOCK = ''.join(f'name = "{name}"\r\nversion = "0.2.1"\r\n'
               for name in ("gitok-app", "gitok-core", "other"))


class Preflight(unittest.TestCase):
    def setUp(self):
        self.local = ""
        self.final_head = SHA
        self.responses = {
            "git/ref/heads/main": {"object": {"sha": SHA}},
            "git/matching-refs/tags/v0.2.4": [{"ref": "refs/tags/v0.2.40"}],
            f"actions/workflows/ci.yml/runs?branch=main&event=push&head_sha={SHA}&status=success&per_page=1":
                {"workflow_runs": [{"html_url": "https://github.com/example",
                                    "head_sha": SHA, "head_branch": "main",
                                    "event": "push", "conclusion": "success"}]},
            "actions/secrets?per_page=100": {
                "total_count": 5, "secrets": [{"name": name} for name in release.SIGNING]},
            "actions/permissions/workflow": {"can_approve_pull_request_reviews": False},
        }

    def run_check(self):
        heads = iter((SHA, self.final_head))

        def git(*args):
            if args == ("git", "rev-parse", "--verify", "HEAD"):
                return next(heads)
            return {("git", "show", f"{SHA}:Cargo.toml"): MANIFEST,
                    ("git", "show", f"{SHA}:Cargo.lock"): LOCK,
                    ("git", "tag", "--list", "v0.2.4"): self.local}[args]

        with patch.object(release, "api", self.responses.__getitem__), \
                patch.object(release, "output", git), contextlib.redirect_stdout(io.StringIO()) as out:
            release.check("v0.2.4")
            return out.getvalue()

    def test_disabled_bot_is_a_warning_when_ci_passes(self):
        log = self.run_check()
        self.assertIn("manual version PR", log)
        self.assertIn("No tag was created", log)

    def test_requires_ci_for_main_sha_and_new_tag(self):
        self.responses["git/ref/heads/main"]["object"]["sha"] = "b" * 40
        self.responses["git/matching-refs/tags/v0.2.4"].append({"ref": "refs/tags/v0.2.4"})
        next(v for v in self.responses.values() if "workflow_runs" in v)["workflow_runs"] = []
        self.local = "v0.2.4"
        with self.assertRaises(SystemExit) as failed:
            self.run_check()
        for reason in ("HEAD differs", "already exists on GitHub", "already exists locally", "No successful"):
            self.assertIn(reason, str(failed.exception))

    def test_wrong_run_or_changed_head_is_never_ready(self):
        run = next(v for v in self.responses.values() if "workflow_runs" in v)["workflow_runs"][0]
        for field, value in [("head_sha", "b" * 40), ("head_branch", "dev"),
                             ("event", "pull_request"), ("conclusion", "failure")]:
            with self.subTest(field=field), patch.dict(run, {field: value}), self.assertRaisesRegex(
                    SystemExit, "No successful"):
                self.run_check()
        self.final_head = "b" * 40
        with self.assertRaisesRegex(SystemExit, "HEAD changed"):
            self.run_check()

    def test_secret_inventory_must_be_complete(self):
        result = self.responses["actions/secrets?per_page=100"]
        result["secrets"].pop()
        with self.assertRaisesRegex(SystemExit, "Incomplete"):
            self.run_check()
        result["total_count"] -= 1
        self.assertIn("blocks macOS only", self.run_check())
        result.update(total_count=0, secrets=[])
        self.assertIn("labeled ad hoc", self.run_check())

    def test_sync_is_idempotent_and_preserves_other_dependencies_and_crlf(self):
        new = release.updated("v0.2.4", MANIFEST, LOCK)
        self.assertEqual(new, release.updated("v0.2.4", *new))
        self.assertEqual(new[0], MANIFEST.replace("0.2.1", "0.2.4"))
        self.assertEqual(new[1], LOCK.replace("0.2.1", "0.2.4", 2))
        for tag in ("0.2.4", "v0.2.04", "v0.2.0", "v0.2.4-rc.1"):
            with self.assertRaises(SystemExit):
                release.updated(tag, MANIFEST, LOCK)
        with self.assertRaisesRegex(SystemExit, "lock entry"):
            release.updated("v0.2.4", MANIFEST, LOCK.replace("gitok-core", "missing"))


class VersionPR(unittest.TestCase):
    def test_sync_branch_and_manual_pr_retry(self):
        workflow = (ROOT / ".github/workflows/release.yml").read_text()
        script = textwrap.dedent(workflow.split("      - name: Open version pull request")[1]
                                 .split("        run: |\n", 1)[1])
        fake_gh = """
        gh() {
          case "$1 $2" in
            "pr list") return 0 ;;
            "pr create") echo "$message"; return "$status" ;;
            *) return 99 ;;
          esac
        }
        """
        cases = [
            (1, "GitHub Actions is not permitted to create or approve pull requests", True),
            (1, "Service unavailable", False),
            (0, "https://github.com/srctool/gitok/pull/42", False),
        ]
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            summary = root / "summary"
            (root / "python").symlink_to(sys.executable)
            env = dict(HOME=folder, PATH=folder + os.pathsep + os.environ["PATH"],
                       GIT_ALLOW_PROTOCOL="file", GIT_CONFIG_NOSYSTEM="1",
                       GITHUB_SERVER_URL="https://github.com", GITHUB_REPOSITORY="srctool/gitok",
                       GITHUB_STEP_SUMMARY=str(summary), GITHUB_REF_NAME="v0.2.4")

            def git(*args):
                return subprocess.check_output(["git", *args], cwd=root, env=env, stderr=subprocess.PIPE)

            git("init", "-b", "main", "origin")
            source = root / "origin"
            (source / "scripts").mkdir()
            shutil.copy(ROOT / "scripts/release-version.py", source / "scripts")
            (source / "Cargo.toml").write_bytes(MANIFEST.encode())
            (source / "Cargo.lock").write_bytes(LOCK.encode())
            git("-C", "origin", "add", ".")
            git("-C", "origin", "-c", "user.name=test", "-c", "user.email=test@example.org",
                "commit", "-m", "initial")
            for index, (status, message, manual) in enumerate(cases):
                summary.write_text("")
                # Each rerun starts with a fresh checkout and the same remote branch.
                git("clone", "origin", str(index))
                result = subprocess.run(["bash", "-eo", "pipefail", "-c", fake_gh + script],
                                        cwd=root / str(index), env=dict(env, message=message, status=str(status)),
                                        capture_output=True, text=True)
                self.assertEqual(result.returncode, 0 if manual else status, result.stderr)
                self.assertEqual("compare/main...release/version-v0.2.4?expand=1" in summary.read_text(), manual)
                for name, content in [("Cargo.toml", MANIFEST), ("Cargo.lock", LOCK)]:
                    self.assertEqual(git("-C", "origin", "show", f"main:{name}"), content.encode())
                    self.assertEqual(git("-C", "origin", "show", f"release/version-v0.2.4:{name}"),
                                     content.replace("0.2.1", "0.2.4", 2).encode())
