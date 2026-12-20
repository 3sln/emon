"""Offline per-reference receipt audit. No labels are passed to the SDK or logged."""
import argparse
from collections import Counter, defaultdict
import csv
from decimal import Decimal
from hashlib import sha256
import json
import re
from pathlib import Path
import subprocess
import unicodedata

from evaluate_native import encode, sample_files, receipt_cents
from receipt import number, truth
from purchase_rows import purchases


CORD = {
    "total.total_price": "total", "total.cashprice": "cash", "total.changeprice": "change",
    "total.creditcardprice": "card_payment", "total.emoneyprice": "electronic_payment",
    "sub_total.subtotal_price": "subtotal", "sub_total.tax_price": "tax",
    "sub_total.discount_price": "discount", "sub_total.service_price": "service_charge",
    "total.menuqty_cnt": "item_count", "total.menutype_cnt": "item_count",
    "menu.nm": "description", "menu.price": "line_total", "menu.cnt": "quantity",
    "menu.unitprice": "unit_price", "menu.discountprice": "item_discount",
    "menu.sub.nm": "description", "menu.sub.price": "line_total", "menu.sub.cnt": "quantity",
    "menu.num": "item_code", "menu.itemsubtotal": "item_subtotal",
}
SROIE = {"company": "organization", "address": "address", "date": "date", "total": "total"}


def normalized(text):
    return "".join(c for c in unicodedata.normalize("NFC", text).casefold() if c.isalnum())


def parse(role, text, localized):
    if role in ("description", "organization", "address", "date", "item_code"):
        return normalized(text) or None
    if localized:
        text = text.casefold().replace(" ", "").removeprefix(":")
        if text.startswith("[") and text.endswith("]"):
            text = text[1:-1]
        if role == "item_count":
            text = text.removeprefix("(").removesuffix(")").removeprefix("qty=")
        text = text.removeprefix("*")
        if role in ("quantity", "item_count"):
            text = re.sub(r"^(?:x|×)(?=\d)", "", text)
            text = re.sub(r"(?:x?items?|pcs|prs|gls|x|×)$", "", text)
        if role == "unit_price":
            text = text.removeprefix("@")
        if role == "rounding":
            text = text.removeprefix("+")
        sign = -1 if text.startswith("-") and role not in ("discount", "item_discount") else 1
        text = text.removeprefix("-")
        # Require strict thousands groups in the integer part and a different
        # separator for any fractional part. Preserve nonzero cents.
        match = re.fullmatch(r"(.*?)([.,])([0-9]{1,2})", text)
        if match and match[2] not in match[1]:
            whole = number(match[1] or "0")
            if whole is not None:
                return sign * (whole + Decimal("0." + match[3]))
        value = number(text)
        return None if value is None else sign * value
    return receipt_cents(text)


def references(path, localized):
    if not localized:
        entities = json.loads(path.read_bytes())["entities"]
        for name, role in SROIE.items():
            yield name, role, entities.get(name) or "", None, None
        return
    for line in truth(path):
        name = line["category"]
        role = CORD.get(name)
        if name in ("sub_total.etc", "total.total_etc"):
            key = normalized(" ".join(w["text"] for w in line["words"] if w["is_key"]))
            if key in ("rounding", "pembulatan"):
                role = "rounding"
        if role is None:
            continue
        words = [w for w in line["words"] if not w["is_key"]]
        x = [v for w in words for k, v in w["quad"].items() if k.startswith("x")]
        y = [v for w in words for k, v in w["quad"].items() if k.startswith("y")]
        box = (min(x), min(y), max(x), max(y)) if words else None
        yield name, role, " ".join(w["text"] for w in words), box, line.get("group_id")


def inside(candidate, box):
    if box is None:
        return True
    left, top, right, bottom = candidate["box"]
    return box[0] <= (left + right)/48 <= box[2] and box[1] <= (top + bottom)/48 <= box[3]


