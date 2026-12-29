"""Uji batas simulasi ZIP dengan berkas lokal dan keluaran program tiruan."""

from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile


exercise = runpy.run_path(str(Path(__file__).with_name("check-rollback.py")))["exercise"]


class RollbackTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.stage = self.root / "test root"
        self.stage.mkdir()

    def package(self, version, *, marker=True, data=False, channel="Gitok"):
        path = self.root / f"Gitok-{version}-windows-x64-portable.zip"
        with ZipFile(path, "w") as archive:
            archive.writestr("Gitok.exe", f"{channel} {version} (local.gitok)\n")
            archive.writestr("LICENSE", b"x" * 2048)
            if marker:
                archive.writestr("portable", b"")
            if data:
                archive.writestr("data/settings.json", "{}")
        return path

    def simulate(self, old, new):
        def read_version(command, **kwargs):
            return command[0].read_text()

        with patch("sys.platform", "win32"), redirect_stdout(StringIO()), patch(
            "subprocess.check_output", side_effect=read_version
        ):
            exercise(self.stage, old, new, portable=True)

    def test_portable_keeps_settings_and_backup(self):
        self.simulate(self.package("0.9.0"), self.package("0.10.0"))
        for name in ["settings.json", "settings.json.bak"]:
            original = (self.stage / "settings-backup" / name).read_bytes()
            for folder in ["Gitok", "replaced"]:
                self.assertEqual((self.stage / folder / "data" / name).read_bytes(), original)

    def test_candidate_must_be_newer(self):
        with self.assertRaisesRegex(ValueError, "newer"):
            self.simulate(self.package("1.0.0"), self.package("1.0.0"))

    def test_candidate_must_be_production(self):
        with self.assertRaisesRegex(ValueError, "production version"):
            self.simulate(self.package("0.1.0"), self.package("0.2.0", channel="Gitok Dev"))

    def test_missing_marker_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "portable marker"):
            self.simulate(self.package("0.1.0"), self.package("0.2.0", marker=False))

    def test_candidate_must_not_ship_settings(self):
        with self.assertRaisesRegex(ValueError, "user data"):
            self.simulate(self.package("0.1.0"), self.package("0.2.0", data=True))
