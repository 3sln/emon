#!/usr/bin/env python3
"""Verify a portable financial embedding before packaging."""

import hashlib
import json
import math
from pathlib import Path
import re
import sys


def validate(directory: Path) -> tuple[dict, bytes]:
    raw_manifest = (directory / "manifest.json").read_bytes()
    weights = (directory / "weights.i8").read_bytes()
    if len(raw_manifest) + len(weights) > 100_000:
        raise ValueError("financial embedding exceeds 100 KB")
    manifest = json.loads(raw_manifest)
    if not isinstance(manifest, dict) or manifest.get("format") != "emon-label-embedding/1":
        raise ValueError("expected an emon-label-embedding/1 manifest")
    model = manifest.get("model")
    if not isinstance(model, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._:/-]*", model):
        raise ValueError("invalid financial embedding model identifier")
    buckets = manifest.get("buckets")
    dimensions = manifest.get("dimensions")
    if (type(buckets) is not int or not 1 <= buckets <= 65536 or buckets & (buckets - 1)
            or type(dimensions) is not int or not 1 <= dimensions <= 256):
        raise ValueError("invalid financial embedding dimensions")
    if len(weights) != buckets * dimensions or hashlib.sha256(weights).hexdigest() != manifest.get("weights_sha256"):
        raise ValueError("invalid financial embedding weight length or checksum")

    def finite_number(value):
        return type(value) in (int, float) and math.isfinite(value)

    def valid_axes(values, *, positive=False):
        return (isinstance(values, list) and len(values) == dimensions
                and all(finite_number(x) and (not positive or x > 0) for x in values))

    if "weight_scales" in manifest:
        scales = manifest["weight_scales"]
        if "weight_scale" in manifest or not valid_axes(scales, positive=True):
            raise ValueError("invalid financial embedding scales")
    else:
        scale = manifest.get("weight_scale")
        if not finite_number(scale) or scale <= 0:
            raise ValueError("invalid financial embedding scale")
        scales = [scale] * dimensions
    if "bias" in manifest and not valid_axes(manifest["bias"]):
        raise ValueError("invalid financial embedding bias")

    largest_scale = max(scales)
    for axis, scale in enumerate(scales):
        if scale / largest_scale < 2**-12:
            raise ValueError(f"weight_scales[{axis}] normalized scale is below 2^-12")
    for axis, bias in enumerate(manifest.get("bias", ())):
        if abs(bias / largest_scale) > (2**31 - 1) / 2**24:
            raise ValueError(f"bias[{axis}] normalized magnitude exceeds signed Q24 profile")
    return manifest, weights


def main():
    try:
        manifest, weights = validate(Path(sys.argv[1]))
    except (IndexError, OSError, ValueError, OverflowError) as err:
        raise SystemExit(str(err)) from None
    print(f"{manifest['model']} ({len(weights)} verified weight bytes)")


if __name__ == "__main__":
    main()
