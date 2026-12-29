#!/usr/bin/env bash
# Jalankan di runner CI setelah tes Git bawaan. Jangan ubah Git sistem.
set -euo pipefail
root=$(mktemp -d)
version=2.38.0
case "${RUNNER_OS:?}" in
  Windows)
    # Checksum dari rilis Git for Windows v2.38.0.windows.1.
    archive="MinGit-$version-64-bit.zip"
    curl -fsSL --retry 3 "https://github.com/git-for-windows/git/releases/download/v$version.windows.1/$archive" -o "$root/$archive"
    (cd "$root" && echo "52c9b2a4b10a0a25b1be9466f60a5d5ca5330d5eb8c1661a8fac4bf2677a0e46  $archive" | sha256sum -c -)
    # Gunakan bsdtar bawaan Windows, karena Git Bash tidak menyertakan unzip.
    (cd "$root" && mkdir git && /c/Windows/System32/tar.exe -xf "$archive" -C git)
    # MinGit tidak menyertakan LFS dan OpenSSH. Temukan alat milik runner
    # sebelum MinGit menjadi Git pertama di PATH.
    lfs=$(command -v git-lfs)
    keygen=$(command -v ssh-keygen)
    helpers=$(cygpath -wp "$(dirname "$lfs"):$(dirname "$keygen")")
    export GITOK_TEST_MINGIT_HELPERS="$helpers"
    export PATH="$root/git/cmd:$PATH"
    ;;
  Linux|macOS)
    # Checksum dari kernel.org/pub/software/scm/git/sha256sums.asc.
    archive="git-$version.tar.xz"
    curl -fsSL --retry 3 "https://www.kernel.org/pub/software/scm/git/$archive" -o "$root/$archive"
    (cd "$root" && echo "923eade26b1814de78d06bda8e0a9f5da8b7c4b304b3f9050ffb464f0310320a  $archive" | shasum -a 256 -c -)
    tar -xf "$root/$archive" -C "$root"
    make -s -C "$root/git-$version" -j4 prefix="$root/git" NO_GETTEXT=YesPlease \
      NO_TCLTK=YesPlease NO_PERL=YesPlease NO_PYTHON=YesPlease NO_OPENSSL=YesPlease NO_EXPAT=YesPlease install
    export PATH="$root/git/bin:$PATH"
    ;;
  *) exit 1 ;;
esac
# Jangan biarkan login shell memilih Git berbeda saat tes berjalan tanpa TTY.
unset SHELL
actual=$(git --version)
echo "$actual"
[[ "$actual" == "git version $version" || "$actual" == "git version $version.windows.1" ]]
cargo test -p gitok-core --locked --no-fail-fast