def visible(read, box, expected, role, localized):
    """Evidence of a recoverable value in one OCR run. Never choose a prediction using this."""
    pieces = defaultdict(list)
    for w in read["words"]:
        if not inside(w, box):
            continue
        if parse(role, w["text"], localized) == expected:
            return "observed_word"
        pieces[w["run"]].append(w["text"])
    if isinstance(expected, str):
        if any(expected in normalized("".join(parts)) for parts in pieces.values()):
            return "observed_span"
    elif localized:
        for parts in pieces.values():
            if parse(role, "".join(parts), True) == expected:
                return "observed_span"
    return "unresolved"


def total_comparison(pick, expected):
    """Compare both representations of the same selected SROIE row, without reranking."""
    if expected is None:
        return "unscorable"
    if pick is None:
        return "missing"
    printed = receipt_cents(pick["value"]) == expected
    typed = receipt_cents(pick.get("amount") or "") == expected
    if printed:
        return "both" if typed else "printed_only"
    return "amount_only" if typed else "neither"


def audit(path, read, ann, totals=None, count_checks=None):
    localized = path.suffix == ".png"
    picks = defaultdict(list)
    for row in ann["rows"]:
        role = "total" if row["role"] == "amount_due" else row["role"]
        picks[role].append(row)
    for role in picks:
        picks[role].sort(key=lambda r: r["score"], reverse=True)
        if not localized or role == "total":
            del picks[role][1:]
    # A child contributes its own predictions, with the parent as group owner.
    # Keep one-to-one consumption and the original reference denominator.
    item_id = {}
    for i, item in enumerate(purchases(ann)):
        for component in [item, *item.get("modifiers", [])]:
            for role, field in component.items():
                if isinstance(field, dict) and "value" in field:
                    picks[role].append(field)
                    item_id[id(field)] = i
    groups = defaultdict(set)
    failed_groups = set()
    for name, role, text, box, group in references(path.with_suffix(".json"), localized):
        expected = parse(role, text, localized)
        candidates = picks[role]
        if totals is not None and not localized and role == "total":
            totals[total_comparison(candidates[0] if candidates else None, expected)] += 1
        matches = [r for r in candidates if inside(r, box)]
        correct = next((r for r in matches if parse(role, r["value"], localized) == expected), None)
        if expected is None:
            result = "empty_reference" if not text.strip() else "unsupported_reference"
        elif correct:
            result = "correct"
            candidates.remove(correct)
            if count_checks is not None and role == "item_count" and "corroboration" in correct:
                count_checks[name, correct["corroboration"]] += 1
            if id(correct) in item_id:
                groups[group].add(item_id[id(correct)])
        else:
            result = visible(read, box, expected, role, localized)
            if matches and result == "unresolved":
                result = "wrong_value"
        if name.startswith("menu.") and result != "correct":
            failed_groups.add(group)
        yield name, role, group, result
    for group in sorted(set(groups) | failed_groups, key=str):
        state = "correct"
        if group in failed_groups:
            state = "incomplete"
        elif len(groups[group]) != 1:
            state = "split_across_items"
        yield "", "item_group", group, state
    for role, candidates in picks.items():
        if localized and (role in CORD.values() or role == "rounding"):
            for candidate in candidates:
                if count_checks is not None and role == "item_count" and "corroboration" in candidate:
                    count_checks["unmatched", candidate["corroboration"]] += 1
                yield "", role, None, "unmatched_prediction"


def inferred_counts(path, ann):
    """Score row hints separately. A derived quantity has no printed location."""
    rows = [row for section in ann.get("sections", []) for table in section["tables"]
            if table["annotations"].get("role") == "line_items" for row in table["rows"]
            if "inferredQuantity" in row["annotations"]]
    if not rows:
        return
    refs = list(references(path.with_suffix(".json"), True))
    counts = defaultdict(list)
    for name, role, text, box, group in refs:
        if name == "menu.cnt" and group is not None:
            counts[group].append(parse(role, text, True))
    used = set()
    for row in rows:
        price = next(c for c in row["cells"] if c["column"] == "line_total")
        groups = {group for name, _, _, box, group in refs
                  if name == "menu.price" and box and inside(price, box)}
        if len(groups) != 1:
            yield "unlinked"
            continue
        group, = groups
        if group in used or len(counts[group]) != 1 or counts[group][0] is None:
            yield "unlinked"
            continue
        used.add(group)
        yield "correct" if row["annotations"]["inferredQuantity"] == counts[group][0] else "wrong"


