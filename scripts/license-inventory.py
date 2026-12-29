"""Inventaris dependensi normal Gitok production untuk target distribusi."""
import argparse
import csv
import io
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "docs" / "licenses"
TARGETS = (
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
)


# Berkas lengkap ditambahkan setelah rilis ini, bukan bagian dari paket Cargo.
OBJC2_FIX = "ee9a7ada2131f5944b8750428e265c15632f2a19"
OBJC2_BLOBS = {
    "LICENSE-MIT.txt": "ce8c4c17fd88f6cf5f3720c08fa685434e3cbcbb",
    "LICENSE-APACHE.txt": "367635181689ec6e1efadf43eaa48503acaf34a8",
    "LICENSE.txt": "e9ab3babc0d8602b83dccde8a462f8f3dc1e52ad",
}
OBJC2_MIT = {
    ("block2", "0.6.2"),
    ("objc2", "0.6.5"),
    ("objc2-encode", "4.1.0"),
    ("objc2-foundation", "0.3.2"),
}
OBJC2_APACHE = {
    ("dispatch2", "0.3.1"),
    ("objc2-app-kit", "0.3.2"),
    ("objc2-cloud-kit", "0.3.2"),
    ("objc2-core-data", "0.3.2"),
    ("objc2-core-foundation", "0.3.2"),
    ("objc2-core-graphics", "0.3.2"),
    ("objc2-core-image", "0.3.2"),
    ("objc2-core-services", "0.3.2"),
    ("objc2-core-text", "0.3.2"),
    ("objc2-core-video", "0.3.2"),
    ("objc2-metal", "0.3.2"),
    ("objc2-quartz-core", "0.3.2"),
    ("objc2-security", "0.3.2"),
    ("objc2-uniform-type-identifiers", "0.3.2"),
    ("objc2-user-notifications", "0.3.2"),
}


def check_syntaxes(folder, notice):
    # Koleksi GPUI memakai extra_newlines() dengan backend fancy.
    for path, expected in [
        (folder / "Cargo.toml.orig", "05fd02cefa13dad38b38ae61793fb6106b3756d1"),
        (folder / "generated/syntaxes-fancy-newlines.bin", "41f57099b64e492dfa9bf40ea9af74f624001440"),
        (folder / "generated/acknowledgements_full.bin", "5cd99fa2247948ec3327b9b3aa2dbb14eb96b244"),
        (notice, "c2becba5d68dc2294e2eb38a1d2a4200169330e5"),
    ]:
        if not path.is_file() or git_blob(path) != expected:
            raise SystemExit(f"Syntax data mismatch: {path}")


def check_objc2(folder):
    for name, expected in OBJC2_BLOBS.items():
        path = folder / name
        if not path.is_file() or git_blob(path) != expected:
            raise SystemExit(f"objc2 notice mismatch: {path}")


FRUITY_BLOBS = {
    "LICENSE-APACHE": "d645695673349e3947e8e5ae42332d0ac3164cd7",
    "LICENSE-MIT": "ae418b52dc21f383f4a78a6bada90dd2aa294899",
}


def check_fonts(binary, packages):
    """Cari salinan utuh font dari sumber dependensi dalam biner rilis."""
    suffixes = {".ttf", ".otf", ".ttc", ".otc", ".woff", ".woff2"}
    data = binary.read_bytes()
    if not data:
        raise SystemExit(f"Empty binary: {binary}")
    count = 0
    for package in packages.values():
        folder = Path(package["manifest_path"]).parent
        for path in folder.rglob("*"):
            if path.suffix.lower() not in suffixes or not path.is_file():
                continue
            count += 1
            font = path.read_bytes()
            if font and font in data:
                raise SystemExit(f"Review embedded font in {binary}: {path}")
    print(f"No exact matches for {count} dependency font files in {binary.name}")


def cargo(*args):
    return subprocess.check_output(
        ["cargo", *args, "--locked"], cwd=ROOT, encoding="utf-8"
    )


def production_tree(target):
    tree = cargo(
        "tree", "--offline", "-p", "gitok-app", "--features", "production",
        "--target", target, "--edges", "normal,no-proc-macro",
        "--prefix", "none", "--format", "{p}|{f}",
    )
    # Cargo dapat menambahkan jalur lokal atau penanda (*) setelah versi.
    result = set()
    for line in tree.splitlines():
        package, features = line.removesuffix(" (*)").rsplit("|", 1)
        name, version, *_ = package.split()
        if name == "two-face" and (version, features) != ("v0.4.5", "syntect-fancy"):
            raise SystemExit(f"Review syntax data for {target}: {line}")
        if not version.startswith("v"):
            raise ValueError(f"Unexpected cargo tree output: {line}")
        result.add((name, version[1:]))
    if not result:
        raise ValueError(f"Empty dependency tree: {target}")
    return result


