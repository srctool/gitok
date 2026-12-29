"""Tes generator pemberitahuan tanpa akses jaringan."""
from pathlib import Path
from unittest.mock import patch
import runpy
import tempfile
import unittest


inventory = runpy.run_path(str(Path(__file__).with_name("license-inventory.py")))
notices = inventory["notices"]
HEADER = "crate,version,declared_license,root_license_files\n"


class NoticeTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        self.package = {"manifest_path": self.folder / "Cargo.toml", "repository": None}

    def test_identical_bytes_share_one_reference_but_distinct_text_survives(self):
        text = "Copyright Zoë\r\n".encode()
        (self.folder / "LICENSE").write_bytes(text)
        (self.folder / "COPYING").write_bytes(text)
        (self.folder / "NOTICE").write_bytes(text.replace(b"\r", b""))
        rows = HEADER + "a,1,MIT,LICENSE\nb,2,MIT,COPYING;NOTICE\n"
        packages = {("a", "1"): self.package, ("b", "2"): self.package}
        result = notices(rows, packages, {})
        self.assertEqual(result.count(text), 1)
        self.assertIn(b"[1] LICENSE", result)
        self.assertIn(b"[1] COPYING", result)
        self.assertIn(b"[2] NOTICE", result)
        self.assertNotIn(str(self.folder).encode(), result)

    def test_missing_evidence_is_visible(self):
        key = ("mac", "0.1.2")
        rows = HEADER + "mac,0.1.2,MIT/Apache-2.0,\n"
        result = notices(rows, {key: self.package}, {key: ("no-root-file", [])})
        self.assertIn(b"REVIEW: no-root-file", result)

    def test_apache_option_requires_reviewed_declaration(self):
        for name, version, status, declared, allowed in [
            ("mac", "0.1.1", "no-root-file", "MIT/Apache-2.0", True),
            ("dispatch2", "0.3.1", "summary", "Zlib OR Apache-2.0 OR MIT", True),
            ("objc2-app-kit", "0.3.2", "summary", "Zlib OR Apache-2.0 OR MIT", True),
            ("objc2-app-kit", "0.3.3", "summary", "Zlib OR Apache-2.0 OR MIT", False),
            ("objc2-foundation", "0.3.2", "summary", "MIT", False),
        ]:
            with self.subTest(name=name, version=version):
                key = (name, version)
                rows = HEADER + f"{name},{version},{declared},\n"
                result = notices(rows, {key: self.package}, {key: (status, [])})
                self.assertEqual(b"Apache-2.0 option" in result, allowed)
                self.assertEqual(b"REVIEW:" in result, not allowed)

    def test_objc2_later_and_historical_notices_keep_review_open(self):
        for key in inventory["OBJC2_MIT"]:
            with self.subTest(key=key):
                rows = HEADER + f"{key[0]},{key[1]},MIT,\n"
                draft = notices(rows, {key: self.package}, {key: ("summary", [])})
                self.assertIn(b"Copyright 2026 Mads Marquart", draft)
                self.assertIn(b"Copyright (c) Steven Sheldon", draft)
                self.assertIn(b"REVIEW: check earlier contributor notices", draft)
                self.assertNotIn(b"Apache-2.0 option", draft)

    def test_unknown_objc2_crates_do_not_inherit_the_reviewed_options(self):
        for key, declared in [
            (("objc2", "0.6.6"), "MIT"),
            (("objc2-unknown", "0.3.2"), "Zlib OR Apache-2.0 OR MIT"),
        ]:
            rows = HEADER + f"{key[0]},{key[1]},{declared},\n"
            draft = notices(rows, {key: self.package}, {key: ("summary", [])})
            self.assertIn(b"REVIEW: summary", draft)
            self.assertNotIn(b"Copyright", draft)
            self.assertNotIn(b"Apache-2.0 option", draft)

    def test_objc2_notice_integrity(self):
        source = inventory["OUTPUT"] / "upstream/objc2"
        for name in inventory["OBJC2_BLOBS"]:
            (self.folder / name).write_bytes((source / name).read_bytes())
        check = inventory["check_objc2"]
        check(self.folder)
        for name in inventory["OBJC2_BLOBS"]:
            with self.subTest(name=name):
                path = self.folder / name
                path.write_bytes(b"changed")
                with self.assertRaisesRegex(SystemExit, "notice mismatch"):
                    check(self.folder)
                path.write_bytes((source / name).read_bytes())

    def test_syntax_collection_is_distinct_from_the_crate_license(self):
        (self.folder / "LICENSE").write_bytes(b"Crate license")
        key = ("two-face", "0.4.5")
        draft = notices(HEADER + "two-face,0.4.5,MIT,LICENSE\n", {key: self.package}, {})
        self.assertIn(b"Crate license", draft)
        self.assertEqual(draft.count(b"<summary>syntaxes/"), 63)
        self.assertNotIn(b"\n# Themes\n", draft)

    def test_unknown_syntax_features_or_version_require_review(self):
        tree = inventory["production_tree"]
        for line in ["two-face v0.4.5|syntect-onig", "two-face v0.5.0|syntect-fancy"]:
            with patch.dict(tree.__globals__, cargo=lambda *args: line):
                with self.assertRaisesRegex(SystemExit, "Review syntax data"):
                    tree("test-target")

    def test_assets_keep_code_and_icon_notices_separate(self):
        (self.folder / "LICENSE-LUCIDE").write_bytes(b"Icon attribution")
        for version in ["1.1.0", "1.2.0"]:
            key = ("gpui-kit-assets", version)
            rows = HEADER + f"gpui-kit-assets,{version},Apache-2.0,LICENSE-LUCIDE\n"
            result = notices(rows, {key: self.package}, {})
            self.assertIn(b"Icon attribution", result)
            self.assertEqual(b"Crate code (Apache-2.0)" in result, version == "1.1.0")
            self.assertEqual(b"REVIEW:" in result, version != "1.1.0")

    def test_geometry_header_can_start_with_a_filename(self):
        folder = self.folder / "src"
        folder.mkdir()
        (folder / "vector.rs").write_text(
            "// vector.rs\n//\n// Copyright 2019 Example\n\n//! API docs", encoding="utf-8"
        )
        key = ("pathfinder_geometry", "0.5.1")
        rows = HEADER + "pathfinder_geometry,0.5.1,MIT/Apache-2.0,\n"
        result = notices(rows, {key: self.package}, {key: ("matched-source", [])})
        self.assertIn(b"Copyright 2019 Example", result)
        self.assertNotIn(b"API docs", result)

    def test_source_attribution_stops_before_code(self):
        folder = self.folder / "src"
        folder.mkdir()
        (folder / "lib.rs").write_text(
            "// Copyright 2021 Example\n\n// Derived from kurbo.\n\nfn private() {}",
            encoding="utf-8",
        )
        rows = HEADER + "accesskit,1,MIT,\n"
        key = ("accesskit", "1")
        result = notices(rows, {key: self.package}, {key: ("no-root-file", [])})
        self.assertIn(b"// Derived from kurbo.", result)
        self.assertNotIn(b"fn private", result)

    def test_package_includes_historical_and_fruity_credits(self):
        key = ("objc2-foundation", "0.3.2")
        rows = HEADER + "objc2-foundation,0.3.2,MIT,\n"
        result = notices(rows, {key: self.package}, {key: ("summary", [])}, draft=False)
        for text in (b"Nikolai Vazquez", b"Thom Chiovoloni", b"rodrimati1992",
                     b"Steven Sheldon", b"Mads Marquart", b"objc2/issues/826"):
            self.assertIn(text, result)
        self.assertNotIn(b"(draft)", result)

    def test_unknown_review_cannot_be_packaged(self):
        key = ("objc2", "0.7.0")
        with self.assertRaisesRegex(SystemExit, "Unrecognized"):
            notices(HEADER + "objc2,0.7.0,MIT,\n", {key: self.package},
                    {key: ("summary", [])}, draft=False)

    def test_font_scan_catches_whole_files(self):
        (self.folder / "test.TTF").write_bytes(b"font-data")
        program = self.folder / "gitok"
        program.write_bytes(b"prefix-font-data-suffix")
        with self.assertRaisesRegex(SystemExit, "embedded font"):
            inventory["check_fonts"](program, {("example", "1"): self.package})

    def test_invalid_notice_stops_generation(self):
        for data in [b"", b"  ", b"text\0", b"\xff"]:
            with self.subTest(data=data), self.assertRaises(ValueError):
                (self.folder / "LICENSE").write_bytes(data)
                notices(HEADER + "a,1,MIT,LICENSE\n", {("a", "1"): self.package}, {})


if __name__ == "__main__":
    unittest.main()
