# Rebuild the Gitok AppImage runtime with a modified libfuse

The runtime mounts and launches the AppImage. It links libfuse statically.
The application inside the image is a separate executable. The adjacent
`runtime-sources` directory contains the original runtime, libfuse and
squashfuse archives. See [SOURCES.txt](SOURCES.txt) for versions and notices.
The libfuse archive includes the full license texts in LGPL2.txt and GPL2.txt.

Use Linux x86-64, a trusted Gitok AppImage, GNU tar, xz, patch, Bash, Docker
and appimagetool. Work in a new directory with the original package named
`Gitok.AppImage`. Keep the original file for comparison.

## Prepare the sources

```sh
set -eu
chmod +x Gitok.AppImage
./Gitok.AppImage --appimage-extract
licenses="$PWD/squashfs-root/usr/share/licenses/gitok"
docs="$licenses/type2-runtime"
(cd "$docs" && sha256sum -c SHA256SUMS)
sh "$docs/prepare-relink.sh" "$licenses/runtime-sources" "$PWD/relink"
```

Preparation checks all three archives before unpacking, compares bundled
notices, applies the runtime's mount.c patch and checks the result. It
adapts the Docker build to use the patched source tree and the local
squashfuse archive. It refuses to overwrite an existing build directory.

## Edit and relink

Make changes in `relink/fuse-3.15.0/`. The runtime Makefile and build scripts
are under `relink/src/runtime/` and `relink/scripts/`. The Docker build needs
network access for Alpine 3.21 and its packages. It builds libfuse as a
static library, then links the runtime against it. Keep the local build
identifier in `src/runtime/version` to distinguish the modified executable.

```sh
mkdir relink/out
(cd relink/out && ARCH=x86_64 bash ../scripts/docker/build-with-docker.sh)
test -x relink/out/runtime-x86_64
```

## Repack a local copy

Use appimagetool on PATH. If it is itself an AppImage, it must be runnable
on the build host. Use a new output file and keep the extracted layout.

```sh
ARCH=x86_64 appimagetool --runtime-file "$PWD/relink/out/runtime-x86_64" \
    squashfs-root Gitok-local.AppImage
chmod +x Gitok-local.AppImage
./Gitok-local.AppImage --appimage-extract-and-run --version
./Gitok-local.AppImage --version
```

The last command exercises the mount path on a FUSE-capable host. A local
rebuild has a different digest from the official Gitok release. For another
iteration, edit the same working tree and rerun the Docker build with the
existing output directory. Use a fresh output filename when repacking.
