#!/bin/sh
# Prepare editable runtime and libfuse sources without requiring network access.
set -eu
if [ "$#" -ne 2 ]; then
    echo "Usage: sh $0 SOURCE_ARCHIVES NEW_BUILD_DIRECTORY" >&2
    exit 2
fi
docs=$(cd "$(dirname "$0")" && pwd -P)
sources=$(cd "$1" && pwd -P)
(cd "$sources" && sha256sum -c "$docs/SOURCES.sha256")

# Never merge archive contents with an existing checkout.
mkdir "$2"
cd "$2"
tar -xzf "$sources/type2-runtime.tar.gz" --strip-components=1
tar -xJf "$sources/fuse-3.15.0.tar.xz"
cp "$sources/squashfuse-0.5.2.tar.gz" 0.5.2.tar.gz
tar -xOf 0.5.2.tar.gz squashfuse-0.5.2/LICENSE > squashfuse-LICENSE
cmp LICENSE "$docs/LICENSE"
cmp squashfuse-LICENSE "$docs/squashfuse-LICENSE"
for notice in LICENSE LGPL2.txt AUTHORS; do
    cmp "fuse-3.15.0/$notice" "$docs/libfuse-$notice"
done
patch -d fuse-3.15.0 -F 0 -p1 < patches/libfuse/mount.c.diff
echo '00deae39a39491642110fcbee871023054ed8d66f25825f8c18810d5e4cdb736  fuse-3.15.0/lib/mount.c' | sha256sum -c -

# Feed the patched working tree to Meson. Keep the upstream squashfuse check.
dockerfile=scripts/docker/Dockerfile
deps=scripts/common/install-dependencies.sh
sed '/^WORKDIR /i\
COPY fuse-3.15.0/ /tmp/fuse-3.15.0/\
COPY 0.5.2.tar.gz /tmp/0.5.2.tar.gz
' "$dockerfile" > "$dockerfile.new"
mv "$dockerfile.new" "$dockerfile"
sed -e '/^wget .*libfuse\//,/^patch -p1 /c\
cp -R /tmp/fuse-3.15.0 .\
pushd fuse-3.15.0
' -e 's|^wget .*squashfuse/.*|cp /tmp/0.5.2.tar.gz .|' "$deps" > "$deps.new"
mv "$deps.new" "$deps"
grep -Fxq 'pushd fuse-3.15.0' "$deps"
grep -Fxq 'cp /tmp/0.5.2.tar.gz .' "$deps"
grep -Fxq 'meson configure --default-library static' "$deps"
bash -n "$deps"
