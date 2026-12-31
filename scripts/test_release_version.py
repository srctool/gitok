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
            f"actions/workflows/ci.yml/runs?branch=main&head_sha={SHA}&status=success&per_page=100":
                {"workflow_runs": [{"html_url": "https://github.com/example",
                                    "head_sha": SHA, "head_branch": "main",
                                    "event": "push", "conclusion": "success"}]},
            "actions/secrets?per_page=100": {
                "total_count": 5, "secrets": [{"name": name} for name in release.SIGNING]},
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

    def test_push_and_dispatch_both_run_full_ci(self):
        log = self.run_check()
        run = next(v for v in self.responses.values() if "workflow_runs" in v)["workflow_runs"][0]
        run["event"] = "workflow_dispatch"
        self.assertIn("Passed CI", self.run_check())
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


class VersionSync(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.summary = self.root / "summary"
        self.summary.touch()
        self.requests = self.root / "requests"
        self.requests.touch()
        self.env = dict(HOME=tmp.name, PATH=tmp.name + os.pathsep + os.environ["PATH"],
                        GIT_ALLOW_PROTOCOL="file", GIT_CONFIG_NOSYSTEM="1",
                        GIT_AUTHOR_NAME="test", GIT_AUTHOR_EMAIL="test@example.org",
                        GIT_COMMITTER_NAME="test", GIT_COMMITTER_EMAIL="test@example.org",
                        GITHUB_SERVER_URL="https://github.com", GITHUB_REPOSITORY="srctool/gitok",
                        GITHUB_STEP_SUMMARY=str(self.summary), GITHUB_REF_NAME="v0.2.4",
                        GITHUB_REF_TYPE="tag", REQUESTS=str(self.requests))
        gh = self.root / "gh"
        gh.write_text(f"#!{sys.executable}\n" + """
import json, os, sys
args = sys.argv[1:]
if args[:3] == ['api', '--hostname', 'github.com']:
    if args[3] == 'repos/srctool/gitok/commits/v0.2.4':
        print(json.dumps(dict(sha=os.getenv("ACTUAL_SHA", os.environ["RELEASE_SHA"]))))
    elif args[3] == 'repos/srctool/gitok/releases/tags/v0.2.4':
        print(json.dumps(dict(tag_name="v0.2.4", draft="DRAFT" in os.environ,
                              prerelease="PRE" in os.environ,
                              assets=[] if "EMPTY" in os.environ else
                              [dict(name="Gitok-0.2.4-linux-x86_64.tar.gz",
                                    state="uploaded", size=10)])))
    else:
        sys.exit(2)
elif args == ['workflow', 'run', 'ci.yml', '--ref', 'main']:
    if "FAIL_DISPATCH" in os.environ:
        sys.exit(1)
    with open(os.environ['REQUESTS'], 'a') as f:
        print('ci', file=f)
elif args[:2] == ['run', 'list']:
    print(int(bool(os.stat(os.environ['REQUESTS']).st_size)))
else:
    sys.exit(2)
""")
        gh.chmod(0o755)
        self.git("init", "--bare", "-b", "main", "origin")
        self.git("clone", "origin", "source")
        source = self.root / "source"
        (source / "scripts").mkdir()
        for script in ["release-version.py", "sync-release-version.sh"]:
            shutil.copy(ROOT / "scripts" / script, source / "scripts")
        (source / "Cargo.toml").write_bytes(MANIFEST.encode())
        (source / "Cargo.lock").write_bytes(LOCK.encode())
        self.git("-C", "source", "add", ".")
        self.git("-C", "source", "commit", "-m", "initial")
        self.git("-C", "source", "tag", "v0.2.4")
        self.git("-C", "source", "push", "--tags", "origin", "main")
        self.env["RELEASE_SHA"] = self.remote("rev-parse", "main").decode().strip()

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.root, env=self.env, stderr=subprocess.PIPE)

    def remote(self, *args):
        return self.git("-C", "origin", *args)

    def run_sync(self, success=True, advance=None, **extra):
        checkout = Path(tempfile.mkdtemp(dir=self.root))
        self.git("clone", "origin", str(checkout))
        if advance:
            advance()
        result = subprocess.run(["bash", "scripts/sync-release-version.sh"], cwd=checkout,
                                env=dict(self.env, **extra), capture_output=True, text=True)
        self.assertEqual(result.returncode == 0, success, result.stdout + result.stderr)

    def test_only_cargo_changes_and_retry_is_idempotent(self):
        self.run_sync()
        synced = self.remote("rev-parse", "main")
        self.run_sync()
        self.assertEqual(self.remote("rev-parse", "main"), synced)
        self.assertEqual(self.remote("rev-parse", "main^"), self.remote("rev-parse", "v0.2.4"))
        self.assertEqual(self.remote("diff", "--name-only", "v0.2.4", "main"), b"Cargo.lock\nCargo.toml\n")
        for name, original in [("Cargo.toml", MANIFEST), ("Cargo.lock", LOCK)]:
            self.assertEqual(self.remote("show", f"main:{name}"), original.replace("0.2.1", "0.2.4", 2).encode())
        self.assertEqual(self.requests.read_text(), "ci\n")

    def test_publication_and_original_tag_required(self):
        for key in ("DRAFT", "PRE", "EMPTY", "ACTUAL_SHA", "GITHUB_REF_TYPE",
                    "GITHUB_REF_NAME", "GITHUB_REPOSITORY", "RELEASE_SHA"):
            with self.subTest(key=key):
                self.run_sync(success=False, **{key: "invalid"})
        self.assertEqual(self.remote("rev-parse", "main"), self.remote("rev-parse", "v0.2.4"))
        self.assertEqual(self.requests.read_text(), "")

    def test_retry_recovers_dispatch_without_a_second_commit(self):
        self.run_sync(success=False, FAIL_DISPATCH="1")
        synced = self.remote("rev-parse", "main")
        self.run_sync()
        self.assertEqual(self.remote("rev-parse", "main"), synced)
        self.assertEqual(self.requests.read_text(), "ci\n")

    def test_racing_push_preserves_work_and_never_downgrades(self):
        def advance(version):
            source = self.root / "source"
            (source / "new").write_text("other work")
            for name, original in [("Cargo.toml", MANIFEST), ("Cargo.lock", LOCK)]:
                (source / name).write_bytes(original.replace("0.2.1", version, 2).encode())
            self.git("-C", "source", "add", ".")
            self.git("-C", "source", "commit", "-m", "other work")
            self.git("-C", "source", "push", "origin", "main")

        self.run_sync(advance=lambda: advance("0.2.2"))
        self.assertEqual(self.remote("show", "main:new"), b"other work")
        self.assertIn(b'0.2.4', self.remote("show", "main:Cargo.toml"))
        self.git("-C", "source", "pull", "--ff-only", "origin", "main")
        advance("0.2.10")
        self.run_sync()
        self.assertIn(b'0.2.10', self.remote("show", "main:Cargo.toml"))
        self.assertEqual(self.requests.read_text(), "ci\n")

    def test_protected_main_offers_review_without_force(self):
        hook = self.root / "origin/hooks/update"
        hook.write_text('#!/bin/sh\ntest "$1" != refs/heads/main\n')
        hook.chmod(0o755)
        self.run_sync(success=False)
        self.assertEqual(self.remote("rev-parse", "main"), self.remote("rev-parse", "v0.2.4"))
        self.summary.write_text("")
        self.run_sync(success=False)
        self.assertIn("compare/main...release/version-v0.2.4?expand=1", self.summary.read_text())
        self.assertIn(b'0.2.4', self.remote("show", "release/version-v0.2.4:Cargo.toml"))
        self.assertEqual(self.requests.read_text(), "")
