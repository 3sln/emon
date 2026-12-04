"""Assemble one versioned financial mark model for every host runtime."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import re


FORMAT = "emon-financial-label-pack/1"
HEADS = ("financial_roles", "transaction_date", "transaction_time")
MODEL_ID = re.compile(r"[A-Za-z0-9][A-Za-z0-9._:/-]*")


def check_probability(manifest, field, role):
    value = manifest.get(field)
    if type(value) not in (int, float) or not math.isfinite(value) or not 0 <= value <= 1:
        raise ValueError(f"{role}: invalid {field}")


def validate_head(name, manifest, weights):
    if not isinstance(manifest, dict):
        raise ValueError(f"{name}: expected an int8 model manifest object")
    roles = manifest.get("roles")
    bias = manifest.get("bias")
    buckets = manifest.get("buckets")
    scale = manifest.get("weight_scale")
    if (
        type(roles) is not list or not 1 <= len(roles) <= 64
        or any(type(role) is not str or not role for role in roles)
        or len(set(roles)) != len(roles)
        or type(bias) is not list or len(bias) != len(roles)
        or any(type(value) not in (int, float) or not math.isfinite(value) for value in bias)
        or type(buckets) is not int or not 1 <= buckets <= 65536 or buckets & (buckets - 1)
        or type(scale) not in (int, float) or not math.isfinite(scale) or scale <= 0
        or len(weights) != len(roles) * buckets
        or hashlib.sha256(weights).hexdigest() != manifest.get("sha256")
    ):
        raise ValueError(f"{name}: invalid int8 model manifest or weights")
    fields = ["roles", "buckets", "bias", "weight_scale", "sha256"]
    if name == "financial_roles":
        if "payable_total" not in roles or len(roles) < 2:
            raise ValueError(f"{name}: expected a payable role and a competing role")
        fields.extend(("payable_min_probability", "payable_min_margin"))
    else:
        if roles != [name]:
            raise ValueError(f"{name}: wrong temporal role")
        fields.append("min_probability")
    for field in fields[5:]:
        check_probability(manifest, field, name)
    return {key: manifest[key] for key in fields}


def check_size(size, max_bytes):
    if size > max_bytes:
        raise ValueError(f"model pack is {size} bytes, above the {max_bytes}-byte budget")


def verify(directory, max_bytes):
    manifest_path = directory / "manifest.json"
    weights_path = directory / "weights.i8"
    size = manifest_path.stat().st_size + weights_path.stat().st_size
    check_size(size, max_bytes)
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    weights = weights_path.read_bytes()
    if not isinstance(manifest, dict) or manifest.get("format") != FORMAT:
        raise ValueError("invalid financial mark pack format")
    model_id = manifest.get("model")
    if not isinstance(model_id, str) or not MODEL_ID.fullmatch(model_id):
        raise ValueError("model ID must be a versioned identifier")
    heads = manifest.get("heads")
    if not isinstance(heads, dict) or "financial_roles" not in heads or set(heads) - set(HEADS):
        raise ValueError("invalid financial mark pack heads")
    end = 0
    for name in HEADS:
        if name not in heads:
            continue
        head = heads[name]
        if not isinstance(head, dict):
            raise ValueError(f"{name}: expected a financial mark pack head object")
        offset = head.get("offset")
        length = head.get("length")
        if type(offset) is not int or offset != end or type(length) is not int or not 1 <= length <= len(weights) - end:
            raise ValueError(f"{name}: invalid packed weight range")
        end += length
        validate_head(name, head.get("model"), weights[offset:end])
    if end != len(weights):
        raise ValueError("unexpected trailing bytes in financial mark pack")
    return model_id, size


def pack(source, model_id, max_bytes):
    if not MODEL_ID.fullmatch(model_id):
        raise ValueError("model ID must be a versioned identifier")
    manifest = {"format": FORMAT, "model": model_id, "heads": {}}
    payload = bytearray()
    for name in HEADS:
        if name != "financial_roles" and not (source / name).exists():
            continue
        directory = source / name
        raw = json.loads((directory / "manifest.json").read_text(encoding="utf-8"))
        weights = (directory / "weights.i8").read_bytes()
        head = validate_head(name, raw, weights)
        manifest["heads"][name] = {"offset": len(payload), "length": len(weights), "model": head}
        payload.extend(weights)
    text = (json.dumps(manifest, ensure_ascii=True, separators=(",", ":"), allow_nan=False) + "\n").encode("ascii")
    size = len(text) + len(payload)
    check_size(size, max_bytes)
    return text, bytes(payload)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source", nargs="?", type=Path, help="directory with the exported model heads")
    cli.add_argument("destination", nargs="?", type=Path, help="new directory for the common artifact")
    cli.add_argument("--model-id")
    cli.add_argument("--verify", type=Path, metavar="DIR", help="validate an existing assembled pack")
    cli.add_argument("--max-bytes", type=int, default=100 * 1024)
    args = cli.parse_args()
    try:
        if args.verify:
            if args.source or args.destination or args.model_id is not None:
                cli.error("--verify takes only the assembled pack and an optional --max-bytes")
            model_id, size = verify(args.verify, args.max_bytes)
        else:
            if not args.source or not args.destination or args.model_id is None:
                cli.error("assembling a pack requires source, destination, and --model-id")
            manifest, weights = pack(args.source, args.model_id, args.max_bytes)
            args.destination.mkdir(parents=True)
            (args.destination / "manifest.json").write_bytes(manifest)
            (args.destination / "weights.i8").write_bytes(weights)
            model_id, size = args.model_id, len(manifest) + len(weights)
    except (OSError, ValueError, OverflowError) as error:
        cli.error(str(error))
    print(f"{model_id}: {size} bytes")


if __name__ == "__main__":
    main()
