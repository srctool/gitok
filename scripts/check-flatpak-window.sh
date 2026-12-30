#!/usr/bin/env bash
# Exercise the installed application with its own runtime and manifest permissions.
set -euo pipefail
id=${1:?expected Flatpak app ID}
[[ $id == io.github.srctool.Gitok && -n ${DISPLAY:-} && -n ${DBUS_SESSION_BUS_ADDRESS:-} ]]
# The host and sandbox have separate /tmp mounts. Use a private, shared fixture.
root=$(mktemp -d "$HOME/gitok-flatpak.XXXXXXXX")
trap 'rm -rf "$root"' EXIT
repo="$root/test project"
git init -q "$repo"
unset GH_TOKEN GITHUB_TOKEN
echo "Checking Git access from $id"
timeout 45s flatpak run --user --command=flatpak-spawn "$id" \
    --host -- git -C "$repo" rev-parse --is-inside-work-tree | tee "$root/git.log"
grep -Fxq true "$root/git.log"
echo "Checking production window inside $id"
timeout 90s flatpak run --user \
    --env="XDG_CONFIG_HOME=$root/config" --env="XDG_DATA_HOME=$root/data" \
    --env="XDG_CACHE_HOME=$root/cache" "$id" --check-window "$repo" | tee "$root/window.log"
grep -Eq '^Window drawn\. Display server: .*X11' "$root/window.log"
echo "Verified Flatpak sandbox window on X11 and host Git access"
