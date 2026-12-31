"""Uji pencatatan paket Linux tanpa menyalin pustaka dari mesin pengembang."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import appimage_libraries as libs


class RuntimeSources(unittest.TestCase):
    root = Path(__file__).resolve().parents[1]
    docs = root / "docs/licenses/upstream/type2-runtime"

    def test_manifest_covers_every_bundled_notice_and_relink_file(self):
        actual = {file.name: hashlib.sha256(file.read_bytes()).hexdigest()
                  for file in self.docs.iterdir() if file.name != "SHA256SUMS"}
        manifest = (self.docs / "SHA256SUMS").read_text().splitlines()
        self.assertEqual(actual, {name: digest for digest, name in map(str.split, manifest)})
        self.assertEqual(len(actual), len(manifest))

    def test_package_downloads_match_documented_runtime_and_archive_pins(self):
        script = (self.root / "scripts/package-linux.sh").read_text()
        sources = (self.docs / "SOURCES.txt").read_text().splitlines()
        revision = next(line.rsplit("/", 1)[1] for line in sources
                        if line.startswith("https://github.com/AppImage/type2-runtime/tree/"))
        self.assertIn(f"/AppImage/type2-runtime/tar.gz/{revision}", script)
        self.assertIn(sources[sources.index("runtime-x86_64 SHA-256") + 1], script)
        archives = (self.docs / "SOURCES.sha256").read_text().splitlines()
        downloads = [line.split()[1] for line in script.splitlines()
                     if line.startswith("download_source ")]
        self.assertEqual(sorted(downloads), sorted(line.split()[1] for line in archives))
        self.assertEqual(len(archives), 3)

    @unittest.skipUnless(shutil.which("sh") and shutil.which("sha256sum"), "requires sh and sha256sum")
    def test_corrupt_sources_rejected_before_extraction(self):
        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder) / "source archives"
            source.mkdir()
            for line in (self.docs / "SOURCES.sha256").read_text().splitlines():
                (source / line.split()[1]).write_bytes(b"wrong contents")
            dest = Path(folder) / "relink"
            result = subprocess.run(["sh", self.docs / "prepare-relink.sh", source, dest],
                                    capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("fuse-3.15.0.tar.xz", result.stdout + result.stderr)
            self.assertFalse(dest.exists())


class LibraryTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.dest = self.root / "usr/lib"
        self.dest.mkdir(parents=True)
        self.doc = self.root / "doc"
        self.common = self.root / "common"
        self.common.mkdir()
        self.result = self.root / "notices"
        self.first = self.root / "first.so.1"
        self.second = self.root / "second.so.2"
        self.first.write_bytes(b"library a")
        self.second.write_bytes(b"library b")
        self.notice = self.doc / "example/copyright"
        self.notice.parent.mkdir(parents=True)
        self.notice.write_bytes(b"Copyright Example")
        (self.common / "GPL-2").write_bytes(b"common terms")

    def test_ldd_ignores_system_libraries_and_preserves_spaces(self):
        listing = """linux-vdso.so (0xaaa)
libc.so.6 => /lib/libc.so.6 (0xbbb)
libfoo.so => /tmp/test with spaces/libfoo.so (0xccc)
 /lib64/ld-linux-x86-64.so.2 (0xddd)"""
        self.assertEqual(list(libs.dependencies(listing)), [Path("/tmp/test with spaces/libfoo.so")])
        with self.assertRaisesRegex(ValueError, "Cannot resolve"):
            list(libs.dependencies("libfoo.so => not found"))

    def test_merged_usr_and_multiarch_owner(self):
        def lookup(args, **_):
            if args[-1] == "/usr/lib/libtest.so":
                return subprocess.CompletedProcess(args, 0, "libtest:amd64: /usr/lib/libtest.so\n")
            return subprocess.CompletedProcess(args, 1, "")
        with patch.object(subprocess, "run", side_effect=lookup), \
                patch.object(subprocess, "check_output", return_value="1.2"):
            self.assertEqual(libs.package_for(Path("/lib/libtest.so")), ("libtest:amd64", "1.2"))

    def collect(self, listing):
        with patch.object(libs, "package_for", return_value=("example:amd64", "1.0")), \
                patch.object(subprocess, "check_output", side_effect=listing):
            libs.bundle(self.root / "gitok", self.dest, self.result, self.doc, self.common)

    def test_transitive_cycle_and_one_notice_per_package(self):
        self.collect([f"a => {self.first}", f"b => {self.second}", f"a => {self.first}"])
        self.assertEqual((self.dest / self.second.name).read_bytes(), b"library b")
        result = self.result.read_text()
        self.assertIn("second.so.2  example:amd64  1.0", result)
        self.assertEqual(result.count("Copyright Example"), 1)
        self.assertIn("common terms", result)
        self.assertNotIn(str(self.root), result)

    def test_unowned_or_unlicensed_library_stops_packaging(self):
        with patch.object(subprocess, "run", return_value=subprocess.CompletedProcess([], 1)):
            with self.assertRaisesRegex(ValueError, "No Debian package"):
                libs.package_for(self.first)
        self.notice.write_bytes(b"")
        with self.assertRaisesRegex(ValueError, "Missing notice"):
            self.collect([f"a => {self.first}"])

    def test_conflicting_sonames_stop_packaging(self):
        other = self.root / "other" / self.first.name
        other.parent.mkdir()
        other.write_bytes(b"different")
        with self.assertRaisesRegex(ValueError, "Conflicting"):
            self.collect([f"a => {self.first}\nb => {other}"])


if __name__ == "__main__":
    unittest.main()
