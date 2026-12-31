"""Exercise the relink verifier without requiring a Docker daemon or a mount."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import check_appimage_relink as relink


class RelinkTests(unittest.TestCase):
    version = "Gitok 0.2.4 (local.gitok)"

    def test_tool_pin_matches_packaging(self):
        script = Path(__file__).with_name("package-linux.sh").read_text()
        self.assertIn(relink.TOOL_SHA256 + '  $tool', script)

    def test_local_edit_refuses_changed_or_already_edited_sources(self):
        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder) / "fuse_lowlevel.c"
            anchor = "\treturn 0;\n\nerror_out:\n\tfuse_kern_unmount(mountpoint, fd);"
            for bad in ["unrelated", anchor + anchor]:
                source.write_text(bad)
                with self.assertRaises(ValueError):
                    relink.mark_mount(source)
                self.assertEqual(source.read_text(), bad)
            source.write_text(anchor)
            relink.mark_mount(source)
            self.assertEqual(source.read_text(), f'\tfputs("{relink.MARKER}\\n", stderr);\n' + anchor)
            with self.assertRaises(ValueError):
                relink.mark_mount(source)

    @patch.dict(os.environ, APPIMAGE_EXTRACT_AND_RUN="1")
    @patch("check_appimage_relink.subprocess.run")
    def test_mount_must_use_the_modified_library(self, run):
        for mounted in [False, True]:
            with self.subTest(mounted=mounted):
                output = subprocess.CompletedProcess([], 0, self.version + "\n",
                                                     relink.MARKER + "\n" if mounted else "")
                run.return_value = output
                relink.verify_launch("image", self.version, mounted=mounted)
                argv = run.call_args.args[0]
                self.assertEqual(argv, ["image", "--version"] if mounted else
                                 ["image", "--appimage-extract-and-run", "--version"])
                self.assertNotIn("APPIMAGE_EXTRACT_AND_RUN", run.call_args.kwargs["env"])
                self.assertTrue(run.call_args.kwargs["check"])
                with self.assertRaisesRegex(ValueError, "version"):
                    relink.verify_launch("image", "wrong version", mounted=mounted)
                with self.assertRaisesRegex(ValueError, "marker"):
                    relink.verify_launch("image", self.version, mounted=not mounted)

    @patch("check_appimage_relink.platform.system", return_value="Darwin")
    @patch("check_appimage_relink.subprocess.run")
    def test_host_guard_precedes_running_any_package(self, run, _host):
        with self.assertRaisesRegex(ValueError, "Linux x86-64"):
            relink.verify_package(None, None, "0.2.4", None)
        run.assert_not_called()


if __name__ == "__main__":
    unittest.main()
