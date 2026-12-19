"""Check selected digital form rows discovered during layout development.

These are regression examples. They do not estimate population accuracy.
Run from the repository root with the PDF Association English corpus installed.
"""
import argparse
import json
from pathlib import Path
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--driver", default=".cache/emon-rs/target/release/emon-rs")
    parser.add_argument("--corpus", type=Path, default=Path("corpus/layout/pdfa-eng-wds"))
    args = parser.parse_args()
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
