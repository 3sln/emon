#!/usr/bin/env python3
"""Stage a local Emon add-on with a supplied shared pack and core version."""

import argparse
import hashlib
import json
import re
import shutil
import sys
from pathlib import Path


sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools/financial_marks"))
from verify_embedding import validate

VERSION = re.compile(r"^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pack_dir", type=Path, help="directory containing shared manifest.json and weights.i8")
    parser.add_argument("emon_version", help="exact released Emon crate version, for example 0.3.0-preview.6")
    parser.add_argument("destination", type=Path, help="new local destination directory for the staged add-on")
    args = parser.parse_args()
    if not VERSION.fullmatch(args.emon_version):
        parser.error("emon_version must be a semantic version")
    pack_dir = args.pack_dir.resolve(strict=True)
    if pack_dir.is_file():
        pack_dir = Path(pack_dir.read_text(encoding="utf-8").strip()).expanduser().resolve(strict=True)
    if not pack_dir.is_dir():
        parser.error("pack_dir must be a directory containing manifest.json and weights.i8")
    destination = args.destination.resolve()
    source = Path(__file__).resolve().parent
    if destination == source or source in destination.parents or destination.exists():
        parser.error("destination must be a new directory outside the source package")

    manifest, weights = validate(pack_dir)
    destination.mkdir(parents=True)
    for name in ("Cargo.toml", "README.md", "build.rs", "kin-modules.txt"):
        shutil.copy2(source / name, destination / name)
    shutil.copytree(source / "src", destination / "src", ignore=shutil.ignore_patterns("pack.rs"))
    shutil.copytree(source / "tests", destination / "tests", ignore=shutil.ignore_patterns("conformance.rs"))
    root = source.parents[2]
    shutil.copy2(root / "release/licenses/data-unicode-3.0.txt", destination / "UNICODE_LICENSE")
    kin = destination / "kin"
    kin.mkdir()
    for module in (source / "kin-modules.txt").read_text().split():
        shutil.copy2(root / "gen/rust/emon" / f"{module}.rs", kin)
    shutil.copy2(root / "host/marks/port.rs", kin)
    shutil.copy2(root / "host/rust/src/label.rs", kin)
    (destination / "model").mkdir()
    shutil.copy2(pack_dir / "manifest.json", destination / "model/manifest.json")
    shutil.copy2(pack_dir / "weights.i8", destination / "model/weights.i8")

    cargo = (destination / "Cargo.toml").read_text(encoding="utf-8")
    cargo = cargo.replace('version = "0.0.0-dev"', f'version = "{args.emon_version}"', 1)
    cargo = cargo.replace("publish = false", 'publish = ["crates-io"]', 1)
    cargo = cargo.replace('default = ["classifier-reference"]', 'default = ["embedded-model", "emon-model"]', 1)
    cargo = cargo.replace('classifier-reference = []\n', '')
    cargo = cargo.replace('unsafe_code = "forbid"', 'unsafe_code = "forbid"\nunexpected_cfgs = { level = "warn", check-cfg = [\'cfg(feature, values("classifier-reference"))\'] }')
    cargo = cargo.replace('[dependencies]\n', f'[dependencies]\nemon = "={args.emon_version}"\n', 1)
    (destination / "Cargo.toml").write_text(cargo, encoding="utf-8")
    (destination / "Cargo.lock").unlink(missing_ok=True)
    (destination / "STAGED_MODEL.json").write_text(
        json.dumps(
            {
                "format": manifest["format"],
                "model": manifest["model"],
                "emon_version": args.emon_version,
                "weights_sha256": hashlib.sha256(weights).hexdigest(),
                "weights_bytes": len(weights),
            },
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )
    print(f"staged {manifest['model']} ({len(weights)} model bytes) for emon {args.emon_version} at {destination}")


if __name__ == "__main__":
    main()
