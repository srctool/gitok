"""Exercise the exact privileged workflow script offline, without a checkout in CI recovery."""
import contextlib
import io
import json
import os
from pathlib import Path
import tempfile
import textwrap
import unittest
from unittest.mock import patch


WORKFLOW = Path(__file__).resolve().parents[1] / ".github/workflows/recover-ci.yml"
SCRIPT = textwrap.dedent(WORKFLOW.read_text().split("python3 - <<'PY'\n")[1].split("\n          PY")[0])
LOST = "The job was not acquired by Runner of type hosted even after multiple attempts"


class Recovery(unittest.TestCase):
    def setUp(self):
        self.run = dict(id=12, path=".github/workflows/ci.yml", head_sha="abc",
                        run_attempt=1, status="completed", conclusion="failure")
        self.jobs = [dict(id=7, name="App + Core + Window (macos-15)", conclusion="cancelled", steps=[])]
        self.messages = {7: [LOST]}

    def simulate(self, *, head="abc", changed=False, more=False):
        posts = []

        def github(args):
            client, method, path, *options = args
            self.assertEqual((client, method), ("gh", "api"))
            base = "repos/test/repo"
            run = base + "/actions/runs/12"
            if options:
                self.assertEqual((path, options), (run + "/rerun-failed-jobs", ["--method", "POST"]))
                posts.append(path)
                return b""
            if path == run:
                response = dict(self.run, run_attempt=self.run["run_attempt"] + int(changed))
            elif path == base + "/git/ref/heads/main":
                response = {"object": {"sha": head}}
            elif path == f"{run}/attempts/{self.run['run_attempt']}/jobs?per_page=100":
                response = dict(total_count=len(self.jobs) + int(more), jobs=self.jobs)
            elif path.startswith(base + "/check-runs/") and path.endswith("/annotations?per_page=100"):
                response = [dict(message=m, annotation_level="failure")
                            for m in self.messages.get(int(path.split("/")[-2]), [])]
            else:
                self.fail(path)
            return json.dumps(response).encode()

        with tempfile.TemporaryDirectory() as tmp:
            event = Path(tmp) / "event.json"
            event.write_text(json.dumps({"workflow_run": self.run}))
            env = dict(GITHUB_EVENT_PATH=str(event), GITHUB_REPOSITORY="test/repo")
            with patch.dict(os.environ, env, clear=True), patch("subprocess.check_output", github), \
                    patch("time.sleep") as sleep, contextlib.redirect_stdout(io.StringIO()):
                try:
                    exec(SCRIPT, {})
                except SystemExit as stop:
                    self.assertEqual(stop.code, 0)
                return len(posts), [call.args[0] for call in sleep.call_args_list]

    def test_backoff_stops_after_three_retries(self):
        for attempt, seconds in enumerate([60, 120, 240], start=1):
            self.run["run_attempt"] = attempt
            self.assertEqual(self.simulate(), (1, [seconds]))
        self.run["run_attempt"] = 4
        self.assertEqual(self.simulate(), (0, []))

    def test_cancelled_run_needs_explicit_infrastructure_evidence(self):
        self.run["conclusion"] = "cancelled"
        self.assertEqual(self.simulate(), (1, [60]))
        for messages in ([], ["The operation was canceled."], [LOST, "User cancelled"]):
            self.messages[7] = messages
            self.assertEqual(self.simulate(), (0, []))

    def test_no_retry_for_test_failure_or_incomplete_job_list(self):
        self.assertEqual(self.simulate(more=True), (0, []))
        self.jobs.append(dict(id=8, name="Core", conclusion="failure",
                              steps=[dict(name="Test", conclusion="failure")]))
        self.assertEqual(self.simulate(), (0, []))

    def test_recheck_main_and_attempt_before_retry(self):
        self.assertEqual(self.simulate(head="new"), (0, [60]))
        self.assertEqual(self.simulate(changed=True), (0, [60]))
        self.run["path"] = ".github/workflows/release.yml"
        self.assertEqual(self.simulate(), (0, []))