def paired_reading(primary, secondary):
    """Replay two captures of the same raster without merging their OCR run IDs."""
    offset = 1 + max([-1] + [r["id"] for r in primary["runs"]]
                     + [w["run"] for w in primary["words"]])
    return {
        "runs": primary["runs"] + [dict(r, id=r["id"] + offset) for r in secondary["runs"]],
        "words": primary["words"] + [dict(w, run=w["run"] + offset) for w in secondary["words"]],
    }


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("cache", type=Path)
    p.add_argument("engine", choices=("vision", "ppocr"))
    p.add_argument("--secondary-engine", choices=("vision", "ppocr"),
                   help="Append observations of the same raster from a second cached engine")
    p.add_argument("pack")
    p.add_argument("samples", nargs="+")
    p.add_argument("--runner", default=".cache/runner-bin")
    p.add_argument("--csv", type=Path, required=True)
    p.add_argument("--distinct-scans", action="store_true",
                   help="Exclude near-identical CORD scans, preferring validation over test (ImageMagick)")
    args = p.parse_args()
    if args.secondary_engine == args.engine:
        p.error("The second engine must differ from the primary engine")
    distinct = {}
    if args.distinct_scans:
        if not set(args.samples) <= {"validation", "test"}:
            p.error("--distinct-scans requires CORD validation or test samples")
        from receipt_images import distinct_cord
        distinct = distinct_cord(args.root)
    policy = "+".join(filter(None, [args.engine, args.secondary_engine]))
    counts = defaultdict(Counter)
    hints = defaultdict(Counter)
    comparisons = defaultdict(Counter)
    count_checks = defaultdict(Counter)
    seen = set()
    with args.csv.open("w", newline="") as out:
        log = csv.writer(out)
        log.writerow(["image_sha256", "engine", "sample", "reference", "role", "group", "result"])
        for sample in args.samples:
            files = distinct[sample] if args.distinct_scans else sample_files(args.root, sample, True)
            folder = args.cache / args.engine / sample
            for start in range(0, len(files), 20):
                batch = files[start:start+20]
                reads = [json.loads((folder/(f.stem+".json")).read_bytes()) for f in batch]
                if args.secondary_engine:
                    secondary = args.cache / args.secondary_engine / sample
                    reads = [paired_reading(read, json.loads((secondary/(f.stem+".json")).read_bytes()))
                             for f, read in zip(batch, reads, strict=True)]
                payload = "".join(map(encode, reads)).encode()
                lines = subprocess.check_output([args.runner, args.pack], input=payload).splitlines()
                for f, read, line in zip(batch, reads, lines, strict=True):
                    digest = sha256(f.read_bytes()).hexdigest()
                    if digest in seen:
                        raise ValueError("Image occurs in multiple samples")
                    seen.add(digest)
                    ann = json.loads(line)
                    if f.suffix == ".png":
                        hints[sample].update(inferred_counts(f, ann))
                    outcomes = list(audit(f, read, ann, comparisons[sample], count_checks[sample]))
                    if not outcomes:
                        log.writerow([digest, policy, sample, "", "", "", "no_target_reference"])
                    for name, role, group, result in outcomes:
                        counts[role][result] += 1
                        log.writerow([digest, policy, sample, name, role, group, result])
    for sample, tally in sorted(hints.items()):
        if tally:
            print(sample, "inferred quantities by price location", dict(tally))
    for sample, tally in sorted(count_checks.items()):
        if tally:
            print(sample, "count evidence by reference", dict(tally))
    for sample, tally in sorted(comparisons.items()):
        if tally:
            print(sample, "selected total by representation", dict(tally))
    for role, c in sorted(counts.items()):
        print(role, dict(c))


if __name__ == "__main__":
    main()
