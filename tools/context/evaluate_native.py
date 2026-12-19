"""Score cached OCR using the generated passes. No reference data reaches the engine."""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
import re
from pathlib import Path
import subprocess

from heldout import cents, digest, disjoint
from native_receipts import driver_command, images
from receipt import gold, number
from replay_sdk import score


def encode(read):
    runs = {r["id"]: r["pass"] for r in read["runs"]}
    lines = [str(len(read["words"]))]
    for w in read["words"]:
        values = [w["page"], w["line"], *w["box"], w["confidence"], w["run"],
                  int(runs.get(w["run"]) == "seal-strip"), *map(ord, w["text"])]
        lines.append(" ".join(map(str, values)))
    return "\n".join(lines) + "\n"


def sample_files(root, sample, unique):
    files = images(root, sample)
    other = {"holdout": "reserve", "blind": "dev", "validation": "test"}.get(sample)
    if other:
        disjoint(map(digest, files), map(digest, images(root, other)))
    if unique:
        seen = {}
        for f in files:
            seen.setdefault(digest(f), f)
        return list(seen.values())
    return files


def receipt_cents(text):
    """Secondary SROIE metric only. Keep the original strict scorer unchanged."""
    text = text.strip().removeprefix("$").strip()
    if re.fullmatch(r"[0-9]+,[0-9]{2}", text):
        text = text.replace(",", ".")
    return cents(text)


def diagnose(ann, read, expected):
    """Partition each scorable receipt by the furthest matching observation."""
    candidates = [r for r in ann["rows"] if r["selected"] and r["role"] in ("total", "amount_due")]
    pick = max(candidates, key=lambda r: r["score"], default=None)
    if pick and receipt_cents(pick["value"]) == expected:
        return "normalized_correct"
    if any(receipt_cents(r["value"]) == expected for r in candidates):
        return "ranking"
    if any(receipt_cents(r["value"]) == expected for r in ann["fields"]):
        return "linked_only"
    if any(receipt_cents(w["text"]) == expected for w in read["words"]):
        return "word_only"
    return "no_single_match"


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("cache", type=Path)
    p.add_argument("engine", choices=["vision", "ppocr"])
    p.add_argument("sample", choices=["holdout", "reserve", "dev", "blind", "test", "validation", "nordic"])
    p.add_argument("packs", type=Path, nargs="+")
    p.add_argument("--runner", default=".cache/runner-bin")
    p.add_argument("--live", action="store_true", help="also score the full native Rust SDK")
    p.add_argument("--unique", action="store_true", help="keep the first image per SHA-256")
    p.add_argument("--errors", action="store_true", help="inspect development examples")
    args = p.parse_args()
    files = sample_files(args.root, args.sample, args.unique)
    folder = args.cache / args.engine / args.sample
    data = [json.loads((folder / (f.stem + ".json")).read_bytes()) for f in files]
    if not data or not any(read["words"] for read in data):
        raise ValueError("No OCR evidence")
    out = subprocess.check_output([args.runner, *args.packs],
                                  input="".join(map(encode, data)).encode())
    if args.live:
        command = [*driver_command(args.engine), "--out=annotations",
                   *(f"--lexicon={path}" for path in args.packs)]

        def live(image):
            return json.loads(subprocess.check_output([*command, image], timeout=150))

        with ThreadPoolExecutor(max_workers=3) as pool:
            annotations = dict(zip(files, pool.map(live, files), strict=True))
    total = Counter()
    native = Counter()
    for f, read, line in zip(files, data, out.splitlines(), strict=True):
        ann = json.loads(line)
        if args.live:
            actual = annotations[f]
            native["same_rows"] += ann["rows"] == actual["rows"]
            if args.sample != "nordic":
                result = score(f, {"model": None, "interpretation": actual}, None)
                del result["identical"]
                native.update(result)
        rows = [(r["role"], r["value"]) for r in ann["rows"] if r["selected"]]
        if args.sample == "nordic":
            print(f.stem, ann["locale"], rows)
            continue
        metrics = score(f, {"model": None, "interpretation": ann}, None)
        del metrics["identical"]
        if metrics["valid"]:
            truth = f.with_suffix(".json")
            if f.suffix == ".png":
                parse = number
                values = {field[0] for field in gold(truth)}
            else:
                parse = cents
                values = {cents(json.loads(truth.read_bytes())["entities"]["total"])}
                metrics[diagnose(ann, read, next(iter(values)))] += 1
            metrics["seen"] += any(parse(w["text"]) in values for w in read["words"])
            metrics["linked"] += any(parse(r["value"]) in values for r in ann["fields"])
            if args.errors and not metrics["correct"]:
                print(f.stem, values, rows)
        total.update(metrics)
    if args.live:
        print(args.engine, args.sample, "full SDK", native)
    if total:
        print(args.engine, args.sample, total)


if __name__ == "__main__":
    main()
