"""Run the host guard and package selection with a fake Docker executable."""
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


class LinuxRollback(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="gitok rollback ")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.script = self.root / "scripts/ci-linux-rollback.sh"
        self.script.parent.mkdir()
        shutil.copyfile(Path(__file__).with_name(self.script.name), self.script)
        self.dist = self.root / "dist"
        self.dist.mkdir()
        for version in ["0.2.1", "0.2.2"]:
            for suffix in ["linux-amd64.deb", "linux-x86_64.rpm"]:
                (self.dist / f"Gitok-{version}-{suffix}").touch()
        fake = self.root / "docker"
        fake.write_text("""#!/bin/bash
set -e
printf '%s\\n' "$@" >> "$LOG"
cat > "$LOG.container"
bash -n "$LOG.container"
exit "$FAKE_STATUS"
""")
        fake.chmod(0o755)
        self.log = self.root / "log"
        self.env = dict(PATH=f"{self.root}:/usr/bin:/bin", RUNNER_OS="Linux",
                        RUNNER_ENVIRONMENT="github-hosted", GITHUB_EVENT_NAME="workflow_dispatch",
                        GITHUB_REF="refs/heads/main", FAKE_STATUS="0", LOG=str(self.log))

    def simulate(self, old="0.2.1", new="0.2.2", **changes):
        self.log.write_text("")
        result = subprocess.run(["bash", self.script, old, new], cwd=self.root,
                                env=dict(self.env, **changes), capture_output=True, text=True)
        return result.returncode, self.log.read_text().splitlines()

    def test_only_hosted_manual_main_accepts_two_distinct_versions(self):
        for key, value in (("RUNNER_OS", "Windows"), ("RUNNER_ENVIRONMENT", "self-hosted"),
                           ("GITHUB_EVENT_NAME", "push"), ("GITHUB_REF", "refs/tags/v0.2.1"),
                           ("old", "../path"), ("new", "0.2.1")):
            with self.subTest(key=key):
                self.assertEqual(self.simulate(**{key: value}), (1, []))

    def test_containers_get_only_the_expected_pair_read_only(self):
        status, args = self.simulate()
        self.assertEqual(status, 0)
        self.assertEqual(args.count("run"), 2)
        self.assertEqual(args.count("--rm"), 2)
        self.assertEqual(args.count("--mount"), 4)
        mounts = [v for v in args if v.startswith("type=bind,")]
        self.assertEqual(mounts, [
            f"type=bind,src={self.dist}/Gitok-{version}-{suffix},dst=/{dest}.{suffix[-3:]},readonly"
            for suffix in ("linux-amd64.deb", "linux-x86_64.rpm")
            for version, dest in [("0.2.1", "previous"), ("0.2.2", "candidate")]])
        self.assertEqual(sum("@sha256:" in v for v in args), 2)

    def test_minimal_ubuntu_restores_gitok_notices_before_install(self):
        self.assertEqual(self.simulate()[0], 0)
        script = self.log.with_suffix(".container").read_text()
        setup, checks = script.split("install /previous.deb", 1)
        self.assertIn("/etc/dpkg/dpkg.cfg.d/zz-gitok-notices", setup)
        for name in ("LICENSE", "THIRD-PARTY-NOTICES.txt"):
            self.assertIn(f"path-include=/usr/share/doc/gitok/{name}", setup)
            self.assertIn(f'"$notices/{name}"', checks)

    def test_missing_or_linked_package_and_failed_installs_stop_the_run(self):
        status, args = self.simulate(FAKE_STATUS="9")
        self.assertEqual((status, args.count("run")), (9, 1))
        path = self.dist / "Gitok-0.2.1-linux-amd64.deb"
        path.unlink()
        self.assertEqual(self.simulate(), (1, []))
        path.symlink_to(self.script)
        self.assertEqual(self.simulate(), (1, []))
