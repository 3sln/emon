#!/bin/sh
set -eu
package=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$package/../../.." && pwd)
if [ "$#" -ne 2 ]; then
    echo "usage: $0 SHARED_PACK_DIR /path/to/libemon" >&2
    exit 2
fi
pack=$(cd "$1" && pwd)
core=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
work=$(mktemp -d "${TMPDIR:-/tmp}/emon-c-financial.XXXXXX")
trap 'rm -rf "$work"' EXIT
target="${CARGO_TARGET_DIR:-$work/target}"
EMON_FINANCIAL_PACK_DIR="$pack" cargo build --locked --release --features bundled-pack \
    --manifest-path "$package/Cargo.toml" --target-dir "$target"

case "$(uname -s)" in
    Darwin)
        set -- -framework Security -framework CoreFoundation
        ;;
    Linux)
        set -- "-Wl,-rpath,$(dirname "$core")" -ldl -lm -lpthread
        ;;
    *)
        set --
        ;;
esac

"${CC:-cc}" -std=c11 -Wall -Wextra -Werror -I"$root/host/c/include" -I"$package/include" \
    "$package/test/live.c" "$target/release/libemon_financial_marks_c.a" "$core" "$@" -o "$work/live"
EMON_LABEL_FIXTURE="$root/test/marks/label-features.txt" \
DYLD_LIBRARY_PATH="$(dirname "$core")${DYLD_LIBRARY_PATH:+:$DYLD_LIBRARY_PATH}" \
    "$work/live" "$pack/manifest.json" "$pack/weights.i8" "$root/samples/invoice.pdf"