def git_blob(path):
    return subprocess.check_output(
        ["git", "hash-object", "--no-filters", str(path)], cwd=ROOT, text=True
    ).strip()


def check_geometry(folder):
    expected = json.loads((OUTPUT / "pathfinder_geometry-0.5.1.json").read_bytes())
    actual = {
        path.relative_to(folder).as_posix(): git_blob(path)
        for path in (folder / "src").rglob("*.rs")
    }
    if not actual or actual != expected:
        raise SystemExit("Pathfinder geometry source mismatch")


def check_sources(review, packages):
    """Bandingkan bukti yang ditinjau manual dengan paket dan salinan lokal."""
    with (OUTPUT / "sources.csv").open(encoding="utf-8", newline="") as source:
        records = list(csv.DictReader(source))
    entries = list(csv.DictReader(io.StringIO(review)))
    if [(r["crate"], r["version"]) for r in records] != [
        (r["crate"], r["version"]) for r in entries
    ]:
        raise SystemExit("Review changed: update sources.csv")
    checked = {}
    sources = {}
    for row, record in zip(entries, records):
        key = (row["crate"], row["version"])
        revision = row["revision"]
        if not revision and key == ("mac", "0.1.1"):
            # Commit "Release 0.1.1." cocok dengan seluruh sumber paket.
            revision = "66afc663b68a65633ea165c742b5a9c6734581c2"
        folder = Path(packages[key]["manifest_path"]).parent
        status = record["status"]
        if status == "matched-source":
            if (key != ("pathfinder_geometry", "0.5.1")
                    or revision != "a5e98fac00f433fe2ff4b2135383d82491b8bfc5"):
                raise SystemExit(f"Unexpected alternate revision: {key}")
            revision = "1cd5966d3d7c3d395b6886d1ed63eb7b306f9be3"
            check_geometry(folder)
        if status == "upstream-fix" and key != ("seahash", "4.1.0"):
            raise SystemExit(f"Unexpected license correction: {key}")
        if not revision or record["revision"] != revision:
            raise SystemExit(f"Revision mismatch: {key}")
        sources[key] = (status, [])
        manifest = folder / "Cargo.toml.orig"
        if not manifest.exists():
            manifest = folder / "Cargo.toml"
        if git_blob(manifest) != record["manifest_blob"]:
            raise SystemExit(f"Manifest mismatch: {key}")
        if status == "no-root-file" and not record["files"] and key == ("mac", "0.1.1"):
            if git_blob(folder / "README.md") != "8669166f6ef2b0c7029cb2d5ba042ac885e20081":
                raise SystemExit("Unexpected mac 0.1.1 license declaration")
            continue
        if status not in ("summary", "source-file", "upstream-fix", "matched-source") or not record["files"]:
            raise SystemExit(f"Invalid license record: {key}")
        repo = row["repository"].rsplit("/", 1)[-1]
        for item in record["files"].split(";"):
            name, expected = item.split("@")
            if not name.startswith("LICENSE") or Path(name).name != name:
                raise SystemExit(f"Invalid license filename: {name}")
            path = OUTPUT / "upstream" / repo / name
            if path not in checked:
                checked[path] = git_blob(path) if path.is_file() else None
            if checked[path] != expected:
                raise SystemExit(f"License mismatch: {path}")
            sources[key][1].append(path)
    check_objc2(OUTPUT / "upstream/objc2")
    for name, expected in FRUITY_BLOBS.items():
        path = OUTPUT / "upstream/fruity" / name
        if not path.is_file() or git_blob(path) != expected:
            raise SystemExit(f"fruity notice mismatch: {path}")
    return sources


def production_packages():
    metadata = json.loads(
        cargo("metadata", "--format-version", "1", "--features", "gitok-app/production")
    )
    packages = {}
    for package in metadata["packages"]:
        key = (package["name"], package["version"])
        if key in packages:
            raise ValueError(f"Ambiguous Cargo package: {key}")
        packages[key] = package

    targets = {}
    for target in TARGETS:
        for key in production_tree(target):
            if packages[key]["id"] not in metadata["workspace_members"]:
                targets.setdefault(key, set()).add(target)

    return {key: packages[key] for key in targets}, targets


