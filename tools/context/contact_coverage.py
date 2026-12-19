"""Measure coverage of phone-like strings in an independent PDF text rendering.

The regex is a proxy for printed labels, not exhaustive contact ground truth.
Run from the repository root. Never log phone values or document text.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import re
import subprocess


PHONE = re.compile(
    r"\b(?:tel(?:ephone)?|phone|cell|mobile|mob|cel)\b(?:\s*(?:no\.?|number))?"
    r"\s*[.:#-]*\s*(\+?\(?\d[\d() .-]{5,26}\d)", re.I)


def digits(text):
    return re.sub(r"\D", "", text)


def measure(path, driver, pack):
    text = subprocess.check_output(["pdftotext", "-layout", path, "-"], timeout=8,
                                   stderr=subprocess.DEVNULL).decode()
    text = "\n".join(line for line in text.splitlines() if line.strip())
    refs = {digits(match[1]) for match in PHONE.finditer(text)}
    refs = {number for number in refs if 7 <= len(number) <= 15}
    if not refs:
        return 0, 0
    data = json.loads(subprocess.check_output(
        [driver, "--ocr=0", "--out=annotations", f"--lexicon={pack}", path],
        timeout=12, stderr=subprocess.DEVNULL))
    found = {digits(row["value"]) for row in data["rows"] if row["role"] == "phone"}
    return len(refs), len(refs & found)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pack", type=Path)
    parser.add_argument("--driver", type=Path, default=Path(".cache/emon-rs/target/release/emon-rs"))
    parser.add_argument("--dev", action="store_true")
    args = parser.parse_args()
    paths = sorted(Path("corpus/layout/pdfa-eng-wds").rglob("*.pdf"),
                   key=lambda path: hashlib.sha256(path.as_posix().encode()).digest())[:1200]
    if len(paths) != 1200:
        parser.error("Expected at least 1,200 PDF Association English web documents")
    sample = paths[:250] if args.dev else paths[250:]
    with ThreadPoolExecutor(max_workers=3) as pool:
        results = list(pool.map(lambda p: measure(p, args.driver, args.pack), sample))
    print(json.dumps(dict(documents=len(sample), with_references=sum(n > 0 for n, _ in results),
                          references=sum(n for n, _ in results), matches=sum(m for _, m in results))))


if __name__ == "__main__":
    main()
