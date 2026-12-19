"""Compare labelled fields without logging any personal or financial values."""
import argparse
from decimal import Decimal, InvalidOperation
from collections import Counter
import hashlib
import json
import re
from pathlib import Path
import subprocess
import unicodedata


KEYS = {
    "account_number": "account_number", "account_holder": "person_name",
    "customer_id": "customer_id", "branch_name": "branch_name",
    "micr_code": "micr_code", "ifsc_code": "ifsc_code", "currency": "currency",
    "account_type": "account_type", "account_holder_address": "address",
    "interest_rate": "interest_rate", "branch_phone": "phone",
    "branch_code": "branch_code", "bank_name": "bank_name",
}


def normalize(value):
    return " ".join(unicodedata.normalize("NFC", str(value)).casefold().split())


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("pack", type=Path)
    p.add_argument("--driver", type=Path, default=Path(".cache/emon-rs/target/release/emon-rs"))
    p.add_argument("--dev", action="store_true")
    p.add_argument("--diagnose", action="store_true",
                   help="Count identity predictions and literal numeric references in the reading")
    args = p.parse_args()
    diagnostics = Counter()
    base = args.root / "agami-indian-bank-statements/train"
    sets = sorted(base.glob("*Digital*"))
    if len(sets) != 2:
        raise ValueError("Expected two digital layouts")
    observed = set()
    total = {key: Counter() for key in KEYS}
    for folder in sets:
        files = sorted(folder.glob("[0-9]*.pdf"))
        if len(files) != 100:
            raise ValueError("Expected 100 documents per layout")
        for i, path in enumerate(files):
            digest = hashlib.sha256(path.read_bytes()).digest()
            if digest in observed:
                raise ValueError("Duplicate input")
            observed.add(digest)
            if (i < 10) != args.dev:
                continue
            out = subprocess.check_output([args.driver, "--out=annotations", "--ocr=0",
                                           f"--lexicon={args.pack}", path], timeout=60)
            rows = json.loads(out)["rows"]
            gold = json.loads(path.with_suffix(".json").read_bytes())
            if args.diagnose:
                diagnostics["curp_predictions"] += sum(row["fieldKey"] == "curp" for row in rows)
                reading = json.loads(subprocess.check_output(
                    [args.driver, "--out=reading", "--ocr=0", path], timeout=60))
                printed = " ".join(word["text"] for word in reading["words"])
                for key in ("branch_phone", "branch_code", "interest_rate"):
                    if gold.get(key):
                        pattern = r"(?<!\d)" + re.escape(str(gold[key])) + r"(?!\d)"
                        diagnostics[key + "_literal"] += int(bool(re.search(pattern, printed)))
            for name, field in KEYS.items():
                if not gold.get(name):
                    continue
                candidates = [r for r in rows if r["fieldKey"] == field]
                if not candidates:
                    total[name]["missing"] += 1
                    continue
                top = max(candidates, key=lambda r: r["score"])
                if field == "interest_rate" and "percent" in top:
                    try:
                        if Decimal(top["percent"]) == Decimal(str(gold[name])):
                            total[name]["normalized_correct"] += 1
                    except InvalidOperation:
                        pass
                ok = normalize(top["value"]) == normalize(gold[name])
                total[name]["correct" if ok else "wrong"] += 1
    for name, metrics in total.items():
        print(name, dict(metrics))
    if args.diagnose:
        print("diagnostics", dict(diagnostics))


if __name__ == "__main__":
    main()
