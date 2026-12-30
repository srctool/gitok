#!/usr/bin/env bash
# Hanya pada checkout sementara runner. Jangan pernah unggah paket uji ini.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ ${GITHUB_ACTIONS:-} == true && ${GITHUB_EVENT_NAME:-} == workflow_dispatch && ${GITHUB_REF:-} == refs/heads/main ]]
old=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
IFS=. read -r major minor patch <<< "$old"
new="$major.$minor.$((patch + 1))"
python scripts/release-version.py "v$new"

verify() {
    python scripts/check-rollback.py "dist/Gitok-$old-$1" "dist/Gitok-$new-$1" "${@:2}"
}

case "$RUNNER_OS" in
    macOS)
        ./scripts/package-macos.sh
        verify macos-universal.zip
        ;;
    Windows)
        pwsh -NoProfile -File scripts/package-windows.ps1
        verify windows-x64.zip
        verify windows-x64-portable.zip --portable
        pwsh -NoProfile -File scripts/ci-windows-rollback.ps1 -OldVersion "$old" -NewVersion "$new"
        ;;
    Linux)
        ./scripts/package-linux.sh
        verify linux-x86_64.tar.gz
        bash scripts/ci-linux-rollback.sh "$old" "$new"
        ;;
    *) exit 1 ;;
esac
