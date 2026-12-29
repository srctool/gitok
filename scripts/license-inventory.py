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
    for row, record in zip(entries, records):
        key = (row["crate"], row["version"])
        revision = row["revision"]
        if not revision and key == ("mac", "0.1.1"):
            # Commit "Release 0.1.1." cocok dengan seluruh sumber paket.
            revision = "66afc663b68a65633ea165c742b5a9c6734581c2"
        if not revision or record["revision"] != revision:
            raise SystemExit(f"Revision mismatch: {key}")
        status = record["status"]
        if status == "revision-unavailable":
            if key != ("pathfinder_geometry", "0.5.1") or record["files"] or record["manifest_blob"]:
                raise SystemExit(f"Unexpected source evidence: {key}")
            continue
        folder = Path(packages[key]["manifest_path"]).parent
        manifest = folder / "Cargo.toml.orig"
        if not manifest.exists():
            manifest = folder / "Cargo.toml"
        if git_blob(manifest) != record["manifest_blob"]:
            raise SystemExit(f"Manifest mismatch: {key}")
        if status == "no-root-file" and not record["files"] and key in {
            ("mac", "0.1.1"), ("seahash", "4.1.0")
        }:
            continue
        if status not in ("summary", "source-file") or not record["files"]:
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


def inventory(check=False):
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
    if check:
        check_sources(review.getvalue(), packages)
    if not lucide:
        raise ValueError("Missing Lucide license")
    return {
        "cargo.csv": output.getvalue().encode(),
        "review.csv": review.getvalue().encode(),
        "LICENSE-LUCIDE": lucide,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Compare without writing")
    args = parser.parse_args()
    for name, data in inventory(args.check).items():
        path = OUTPUT / name
        if args.check:
            if not path.is_file() or path.read_bytes() != data:
                raise SystemExit(f"Outdated inventory: {name}")
        else:
            OUTPUT.mkdir(exist_ok=True)
            path.write_bytes(data)


if __name__ == "__main__":
    main()
