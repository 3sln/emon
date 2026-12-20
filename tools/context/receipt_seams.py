"""Isolate page-boundary effects by reusing the same normalized OCR words."""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import subprocess

from evaluate_native import encode
from receipt_cases import audit, purchases


def split(read, count, overlap):
    """Ordered shots, with independent page-local coordinates and run IDs."""
    words = read["words"]
    top = min(w["box"][1] for w in words)
    span = max(w["box"][3] for w in words) - top
    runs, pieces, offsets = [], [], {}
    for i in range(count):
        start = top + max(0, int(span * (i / count - overlap / 2)))
        end = top + int(span * ((i + 1) / count + overlap / 2))
        offsets[i + 1] = start
        ids = {}
        for run in read["runs"]:
            ids[run["id"]] = len(runs)
            runs.append(dict(run, page=i + 1, id=len(runs)))
        for word in words:
            x, y, r, b = word["box"]
            if 2 * start <= y + b < 2 * end:
                pieces.append(dict(word, page=i + 1, id=len(pieces), run=ids[word["run"]],
                                   box=[x, y - start, r, b - start]))
    return dict(words=pieces, runs=runs), offsets


def restore(value, offsets, page=None):
    """Back-project predictions only for matching the original image labels."""
    if isinstance(value, list):
        for child in value:
            restore(child, offsets, page)
    elif isinstance(value, dict):
        page = value.get("page", page)
        if "box" in value:
            for j in (1, 3):
                value["box"][j] += offsets[page]
        for child in value.values():
            restore(child, offsets, page)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("financial", type=Path)
    p.add_argument("runner", type=Path)
    p.add_argument("pack", type=Path)
    args = p.parse_args()
    source = args.financial / "price-row-verification"
    stats = defaultdict(Counter)
    with subprocess.Popen([args.runner.resolve(), args.pack], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as runner:
        for case in json.loads((source / "manifest.json").read_bytes()):
            if case["group"] != "benchmark":
                continue
            image = args.financial / case["image"]
            read = json.loads((source / case["reading"]).read_bytes())
            if not read["words"]:
                continue
            dataset = "CORD" if image.suffix == ".png" else "SROIE"
            for mode, (data, offsets) in [
                ("whole", (read, {1: 0})), ("two", split(read, 2, 0)),
                ("two-overlap", split(read, 2, .14)), ("three-overlap", split(read, 3, .14))
            ]:
                runner.stdin.write(encode(data))
                runner.stdin.flush()
                ann = json.loads(runner.stdout.readline())
                restore(ann, offsets)
                counter = stats[dataset, mode]
                counter.update(scans=1, items=len(purchases(ann)))
                results = list(audit(image, read, ann))
                matched = {(i, role) for i, (_, role, _, state) in enumerate(results) if state == "correct"}
                if mode == "whole":
                    base = matched
                for key, values in [("correct", matched), ("loss", base - matched), ("gain", matched - base)]:
                    counter.update(key + "." + role for _, role in values)
                counter.update("extra." + role for _, role, _, state in results if state == "unmatched_prediction")
        runner.stdin.close()
        if runner.wait():
            raise RuntimeError("receipt runner failed")
    for key, counts in stats.items():
        print(*key, json.dumps(counts, sort_keys=True))


if __name__ == "__main__":
    main()
