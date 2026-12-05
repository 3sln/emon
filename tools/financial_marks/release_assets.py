#!/usr/bin/env python3
"""Collect the verified SDK and desktop C add-ons as separate release assets."""

import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

from verify_embedding import validate

TRIPLES = (
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
)


def zip_bytes(files):
    buffer = BytesIO()
    with ZipFile(buffer, "w") as archive:
        for name, contents in sorted(files.items()):
            entry = ZipInfo(name, (1980, 1, 2, 0, 0, 0))
            entry.external_attr = 0o100644 << 16
            archive.writestr(entry, contents, compress_type=ZIP_DEFLATED)
    return buffer.getvalue()


def collect(root, model, version, sha):
    validate(model)
    provenance = {"source_sha": sha}
    for name in ("manifest.json", "weights.i8"):
        provenance[name] = sha256((model / name).read_bytes()).hexdigest()

    def artifact(lane, filename):
        candidates = [p for p in lane.rglob(filename) if p.is_file()]
        if len(candidates) != 1:
            raise ValueError(f"expected exactly one {filename} in {lane.name}")
        return candidates[0].read_bytes()

    lanes = {lane: root / f"financial-marks-{lane}" for lane in ("sdks", *TRIPLES)}
    for lane in lanes.values():
        if json.loads(artifact(lane, "financial-model-inputs.json")) != provenance:
            raise ValueError(f"{lane.name} was built from different sources or model bytes")
    sdks = lanes["sdks"]
    names = (
        f"3sln-emon-marks-{version}.tgz",
        f"3sln-emon-marks-financial-{version}.tgz",
        f"emon_marks-{version}.tar.gz",
        f"emon_marks_financial-{version}.tar.gz",
        f"emon-financial-marks-{version}.crate",
        f"emon-marks-financial-{version}-bundle.zip",
        f"Emon.Marks.Financial.{version}.nupkg",
    )
    files = {name: artifact(sdks, name) for name in names}
    for triple in TRIPLES:
        name = f"emon-c-financial-marks-{version}-{triple}.tar.gz"
        files[name] = artifact(lanes[triple], name)
    go_path = "go-proxy/github.com/3sln/emon/go-financial-marks/@v/"
    proxy = {
        go_path + name: artifact(sdks, name)
        for name in ("list", f"v{version}.info", f"v{version}.mod")
    }
    proxy[go_path + f"v{version}.zip"] = artifact(sdks, f"emon-go-financial-marks-v{version}.zip")
    files[f"emon-go-financial-marks-v{version}-proxy.zip"] = zip_bytes(proxy)
    files[f"emon-financial-model-{version}.zip"] = zip_bytes(
        {name: (model / name).read_bytes() for name in ("manifest.json", "weights.i8", "README.md")}
    )
    files["financial-model-inputs.json"] = (json.dumps(provenance, indent=2) + "\n").encode()
    files["financial-marks-SHA256SUMS"] = "".join(
        f"{sha256(contents).hexdigest()}  {name}\n" for name, contents in sorted(files.items())
    ).encode()
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifacts", type=Path)
    parser.add_argument("model", type=Path)
    parser.add_argument("version")
    parser.add_argument("source_sha")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        files = collect(args.artifacts, args.model, args.version, args.source_sha)
        args.output.mkdir()
        for name, contents in files.items():
            (args.output / name).write_bytes(contents)
    except (OSError, ValueError) as err:
        parser.exit(1, str(err) + "\n")


if __name__ == "__main__":
    main()
