"""Check selected digital form rows discovered during layout development.

These are regression examples. They do not estimate population accuracy.
Run from the repository root with the PDF Association English corpus installed.
"""
import argparse
import json
from pathlib import Path
import re
import subprocess

CASES = {
    "7781909": [
        ("Signal word", "Danger"),
        ("Hazard statement", "Causes skin irritation"),
        ("Storage", "Store in a well-ventilated"),
        ("Disposal", "Dispose of contents"),
        ("Colour", "Clear."),
        ("Odour", "Mild."),
        ("Flash point", "94.0"),
        ("Evaporation rate", "Slower than ether."),
        ("Vapour pressure", "Not applicable."),
        ("Vapour density", "(Air=1)"),
        ("Relative density", "1.12"),
        ("Reactivity", "The product is stable"),
        ("Chemical stability", "Material is stable"),
        ("Conditions to avoid", "Heat, sparks"),
        ("Incompatible materials", "Strong oxidising agents."),
        ("Issue date", "21-June-2017"),
        ("Revision date", "-"),
    ],
    "1762021": [("Product Name", "Corscav"), ("Primary product use:", "Packer Fluid Inhibitor")],
    "0503693": [("Manufacturer Address", "Head Office")],
    "1327729": [
        ("Product Code:", "CLCC0701"),
        ("Product Name:", "Unstick Gum & Adhesive Remover"),
        ("Company Name:", "Ultra Brands"),
    ],
}


def texts(node):
    if "text" in node:
        yield node["text"]
    for child in node.get("children", []):
        yield from texts(child)


def contract_pairs(driver, folder):
    """Independent text-layout proxy. Exclude rows with another prompt on the right."""
    pattern = re.compile(r" *([A-Z][A-Za-z /&.\-]{1,28}:) {4,}(\S.{1,75})")
    hits = total = eligible = 0
    # The earlier comparison used the lowercase .pdf set. Check the extension
    # explicitly so case-insensitive filesystems select the same documents.
    files = sorted(p for p in folder.rglob("*") if p.suffix == ".PDF")
    if not files:
        raise SystemExit(f"No .PDF contracts under {folder}")
    for path in files:
        layout = subprocess.check_output(["pdftotext", "-layout", path, "-"]).decode()
        pairs = set()
        for line in layout.splitlines():
            match = pattern.fullmatch(line.rstrip())
            if not match:
                continue
            label, value = match.groups()
            if ("   " in label or "   " in value or value.endswith(":")
                    or not re.search("[a-zA-Z]", value) or value.startswith(("_", "."))):
                continue
            pairs.add(" ".join((label + " " + value).split()))
        if not pairs:
            continue
        eligible += 1
        doc = json.loads(subprocess.check_output([driver, "--ocr=0", path]))
        body = " ".join(" ".join(texts(doc["body"])).split())
        hits += sum(pair in body for pair in pairs)
        total += len(pairs)
    print(f"{hits}/{total} candidate pairs across {eligible} of {len(files)} contracts")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--driver", default=".cache/emon-rs/target/release/emon-rs")
    parser.add_argument("--corpus", type=Path, default=Path("corpus/layout/pdfa-eng-wds"))
    parser.add_argument("--cuad", type=Path, help="measure contract adjacency using Poppler instead")
    args = parser.parse_args()
    if args.cuad:
        contract_pairs(args.driver, args.cuad)
        return 0
    missed = 0
    total = 0
    for stem, pairs in CASES.items():
        path = args.corpus / f"{stem}.pdf"
        doc = json.loads(subprocess.check_output([args.driver, "--ocr=0", path]))
        runs = list(texts(doc["body"]))
        for label, prefix in pairs:
            total += 1
            if not any(a == label and b.startswith(prefix) for a, b in zip(runs, runs[1:])):
                missed += 1
                print(f"{stem} missed {label!r} followed by {prefix!r}")
    print(f"{total - missed}/{total} adjacent label and value pairs")
    return int(missed != 0)


if __name__ == "__main__":
    raise SystemExit(main())
