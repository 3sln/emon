"""Compare distinct English written dates per PDF with a pdftotext proxy.

This checks date coverage, not field classification. Repeated dates count once
per file. Layout differences can produce misses or extra matches on either side.
"""
import argparse
import calendar
from concurrent.futures import ThreadPoolExecutor
from datetime import date
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from compose_lexicon import compose

MONTHS = {name.lower(): number for names in (calendar.month_name, calendar.month_abbr)
          for number, name in enumerate(names) if name}
MONTH = "(" + "|".join(MONTHS) + ")"
DAY = r"(\d{1,2})(?:st|nd|rd|th)?"
# Wide gaps often join unrelated columns such as "Page 2          May 2004".
GAP = r"[ \u00a0\u202f]{1,4}"
PATTERN = re.compile(rf"\b(?:{MONTH}\.?{GAP}{DAY}|{DAY}{GAP}{MONTH}\.?),?{GAP}(\d{{4}})\b", re.I)


def readings(text):
    for first, day, other_day, last, year in PATTERN.findall(text):
        try:
            yield date(int(year), MONTHS[(first or last).lower()], int(day or other_day)).isoformat()
        except ValueError:
            continue


def source_texts(node, index):
    if isinstance(node, dict):
        if "id" in node and ("text" in node or "template" in node):
            index[node["id"]] = node.get("text", node.get("template"))
        for value in node.values():
            source_texts(value, index)
    elif isinstance(node, list):
        for child in node:
            source_texts(child, index)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--glob", default="*.PDF")
    parser.add_argument("--driver", default=".cache/emon-rs/target/release/emon-rs")
    parser.add_argument("--details", action="store_true")
    parser.add_argument("--sources", action="store_true",
                        help="also check every temporal annotation against the exported document")
    args = parser.parse_args()
    files = sorted(args.folder.rglob(args.glob))
    if not files:
        parser.error("No matching PDFs")

    def check(path):
        printed = subprocess.check_output(["pdftotext", "-layout", path, "-"]).decode()
        expected = set(readings(printed))
        result = subprocess.check_output([args.driver, "--ocr=0", "--out=annotations",
                                          f"--lexicon={pack}", path])
        found = set()
        errors = 0
        facts = json.loads(result)["temporal"]
        index = {}
        missing = 0
        if args.sources and facts:
            source_texts(json.loads(subprocess.check_output(
                [args.driver, "--ocr=0", "--out=json", f"--lexicon={pack}", path])), index)
        for fact in facts:
            if args.sources:
                start = fact["start"]
                text = index.get(fact["node"], "")
                missing += start < 0 or text[start:start + len(fact["text"])] != fact["text"]
            dates = list(readings(fact["text"]))
            if dates:
                errors += dates != [fact.get("datetime")]
                found.add(fact.get("datetime"))
        return expected, found, errors, len(facts), missing

    matched = total = extracted = errors = annotations = unresolved = 0
    with tempfile.TemporaryDirectory() as folder, ThreadPoolExecutor(3) as pool:
        pack = Path(folder) / "all.lex"
        pack.write_text(compose(["everything"], []))
        for path, (ref, got, wrong, count, missing) in zip(files, pool.map(check, files)):
            total += len(ref)
            extracted += len(got)
            matched += len(ref & got)
            errors += wrong
            annotations += count
            unresolved += missing
            if args.details and missing:
                print(path, "unresolved temporal sources", missing)
            if args.details and (ref != got or wrong):
                print(path, "missing", ref - got, "additional", got - ref, "ISO disagreements", wrong)
    print(f"{len(files)} PDFs, {matched}/{total} reference dates matched, "
          f"{extracted - matched} additional dates, {errors} ISO disagreements")
    if args.sources:
        print(f"{annotations - unresolved}/{annotations} temporal sources matched")
        if unresolved:
            raise SystemExit(1)


if __name__ == "__main__":
    main()
