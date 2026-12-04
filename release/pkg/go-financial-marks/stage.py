#!/usr/bin/env python3
"""Build the optional Go financial marks module in a local file proxy."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import sys
import zipfile

MODULE = "github.com/3sln/emon/go-financial-marks"
CORE = "github.com/3sln/emon/go"
VERSION = re.compile(r"v[01]\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?")
PRODUCT_SOURCES = (
    "blake2s.go",
    "candidates.go",
    "default.go",
    "embedding.go",
    "embedding_recognizer.go",
    "features.go",
    "recognizer.go",
    "sdk.go",
)
EMBED = b"""// Projection assets staged for this release.
package financialmarks

import _ "embed"

//go:embed model/manifest.json
var modelManifest []byte

//go:embed model/weights.i8
var modelWeights []byte

func init() {
	defaultEmbeddingManifest = modelManifest
	defaultEmbeddingWeights = modelWeights
}
"""


def module_version(value):
    match = VERSION.fullmatch(value)
    identifiers = (match[1] or "").split(".") if match else ()
    if not match or any(part.isdigit() and len(part) > 1 and part.startswith("0") for part in identifiers):
        raise argparse.ArgumentTypeError("expected canonical Go version such as v0.3.0-preview.7")
    return value


def projection_assets(pack):
    manifest_bytes = (pack / "manifest.json").read_bytes()
    weights = (pack / "weights.i8").read_bytes()
    if len(manifest_bytes) + len(weights) > 100_000:
        raise ValueError("financial embedding exceeds 100 KB")
    manifest = json.loads(manifest_bytes.decode("utf-8"))
    if not isinstance(manifest, dict) or manifest.get("format") != "emon-label-embedding/1":
        raise ValueError("expected an emon-label-embedding/1 manifest")
    model = manifest.get("model")
    if not isinstance(model, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._:/-]*", model):
        raise ValueError("invalid financial embedding model identifier")
    buckets, dimensions = manifest.get("buckets"), manifest.get("dimensions")
    for value, limit in ((buckets, 65536), (dimensions, 256)):
        if type(value) not in (int, float) or not 1 <= value <= limit or int(value) != value:
            raise ValueError("invalid financial embedding dimensions")
    buckets, dimensions = int(buckets), int(dimensions)
    if buckets & (buckets - 1) or len(weights) != buckets * dimensions:
        raise ValueError("invalid financial embedding weight shape")

    def finite(value):
        return type(value) in (int, float) and -sys.float_info.max <= value <= sys.float_info.max

    if "weight_scales" in manifest:
        scales = manifest["weight_scales"]
        if ("weight_scale" in manifest or not isinstance(scales, list)
                or len(scales) != dimensions or any(not finite(v) or v <= 0 for v in scales)):
            raise ValueError("invalid financial embedding per-axis scales")
    else:
        scale = manifest.get("weight_scale")
        if not finite(scale) or scale <= 0:
            raise ValueError("invalid financial embedding weight scale")
    if "bias" in manifest:
        bias = manifest["bias"]
        if not isinstance(bias, list) or len(bias) != dimensions or not all(map(finite, bias)):
            raise ValueError("invalid financial embedding bias")
    if hashlib.sha256(weights).hexdigest() != manifest.get("weights_sha256"):
        raise ValueError("financial embedding weight checksum mismatch")
    return manifest_bytes, weights


def stage(source, pack, proxy, version, core_version):
    manifest, weights = projection_assets(pack)
    files = {name: (source / name).read_bytes() for name in PRODUCT_SOURCES}
    tag = b"//go:build emon_go_sdk\n\n"
    bridge = files["sdk.go"]
    if not bridge.startswith(tag):
        raise ValueError("expected a development-only build tag on sdk.go")
    files["sdk.go"] = bridge.removeprefix(tag)

    files["model/manifest.json"] = manifest
    files["model/weights.i8"] = weights
    files["model_embed.go"] = EMBED
    files["README.md"] = (source / "README.md").read_bytes()
    files["LICENSE"] = (source.parents[2] / "LICENSE").read_bytes()
    files["go.mod"] = (source / "go.mod").read_bytes().rstrip() + f"\n\nrequire {CORE} {core_version}\n".encode("ascii")
    files["go.sum"] = (source / "go.sum").read_bytes()

    output = proxy / MODULE / "@v"
    output.mkdir(parents=True, exist_ok=True)
    target = output / f"{version}.zip"
    with zipfile.ZipFile(target, "w", compression=zipfile.ZIP_DEFLATED) as bundle:
        for name, data in sorted(files.items()):
            info = zipfile.ZipInfo(f"{MODULE}@{version}/{name}")
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o100644 << 16
            bundle.writestr(info, data)
    (output / f"{version}.mod").write_bytes(files["go.mod"])
    (output / f"{version}.info").write_text(
        json.dumps({"Version": version, "Time": "2026-01-01T00:00:00Z"}) + "\n",
        encoding="ascii",
    )
    versions = sorted(path.stem for path in output.glob("*.info"))
    (output / "list").write_text("\n".join(versions) + "\n", encoding="ascii")
    return target


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pack", type=Path, required=True, help="shared embedding artifact directory")
    parser.add_argument("--proxy", type=Path, required=True, help="output file proxy root")
    parser.add_argument("--version", type=module_version, required=True)
    parser.add_argument("--core-version", type=module_version, help="defaults to --version")
    args = parser.parse_args()
    try:
        print(stage(Path(__file__).resolve().parent, args.pack, args.proxy, args.version, args.core_version or args.version))
    except (OSError, ValueError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
