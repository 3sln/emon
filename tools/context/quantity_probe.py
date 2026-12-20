"""Offline receipt digit experiment. No SDK output or OCR cache is changed."""
import argparse
from collections import Counter
import json
from pathlib import Path
import re
import subprocess

import numpy as np

from evaluate_native import encode
from purchase_rows import purchases
from receipt_cases import audit, inside, parse, references
from receipt_images import distinct_cord


def grayscale(path):
    data = subprocess.check_output(["magick", str(path), "-strip", "-colorspace", "Gray",
                                    "-depth", "8", "pgm:-"])
    magic, size, depth, raw = data.split(b"\n", 3)
    if magic != b"P5" or depth != b"255":
        raise ValueError("Expected an 8-bit PGM")
    width, height = map(int, size.split())
    return np.frombuffer(raw, np.uint8).reshape(height, width)


def center(cell):
    # Native CORD captures are 300 dpi, with boxes in hundredths of points.
    l, t, r, b = cell["box"]
    return (l+r)/48, (t+b)/48, (b-t)/24


def spans(mask):
    edges = np.flatnonzero(np.diff(np.r_[0, mask, 0]))
    return zip(edges[::2], edges[1::2])


def extract(image, x, y, height):
    """Find isolated ink near the proposed centre and sample its silhouette."""
    left, top = max(0, round(x-.82*height)), max(0, round(y-.85*height))
    crop = image[top:max(0, round(y+.85*height)), left:max(0, round(x+.82*height))]
    if min(crop.shape) < 10:
        return None
    dark, light = np.percentile(crop, [3, 85])
    if light-dark < 30:
        return None
    ink = crop < (dark+light)*.5
    rows, cols = crop.shape
    mid = ink[round(.28*rows):round(.72*rows)]
    for a, b in sorted(spans(mid.any(axis=0)), key=lambda pair: abs(sum(pair)-cols)):
        if abs(a+b-cols) > .9*height or not 2 <= b-a <= .9*height:
            continue
        pad = round(height*.06)
        for c, d in spans(ink[:, max(0, a-pad):b+pad].any(axis=1)):
            if not .42*height <= d-c <= 1.35*height or abs(c+d-rows) > .8*height or c == 0 or d == rows:
                continue
            occupied = ink[c:d].any(axis=0)
            start, end = a, b
            while start and occupied[start-1]:
                start -= 1
            while end < cols and occupied[end]:
                end += 1
            if start == 0 or end == cols or end-start > .95*(d-c):
                continue
            indices = np.arange(20)
            mask = ink[c:d, start:end][np.ix_(indices*(d-c)//20, indices*(end-start)//20)]
            box = (left+start, top+c, left+end, top+d)
            return mask, (end-start)/(d-c), box
    return None


def similarity(template, patch):
    a, ratio_a, _ = template
    b, ratio_b, _ = patch
    union = (a | b).sum()
    if not union:
        return 0
    return (a & b).sum()/union * min(ratio_a/ratio_b, ratio_b/ratio_a)**.5


def anchors(items):
    for item in items:
        q = item.get("quantity", {})
        if not re.fullmatch("[1-9]", q.get("value", "")):
            continue
        x, y, h = center(q)
        word = item["description"]["sources"][0]
        gap = word["box"][0]/24 - x
        dy = center(word)[1] - y
        if abs(dy) <= .65*h and .3*h < gap < 6*h:
            yield q["value"], x, y, h, gap, dy


def proposals(items, patch, guarded):
    """Do not feed recovered digits back in as templates."""
    examples = list(anchors(items))
    occupied = [center(item["quantity"]) for item in items if "quantity" in item]
    for item in items:
        if "quantity" in item:
            continue
        words = item["description"]["sources"]
        _, y, h = center(words[0])
        left = words[0]["box"][0]/24
        price_y = center(item["line_total"])[1]
        if guarded and any(abs(center(w)[1]-price_y) > .3*h for w in (words[0], words[-1])):
            continue
        scores = []
        for value, x, ty, th, gap, dy in examples:
            cx = left-gap
            if abs(cx-x) > 1.1*th or abs(y-ty) < th*.65 or not .55*h < th < 1.5*h:
                continue
            template = patch(x, ty, th)
            candidate = patch(cx, y-dy, th)
            if template is None or candidate is None or candidate[2][2] >= left:
                continue
            scores.append((similarity(template, candidate), value, candidate[2]))
        if not scores:
            continue
        score, value, box = max(scores)
        if score < .60 or any(v != value and s >= score-.1 for s, v, _ in scores):
            continue
        l, t, r, b = box
        px, py = (l+r)/2, (t+b)/2
        if guarded and any(abs(px-ox) < .5*h and abs(py-oy) < .5*h for ox, oy, _ in occupied):
            continue
        occupied.append((px, py, b-t))
        yield item, dict(value=value, box=[v*24 for v in box])


def mask_counts(items, patch, path):
    """Hide one printed count at a time. Only score originally correct single digits."""
    predictions = []
    for i, item in enumerate(items):
        q = item.get("quantity")
        if not q or not re.fullmatch("[1-9]", q["value"]):
            continue
        trial = list(items)
        trial[i] = dict(item)
        del trial[i]["quantity"]
        recovered = next((cell for row, cell in proposals(trial, patch, True) if row is trial[i]), None)
        predictions.append((q, recovered))
    boxes = [(parse(role, text, True), box) for name, role, text, box, _ in
             references(path.with_suffix(".json"), True) if name == "menu.cnt" and box]
    tally = Counter()
    for q, recovered in predictions:
        locations = [box for value, box in boxes if value == int(q["value"]) and inside(q, box)]
        if len(locations) != 1:
            continue
        label = "one" if q["value"] == "1" else "other"
        tally[label+"_hidden"] += 1
        if recovered:
            correct = recovered["value"] == q["value"] and inside(recovered, locations[0])
            tally[label+("_correct" if correct else "_incorrect")] += 1
    return tally


def measure(path, read, ann):
    image = None
    patches = {}

    def patch(x, y, h):
        nonlocal image
        if image is None:
            image = grayscale(path)
        if (x, y, h) not in patches:
            patches[x, y, h] = extract(image, x, y, h)
        return patches[x, y, h]

    results = {}
    # The shadow cells have pixel evidence only. Keep them out of the SDK and
    # project each table separately, with original modifier ownership.
    for guarded in (False, True):
        rows = []
        added = Counter()
        for section in ann["sections"]:
            for table in section["tables"]:
                if table["annotations"].get("role") != "line_items":
                    continue
                items = purchases({"sections": [{"tables": [table]}]})
                for item, cell in proposals(items, patch, guarded):
                    item["quantity"] = cell
                    added[cell["value"]] += 1
                rows.extend(items)
        results[guarded] = (rows, added)
    masked = Counter()
    for section in ann["sections"]:
        for table in section["tables"]:
            if table["annotations"].get("role") == "line_items":
                masked.update(mask_counts(purchases({"sections": [{"tables": [table]}]}), patch, path))
    if not any(added for _, added in results.values()):
        return {"masked": masked}
    before = Counter(audit(path, read, ann))
    report = {"masked": masked}
    for guarded, (rows, added) in results.items():
        after = Counter(audit(path, read, dict(lineItems=rows, rows=ann["rows"])))
        tally = Counter({"predictions": sum(added.values()), "documents": int(bool(added))})
        for (name, role, group, outcome), count in (after-before).items():
            if outcome == "correct":
                tally[role] += count
            elif outcome in ("unmatched_prediction", "split_across_items"):
                tally[outcome] += count
        tally["lost"] = sum(n for key, n in (before-after).items() if key[-1] == "correct")
        tally["new_clean"] = int(all(k[-1] == "correct" for k in after) and before != after)
        report[guarded] = tally
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("cache", type=Path)
    parser.add_argument("runner")
    parser.add_argument("pack")
    args = parser.parse_args()
    for sample, files in distinct_cord(args.root).items():
        for engine in ("vision", "ppocr"):
            totals = {False: Counter(), True: Counter(), "masked": Counter()}
            for start in range(0, len(files), 20):
                batch = files[start:start+20]
                reads = [json.loads((args.cache/engine/sample/(f.stem+".json")).read_bytes()) for f in batch]
                payload = "".join(map(encode, reads)).encode()
                lines = subprocess.check_output([args.runner, args.pack], input=payload).splitlines()
                for path, read, line in zip(batch, reads, lines, strict=True):
                    for guarded, counts in measure(path, read, json.loads(line)).items():
                        totals[guarded].update(counts)
            for guarded, counts in totals.items():
                label = "masked" if guarded == "masked" else "guarded" if guarded else "raw"
                print(sample, len(files), engine, label, dict(counts), flush=True)


if __name__ == "__main__":
    main()
