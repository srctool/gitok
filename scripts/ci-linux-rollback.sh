#!/usr/bin/env bash
# Only local, trusted packages in a disposable hosted runner. Never install on the host.
set -euo pipefail
[[ ${RUNNER_ENVIRONMENT:-} == github-hosted && ${RUNNER_OS:-} == Linux &&
   ${GITHUB_EVENT_NAME:-} == workflow_dispatch && ${GITHUB_REF:-} == refs/heads/main ]] || exit 1
cd "$(dirname "$0")/.."
old=${1:?previous version}
new=${2:?next version}
for version in "$old" "$new"; do
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
done
[[ $old != "$new" ]] || exit 1

verify_pair() {
    local image=$1 suffix=$2 previous candidate
    previous="$PWD/dist/Gitok-$old-$suffix"
    candidate="$PWD/dist/Gitok-$new-$suffix"
    [[ -f $previous && -f $candidate && ! -L $previous && ! -L $candidate ]] || return 1
    docker run --rm -i --platform linux/amd64 \
        --mount "type=bind,src=$previous,dst=/previous.${suffix##*.},readonly" \
        --mount "type=bind,src=$candidate,dst=/candidate.${suffix##*.},readonly" \
        "$image" /bin/bash -s -- "${suffix##*.}" "$old" "$new" <<'CONTAINER'
set -Eeuo pipefail
format=$1 old=$2 new=$3
trap 'echo "$format rollback test failed at container line $LINENO: $BASH_COMMAND" >&2' ERR
[[ ! -e /usr/bin/gitok ]]
case "$format" in
    deb)
        export DEBIAN_FRONTEND=noninteractive
        # The minimal Ubuntu image excludes /usr/share/doc/* by default.
        # Restore only Gitok's notices for this disposable desktop install test.
        printf '%s\n' 'path-include=/usr/share/doc/gitok' \
            'path-include=/usr/share/doc/gitok/LICENSE' \
            'path-include=/usr/share/doc/gitok/THIRD-PARTY-NOTICES.txt' \
            > /etc/dpkg/dpkg.cfg.d/zz-gitok-notices
        apt-get -q update
        apt-get -qy --no-install-recommends install /previous.deb
        notices=/usr/share/doc/gitok
        ;;
    rpm)
        dnf -y --setopt=install_weak_deps=False install /previous.rpm
        notices=/usr/share/licenses/gitok
        ;;
    *) exit 1 ;;
esac

export HOME=/tmp/gitok-test
export XDG_CONFIG_HOME="$HOME/.config"
settings="$XDG_CONFIG_HOME/gitok"
mkdir -p "$settings"
printf '%s\n' '{"split_diff":true}' > "$settings/settings.json"
printf '%s\n' '{"split_diff":false}' > "$settings/settings.json.bak"
sha256sum "$settings/settings.json" "$settings/settings.json.bak" > /tmp/expected.sha256
desktop=/usr/share/applications/local.gitok.desktop
icon=/usr/share/icons/hicolor/512x512/apps/local.gitok.png

verify_installed() {
    local version=$1 artifact
    if [[ $format == deb ]]; then
        [[ $(dpkg-query -W -f='${Status} ${Version} ${Architecture}' gitok) == "install ok installed $version amd64" ]]
    else
        [[ $(rpm -q --qf '%{VERSION} %{ARCH}' gitok) == "$version x86_64" ]]
    fi
    [[ $(/usr/bin/gitok --version) == "Gitok $version (local.gitok)" ]]
    git --version
    grep -Fxq 'Exec=gitok %F' "$desktop"
    grep -Fxq 'Icon=local.gitok' "$desktop"
    for artifact in "$icon" "$notices/LICENSE" "$notices/THIRD-PARTY-NOTICES.txt"; do
        if [[ ! -s $artifact ]]; then
            echo "Missing or empty file in $format $version: $artifact" >&2
            exit 1
        fi
    done
    sha256sum --check /tmp/expected.sha256
}

verify_installed "$old"
if [[ $format == deb ]]; then
    apt-get -qy --no-install-recommends install /candidate.deb
    verify_installed "$new"
    apt-get -qy --no-install-recommends --allow-downgrades install /previous.deb
    verify_installed "$old"
    apt-get -qy purge gitok
else
    dnf -y --setopt=install_weak_deps=False install /candidate.rpm
    verify_installed "$new"
    dnf -y downgrade /previous.rpm
    verify_installed "$old"
    dnf -y remove gitok
fi
[[ ! -e /usr/bin/gitok && ! -e $desktop && ! -e $icon ]]
sha256sum --check /tmp/expected.sha256
echo "Verified $format install, upgrade, rollback and removal: $old -> $new -> $old"
CONTAINER
}

verify_pair ubuntu:24.04@sha256:2cdbdced2e493da98397988c0b9d4da21e8d4e4294a9bda51ee17d2df95e246a linux-amd64.deb
verify_pair registry.fedoraproject.org/fedora:44@sha256:67ec57fdbbb4e3d22d3aa1949af9fcc7bc3eef4d6526c2d0ae1bcf36019f3c87 linux-x86_64.rpm