def inventory(packages, targets):
    output = io.StringIO()
    rows = csv.writer(output, lineterminator="\n")
    rows.writerow(["crate", "version", "declared_license", "root_license_files", *TARGETS])
    review = io.StringIO()
    pending = csv.writer(review, lineterminator="\n")
    pending.writerow(["crate", "version", "declared_license", "repository", "revision", "path_in_vcs"])
    lucide = None
    for key, platforms in sorted(targets.items()):
        package = packages[key]
        folder = Path(package["manifest_path"]).parent
        prefixes = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT")
        files = sorted(
            p.name for p in folder.iterdir()
            if p.is_file() and p.name.upper().startswith(prefixes)
        )
        rows.writerow([
            *key, package["license"] or "REVIEW", ";".join(files),
            *(int(t in platforms) for t in TARGETS),
        ])
        if not files:
            info = folder / ".cargo_vcs_info.json"
            vcs = json.loads(info.read_bytes()) if info.is_file() else {}
            revision = vcs.get("git", {}).get("sha1", "")
            pending.writerow([
                *key, package["license"] or "REVIEW", package["repository"],
                revision, vcs.get("path_in_vcs", ""),
            ])
        if key[0] == "gpui-kit-assets":
            if lucide is not None:
                raise ValueError("Multiple gpui-kit-assets versions")
            lucide = (folder / "LICENSE-LUCIDE").read_bytes()
    if ("two-face", "0.4.5") in packages:
        folder = Path(packages[("two-face", "0.4.5")]["manifest_path"]).parent
        check_syntaxes(folder, OUTPUT / "upstream/two-face/SYNTAXES.md")
    if ("gpui-kit-assets", "1.1.0") in packages:
        assets = Path(packages[("gpui-kit-assets", "1.1.0")]["manifest_path"]).parent
        if git_blob(assets / "Cargo.toml.orig") != "7af04bde12cf6df9d3486a9b14a56f2c20816e5a":
            raise SystemExit("Unexpected gpui-kit-assets manifest")
        if git_blob(assets / "LICENSE-LUCIDE") != "718bb3f0e44153809972abed31839375804bf652":
            raise SystemExit("Unexpected gpui-kit-assets icon notice")
        code_license = OUTPUT / "upstream/gpui-kit/LICENSE-APACHE"
        if git_blob(code_license) != "1e9e81e7dc6d9c0a7490c9c5debd67697284ee25":
            raise SystemExit("Unexpected gpui-kit-assets code notice")
    if not lucide:
        raise ValueError("Missing Lucide license")
    return {
        "cargo.csv": output.getvalue().encode(),
        "review.csv": review.getvalue().encode(),
        "LICENSE-LUCIDE": lucide,
    }


def source_headers(folder):
    """Pertahankan seluruh blok atribusi, termasuk kode turunan."""
    for path in sorted((folder / "src").rglob("*.rs")):
        lines = path.read_text(encoding="utf-8").splitlines()
        if not lines or not lines[0].startswith("//"):
            continue
        header = []
        for line in lines:
            if line and line != "//" and not line.startswith("// "):
                break
            header.append(line)
        if not any(line.startswith("// Copyright") for line in header):
            continue
        yield path.relative_to(folder).as_posix(), "\n".join(header).rstrip().encode()


def apache_option(key, status, declared):
    # Batasi ke deklarasi dan versi yang sudah diperiksa.
    if key == ("mac", "0.1.1"):
        return status == "no-root-file" and declared == "MIT/Apache-2.0"
    if status != "summary" or declared != "Zlib OR Apache-2.0 OR MIT":
        return False
    return key in OBJC2_APACHE


