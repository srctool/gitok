"""Test window and Git evidence without installing Flatpak."""
from pathlib import Path
import subprocess
import tempfile
import unittest


class FlatpakWindow(unittest.TestCase):
    def simulate(self, git="true", window="Window drawn. Display server: X11.", status="0"):
        with tempfile.TemporaryDirectory(prefix="gitok window ") as home:
            root = Path(home)
            commands = {
                "timeout": 'shift; exec "$@"',
                "flatpak": """
[[ $1 == run && $2 == --user ]] || exit 8
if [[ $3 == --command=flatpak-spawn ]]; then
    [[ $5 == --host && $7 == git && -d $9/.git ]] || exit 9
    echo "$GIT_RESULT"
else
    [[ $6 == io.github.srctool.Gitok && $7 == --check-window && -d $8/.git ]] || exit 10
    echo "$DRAW_RESULT"
    exit "$DRAW_STATUS"
fi""",
            }
            for name, body in commands.items():
                path = root / name
                path.write_text("#!/bin/bash\nset -eu\n" + body + "\n")
                path.chmod(0o755)
            result = subprocess.run(
                ["bash", Path(__file__).with_name("check-flatpak-window.sh"), "io.github.srctool.Gitok"],
                env=dict(PATH=f"{root}:/usr/bin:/bin", HOME=home, DISPLAY=":99",
                         DBUS_SESSION_BUS_ADDRESS="test", GIT_RESULT=git,
                         DRAW_RESULT=window, DRAW_STATUS=status),
                text=True, capture_output=True)
            self.assertEqual(list(root.glob("gitok-flatpak.*")), [])
            return result

    def test_requires_host_git_and_drawn_x11_window(self):
        result = self.simulate()
        self.assertEqual(result.returncode, 0, result.stderr)
        for args in (dict(git="false"), dict(window=""), dict(window="Window drawn. Display server: Wayland."),
                     dict(status="1")):
            with self.subTest(args=args):
                self.assertNotEqual(self.simulate(**args).returncode, 0)
