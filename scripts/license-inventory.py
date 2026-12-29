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


def cargo(*args):
    return subprocess.check_output(
        ["cargo", *args, "--locked"], cwd=ROOT, encoding="utf-8"
    )


def production_tree(target):
    tree = cargo(
        "tree", "--offline", "-p", "gitok-app", "--features", "production",
        "--target", target, "--edges", "normal,no-proc-macro",
        "--prefix", "none", "--format", "{p}",
    )
    # Cargo dapat menambahkan jalur lokal atau penanda (*) setelah versi.
    result = set()
    for line in tree.splitlines():
        name, version, *_ = line.split()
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
    name, version = key
    return key == ("dispatch2", "0.3.1") or (
        name.startswith("objc2-") and version == "0.3.2"
    )


def notices(inventory_csv, packages, sources):
    index = ["Gitok third-party notices (draft)",
             "Production dependencies across all release targets.",
             "Source review is incomplete. See entries marked REVIEW.", ""]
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
                reference("Apache-2.0 option (standard text)", (ROOT / "LICENSE").read_bytes())
            elif status != "source-file":
                index.append(f"  REVIEW: {status}")
        if key[0] == "gpui-kit-assets":
            if key[1] == "1.1.0" and row["declared_license"] == "Apache-2.0":
                license_path = OUTPUT / "upstream/gpui-kit/LICENSE-APACHE"
                reference("Crate code (Apache-2.0)", license_path.read_bytes())
            else:
                index.append("  REVIEW: verify crate code separately from icons.")
        if key[0] in ("accesskit", "pathfinder_geometry") or key[0].startswith("accesskit_"):
            for name, header in source_headers(folder):
                reference(name, header)
        index.append("")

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
    parser.add_argument("--draft-notices", action="store_true",
                        help="Check inventory and build a draft under target/")
    args = parser.parse_args()
    packages, targets = production_packages()
    generated = inventory(packages, targets)
    for name, data in generated.items():
        path = OUTPUT / name
        if args.check or args.draft_notices:
            if not path.is_file() or path.read_bytes() != data:
                raise SystemExit(f"Outdated inventory: {name}")
        else:
            OUTPUT.mkdir(exist_ok=True)
            path.write_bytes(data)

    if args.check or args.draft_notices:
        sources = check_sources(generated["review.csv"].decode(), packages)
        if args.draft_notices:
            draft = notices(generated["cargo.csv"].decode(), packages, sources)
            output = ROOT / "target" / "THIRD-PARTY-NOTICES.draft.txt"
            output.parent.mkdir(exist_ok=True)
            output.write_bytes(draft)
            print(output)


if __name__ == "__main__":
    main()
