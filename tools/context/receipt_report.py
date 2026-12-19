"""Summarize receipt_cases CSVs by image and engine without dropping difficult cases."""
import argparse
from collections import Counter, defaultdict
import csv
from pathlib import Path


def affected_roles(rows):
    """Count a role once per receipt, including unmatched predictions."""
    return {r["role"] for r in rows if r["role"] and r["result"] != "correct"}


def summarize(rows):
    states = Counter(r["result"] for r in rows)
    fields = [r for r in rows if r["reference"]]
    groups = [r for r in rows if r["role"] == "item_group"]
    pending = sorted({r["role"] for r in fields if r["result"] != "correct"})
    complete = sum(r["result"] == "correct" for r in groups)
    if not fields:
        status = "no_targets"
    elif pending or complete < len(groups):
        status = "open"
    elif states["unmatched_prediction"]:
        status = "check_extras"
    else:
        status = "matched"
    return dict(status=status, fields=len(fields),
                matched_fields=sum(r["result"] == "correct" for r in fields),
                groups=len(groups), matched_groups=complete,
                pending_roles=" ".join(pending), extras=states["unmatched_prediction"],
                visible_misses=states["observed_word"] + states["observed_span"],
                wrong_values=states["wrong_value"], unresolved=states["unresolved"],
                empty=states["empty_reference"], unsupported=states["unsupported_reference"])


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("inputs", type=Path, nargs="+")
    p.add_argument("--csv", type=Path, required=True)
    args = p.parse_args()
    documents = {}
    affected = defaultdict(Counter)
    for path in args.inputs:
        batch = defaultdict(list)
        with path.open(newline="") as src:
            for row in csv.DictReader(src):
                batch[row["engine"], row["image_sha256"]].append(row)
        for key, rows in batch.items():
            if key in documents or len({r["sample"] for r in rows}) != 1:
                raise ValueError(f"Duplicate receipt {key}")
            affected[rows[0]["sample"], key[0]].update(sorted(affected_roles(rows)))
            documents[key] = dict(engine=key[0], image_sha256=key[1], sample=rows[0]["sample"],
                                  **summarize(rows))
    totals = defaultdict(Counter)
    with args.csv.open("w", newline="") as out:
        writer = csv.DictWriter(out, fieldnames=["engine", "image_sha256", "sample", *summarize([])])
        writer.writeheader()
        for key in sorted(documents):
            doc = documents[key]
            writer.writerow(doc)
            totals[doc["sample"], doc["engine"]][doc["status"]] += 1
    for key, counts in sorted(totals.items()):
        print(*key, dict(counts))
        print(*key, "receipts affected by role", dict(affected[key].most_common()))


if __name__ == "__main__":
    main()