def notices(inventory_csv, packages, sources, *, draft=True):
    title = "Gitok third-party notices"
    index = [title + (" (draft)" if draft else ""),
             "Production dependencies across all release targets."]
    if draft:
        index.append("Source review is incomplete. See entries marked REVIEW.")
    index.append("")
    texts = {}

    def reference(name, data):
        if not data.strip() or b"\x00" in data:
            raise ValueError(f"Invalid notice: {name}")
        data.decode("utf-8")
        number = texts.setdefault(data, len(texts) + 1)
        index.append(f"  [{number}] {name}")

    for row in csv.DictReader(io.StringIO(inventory_csv)):
        key = (row["crate"], row["version"])
        package = packages[key]
        folder = Path(package["manifest_path"]).parent
        index.append(f"{key[0]} {key[1]} ({row['declared_license']})")
        if package["repository"]:
            index.append(f"  {package['repository']}")
        if row["root_license_files"]:
            for name in row["root_license_files"].split(";"):
                reference(name, (folder / name).read_bytes())
        else:
            status, paths = sources[key]
            for path in paths:
                reference(path.relative_to(OUTPUT).as_posix(), path.read_bytes())
            if status == "upstream-fix":
                index.append("  License added upstream in 3088c5c912b70b586d27bf553fbe964e025a2c89.")
            elif status == "matched-source":
                index.append("  Matching source tree: 1cd5966d3d7c3d395b6886d1ed63eb7b306f9be3.")
            elif apache_option(key, status, row["declared_license"]):
                if key in OBJC2_APACHE:
                    reference(f"Apache-2.0 option (objc2 {OBJC2_FIX})",
                              (OUTPUT / "upstream/objc2/LICENSE-APACHE.txt").read_bytes())
                else:
                    reference("Apache-2.0 option (standard text)", (ROOT / "LICENSE").read_bytes())
            elif status == "summary" and key in OBJC2_MIT and row["declared_license"] == "MIT":
                reference(f"MIT text added upstream in objc2 {OBJC2_FIX}",
                          (OUTPUT / "upstream/objc2/LICENSE-MIT.txt").read_bytes())
                reference("Historical objc2 repository notice (LICENSE.txt)",
                          (OUTPUT / "upstream/objc2/LICENSE.txt").read_bytes())
                if key == ("objc2-foundation", "0.3.2"):
                    index.append("  ns_string! derives from fruity by Nikolai Vazquez, "
                                 "Thom Chiovoloni and rodrimati1992.")
                    for name in FRUITY_BLOBS:
                        path = OUTPUT / "upstream/fruity" / name
                        reference(f"fruity/{name}", path.read_bytes())
                if draft:
                    index.append("  REVIEW: check earlier contributor notices (objc2 issue 826).")
                else:
                    index.append("  Attribution history: https://github.com/madsmtm/objc2/issues/826")
            elif status != "source-file":
                index.append(f"  REVIEW: {status}")
        if key[0] == "gpui-kit-assets":
            if key[1] == "1.1.0" and row["declared_license"] == "Apache-2.0":
                license_path = OUTPUT / "upstream/gpui-kit/LICENSE-APACHE"
                reference("Crate code (Apache-2.0)", license_path.read_bytes())
            else:
                index.append("  REVIEW: verify crate code separately from icons.")
        if key == ("two-face", "0.4.5"):
            path = OUTPUT / "upstream/two-face/SYNTAXES.md"
            reference("Embedded syntax acknowledgements (two-face 0.4.5)", path.read_bytes())
        if key[0] in ("accesskit", "pathfinder_geometry") or key[0].startswith("accesskit_"):
            for name, header in source_headers(folder):
                reference(name, header)
        index.append("")

    if not draft and any(line.startswith("  REVIEW:") for line in index):
        raise SystemExit("Unrecognized notice source. Run --draft-notices for details.")

    # Nomor mengacu ke isi yang sama persis, termasuk spasi dan akhir baris.
    result = bytearray("\n".join(index).encode())
    for data, number in texts.items():
        result.extend(f"\n===== [{number}] =====\n".encode())
        result.extend(data)
        result.extend(b"\n")
    return bytes(result)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Compare without writing")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--draft-notices", action="store_true",
                      help="Check inventory and build a draft under target/")
    mode.add_argument("--package-notices", type=Path, metavar="DIR",
                      help="Generate license files for a release package")
    parser.add_argument("--binary", type=Path, help="Release binary to inspect for fonts")
    args = parser.parse_args()
    if bool(args.package_notices) != bool(args.binary):
        parser.error("--package-notices and --binary must be used together")
    verify = args.check or args.draft_notices or args.package_notices
    packages, targets = production_packages()
    generated = inventory(packages, targets)
    for name, data in generated.items():
        path = OUTPUT / name
        if verify:
            if not path.is_file() or path.read_bytes() != data:
                raise SystemExit(f"Outdated inventory: {name}")
        else:
            OUTPUT.mkdir(exist_ok=True)
            path.write_bytes(data)

    if verify:
        sources = check_sources(generated["review.csv"].decode(), packages)
        if args.package_notices:
            check_fonts(args.binary, packages)
            release = notices(generated["cargo.csv"].decode(), packages, sources, draft=False)
            args.package_notices.mkdir(parents=True, exist_ok=True)
            (args.package_notices / "LICENSE").write_bytes((ROOT / "LICENSE").read_bytes())
            (args.package_notices / "THIRD-PARTY-NOTICES.txt").write_bytes(release)
        elif args.draft_notices:
            draft = notices(generated["cargo.csv"].decode(), packages, sources)
            output = ROOT / "target" / "THIRD-PARTY-NOTICES.draft.txt"
            output.parent.mkdir(exist_ok=True)
            output.write_bytes(draft)
            print(output)


if __name__ == "__main__":
    main()
