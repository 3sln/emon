#!/bin/sh
set -eu
package=$(cd "$(dirname "$0")" && pwd)
if [ "$#" -lt 3 ] || [ "$#" -gt 4 ]; then
    echo "usage: $0 SHARED_PACK_DIR OUTPUT_DIR ADDON_VERSION [RUST_TARGET]" >&2
    exit 2
fi

pack=$(cd "$1" && pwd)
out=$2
version=$3
target="${4:-$(rustc -vV | sed -n 's/^host: //p')}"
for piece in "$version" "$target"; do
    case "$piece" in
        ""|.|..|*[!A-Za-z0-9._-]*)
            echo "invalid archive name component: $piece" >&2
            exit 2
            ;;
    esac
done
work=$(mktemp -d "${TMPDIR:-/tmp}/emon-c-financial-stage.XXXXXX")
trap 'rm -rf "$work"' EXIT
build="${CARGO_TARGET_DIR:-$work/target}"

case "$target" in
    *-msvc)
        lib=emon_financial_marks_c.lib
        link_file="$work/native-static-libs.txt"
        rustc_link_file="$link_file"
        if command -v cygpath >/dev/null 2>&1; then
            rustc_link_file=$(cygpath -am "$link_file")
            pack=$(cygpath -am "$pack")
        fi
        EMON_FINANCIAL_PACK_DIR="$pack" cargo rustc --locked --release --features bundled-pack --lib \
            --manifest-path "$package/Cargo.toml" --target "$target" --target-dir "$build" -- \
            -C target-feature=+crt-static --print "native-static-libs=$rustc_link_file"
        test -s "$link_file"
        ;;
    *)
        lib=libemon_financial_marks_c.a
        EMON_FINANCIAL_PACK_DIR="$pack" cargo build --locked --release --features bundled-pack \
            --manifest-path "$package/Cargo.toml" --target "$target" --target-dir "$build"
        ;;
esac

name="emon-c-financial-marks-$version-$target"
mkdir -p "$work/$name/lib" "$work/$name/include"
cp "$build/$target/release/$lib" "$work/$name/lib/"
if [ -n "${link_file:-}" ]; then
    cp "$link_file" "$work/$name/lib/"
fi
cp "$package/include/emon_financial_marks.h" "$work/$name/include/"
cp "$package/LICENSE" "$package/README.md" "$work/$name/"
cp "$package/../../licenses/data-unicode-3.0.txt" "$work/$name/UNICODE_LICENSE"

python3 - "$work" "$name" <<'PY'
from pathlib import Path
import gzip
import hashlib
import sys
import tarfile

directory, name = sys.argv[1:]
directory = Path(directory)
archive = directory / f"{name}.tar.gz"

def normalized(info):
    info.uid = info.gid = 0
    info.uname = info.gname = ""
    info.mtime = 315619200
    info.mode = 0o755 if info.isdir() else 0o644
    return info

with archive.open("wb") as output, gzip.GzipFile(fileobj=output, filename="", mode="wb", mtime=0) as zipped:
    with tarfile.open(fileobj=zipped, mode="w") as tar:
        tar.add(directory / name, arcname=name, filter=normalized)
checksum = hashlib.sha256(archive.read_bytes()).hexdigest()
archive.with_suffix(".gz.sha256").write_text(f"{checksum}  {archive.name}\n")
PY
mkdir -p "$out"
cp "$work/$name.tar.gz" "$work/$name.tar.gz.sha256" "$out/"
printf '%s\n' "$out/$name.tar.gz"
