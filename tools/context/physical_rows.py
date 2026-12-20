"""Offline ablation for physical price rows. Never changes the saved OCR reading."""
import argparse
from collections import Counter, defaultdict
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess

from evaluate_native import encode, sample_files
from receipt_cases import audit
from receipt_images import distinct_cord


def numeric(word):
    return re.fullmatch(r"[\d,.: ]+", word["text"])


def midpoint(word):
    _, top, _, bottom = word["box"]
    return (top + bottom) / 2


def inside_region(word, source):
    left, top, right, bottom = word["box"]
    x0, y0, x1, y1 = source["box"]
    overlap = max(0, min(right, x1) - max(left, x0)) * max(0, min(bottom, y1) - max(top, y0))
    return overlap > .65 * (right - left) * (bottom - top)


def price_pair(source, pool, height):
    """A pair must come from one observation pass and cover the same column."""
    left, top, right, bottom = source["box"]
    candidates = []
    for word in pool:
        if not top < midpoint(word) < bottom:
            continue
        x0, _, x1, _ = word["box"]
        if min(right, x1) - max(left, x0) <= .55 * max(right - left, x1 - x0):
            continue
        text = word["text"].replace(" ", "")
        if re.fullmatch(r"\d+(?:[.,]\d+)*[a-zA-Z]?", text):
            candidates.append(dict(word, text=text))
    if len(candidates) != 2:
        return
    first, second = sorted(candidates, key=midpoint)
    if not .55 * height < midpoint(second) - midpoint(first) < 1.9 * height:
        return
    if abs(first["box"][2] - second["box"][2]) > height:
        return
    if all(re.fullmatch(r"\d+(?:[.,]\d{2,3})+", w["text"]) for w in candidates):
        return first, second


def regroup(read, probe, mode):
    """Project a temporary reading for the runner. Original IDs belong to the unmodified input."""
    height = probe["height"] * 24
    if not height:
        return read
    runs = defaultdict(list)
    for word in read["words"]:
        runs[word["run"]].append(word)
    primary = runs.pop(0, [])
    pools = list(runs.values()) if mode == "cached" else [probe["words"]]
    splits = {}
    for source in primary:
        left, top, right, bottom = source["box"]
        if bottom - top < 1.45 * height or not numeric(source):
            continue
        # A neighbouring numeric fragment may be part of this same price.
        if any(other is not source and numeric(other)
               and abs(midpoint(other) - midpoint(source)) < .5 * height
               and max(left - other["box"][2], other["box"][0] - right) < .5 * height
               for other in primary):
            continue
        pairs = [pair for pool in pools if (pair := price_pair(source, pool, height))]
        if len({tuple(w["text"] for w in pair) for pair in pairs}) != 1:
            continue
        if any(inside_region(source, old) or inside_region(old, source) for old, _ in splits.values()):
            return read
        splits[source["id"]] = source, pairs[0]
    if not splits:
        return read
    projected = []
    line = max(w["line"] for w in read["words"]) + 1
    for word in read["words"]:
        if word["id"] in splits:
            _, (first, second) = splits[word["id"]]
            projected.extend([dict(first, page=word["page"], run=0, line=word["line"]),
                              dict(second, page=word["page"], run=0, line=line)])
            line += 1
        elif mode == "region" and word["run"] and numeric(word) and any(
                inside_region(word, source) for source, _ in splits.values()):
            # The alternate spans both rows or represents just part of a merged value.
            continue
        else:
            projected.append(word)
    return dict(read, words=projected)


def compare(before, after):
    changes = Counter()
    def references(rows):
        return [r for r in rows if r[3] != "unmatched_prediction"]

    def unmatched(rows):
        return Counter(r[1] for r in rows if r[3] == "unmatched_prediction")

    for old, new in zip(references(before), references(after), strict=True):
        if old[:3] != new[:3]:
            raise ValueError("Reference rows changed")
        if (old[3] == "correct") != (new[3] == "correct"):
            changes[("gain." if new[3] == "correct" else "loss.") + old[1]] += 1
    for prefix, delta in [("extra.", unmatched(after) - unmatched(before)),
                          ("removed.", unmatched(before) - unmatched(after))]:
        for role, count in delta.items():
            changes[prefix + role] += count
    return changes


def kin_input(read, probe):
    """Append one auxiliary run. Preserve the first N words on abstention."""
    run = max([0] + [w["run"] for w in read["words"]] + [r["id"] for r in read["runs"]]) + 1
    extra = [dict(w, run=run, page=1) for w in probe["words"]]
    combined = dict(read, words=read["words"] + extra)
    count, body = encode(combined).split("\n", 1)
    return f'{count} {len(read["words"])} {probe["height"] * 24}\n{body}'


def replay_recorded(folder, runner, pack):
    """Score the separately selected cases. Never pool these with frequency estimates."""
    manifest = json.loads((folder / "SOURCE.json").read_bytes())
    stats = Counter()
    for case in manifest["cases"]:
        image = folder / case["file"]
        if sha256(image.read_bytes()).hexdigest() != case["sha256"]:
            raise ValueError(f"Changed receipt {image.name}")
        read = json.loads(image.with_suffix(".reading.json").read_bytes())
        probe = json.loads(image.with_suffix(".probe.json").read_bytes())
        projected = regroup(read, probe, "region")
        if projected is read:
            raise ValueError(f"No longer a candidate: {image.name}")
        payload = encode(read) + encode(projected) + kin_input(read, probe)
        base, reference, actual = subprocess.check_output(
            [runner.resolve(), pack], input=payload.encode()).splitlines()
        if actual != reference:
            raise ValueError(f"Kin and reference projections disagree: {image.name}")
        stats["scans"] += 1
        stats.update(compare(list(audit(image, read, json.loads(base))),
                             list(audit(image, projected, json.loads(actual)))))
    return stats


def verify_corpus(folder, runner, pack):
    """Replay archived automatic probes separately from the older Swift experiment."""
    groups = defaultdict(Counter)
    seen = set()
    for case in json.loads((folder / "manifest.json").read_bytes()):
        def checked(path, expected):
            data = path.read_bytes()
            if sha256(data).hexdigest() != expected:
                raise ValueError(f"Changed verification input {path.name}")
            return data

        image = folder.parent / case["image"]
        checked(image, case["sha256"])
        if case["image"] in seen:
            raise ValueError("Repeated verification path")
        seen.add(case["image"])
        inputs = {k: json.loads(checked(folder / case[k], case[k + "Sha256"]))
                  for k in ("reading", "probe", "resolved") if k in case}
        stats = groups[case["group"]]
        stats["scans"] += 1
        read = inputs["reading"]
        rows = inputs.get("resolved", {}).get("index", {}).get("priceRows")
        if rows:
            stats["live_splits"] += 1
            if rows["originalCount"] != len(read["words"]):
                raise ValueError("Source count changed")
            for obs in rows["observations"]:
                if obs["kind"] in ("merged", "alternative"):
                    source = read["words"][obs["id"]]
                    if any(source[k] != obs[k] for k in ("text", "box", "confidence", "run")):
                        raise ValueError("Price source changed")
        if "probe" not in inputs:
            continue
        probe = inputs["probe"]
        stats.update(active=1, requests=probe["requests"])
        projected = regroup(read, probe, "region")
        payload = encode(read) + encode(projected) + kin_input(read, probe)
        base, reference, actual = subprocess.check_output(
            [runner.resolve(), pack], input=payload.encode()).splitlines()
        if actual != reference or (projected is not read) != bool(rows):
            raise ValueError(f"Projection changed for {image.name}")
        if rows:
            stats.update(compare(list(audit(image, read, json.loads(base))),
                                 list(audit(image, projected, json.loads(actual)))))
    return groups


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--verification", action="store_true", help="Verify the automatic recovery corpus")
    mode.add_argument("--recorded", action="store_true", help="Replay the selected cases without Vision")
    for arg in ("root", "cache", "probe"):
        parser.add_argument(arg, type=Path, nargs="?" if arg != "root" else None)
    parser.add_argument("runner", type=Path)
    parser.add_argument("pack", type=Path)
    args = parser.parse_args()
    if args.verification:
        if args.cache or args.probe:
            parser.error("--verification takes only the case directory, runner and pack")
        print(json.dumps(verify_corpus(args.root, args.runner, args.pack), sort_keys=True))
        return
    if args.recorded:
        if args.cache or args.probe:
            parser.error("--recorded takes only the case directory, runner and pack")
        print("selected", json.dumps(replay_recorded(args.root, args.runner, args.pack), sort_keys=True))
        return
    if not args.cache or not args.probe:
        parser.error("Live replay requires a cache directory and Vision probe")
    files = distinct_cord(args.root)
    for split in ("holdout", "blind", "dev", "reserve"):
        files[split] = sample_files(args.root, split, True)
    seen = set()
    with subprocess.Popen([args.probe.resolve()], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True) as process:
        for split, paths in files.items():
            stats = Counter()
            for path in paths:
                digest = sha256(path.read_bytes()).digest()
                if digest in seen:
                    continue
                seen.add(digest)
                read = json.loads((args.cache / "vision" / split / (path.stem + ".json")).read_bytes())
                if any(w["page"] != 1 for w in read["words"]):
                    raise ValueError("Expected single-page receipt")
                payload = dict(path=str(path), words=[w for w in read["words"] if w["run"] == 0])
                print(json.dumps(payload), file=process.stdin, flush=True)
                probe = json.loads(process.stdout.readline())
                stats.update(scans=1, requests=probe["requests"], active=int(bool(probe["requests"])))
                variants = {"baseline": read}
                for mode in ("cached", "split", "region"):
                    candidate = regroup(read, probe, mode)
                    if candidate is not read:
                        variants[mode] = candidate
                if len(variants) == 1 and not probe["words"]:
                    continue
                data = "".join(map(encode, variants.values())).encode()
                data += kin_input(read, probe).encode()
                variants["kin"] = variants.get("region", read)
                lines = subprocess.check_output([args.runner.resolve(), args.pack], input=data).splitlines()
                if lines[-1] != lines[list(variants).index("region") if "region" in variants else 0]:
                    stats["kin.different"] += 1
                scored = {key: list(audit(path, variants[key], json.loads(line)))
                          for key, line in zip(variants, lines, strict=True)}
                baseline = scored.pop("baseline")
                for key, rows in scored.items():
                    if key == "kin" and lines[-1] == lines[0]:
                        continue
                    stats[key + ".scans"] += 1
                    for metric, count in compare(baseline, rows).items():
                        stats[key + "." + metric] += count
            print(split, json.dumps(stats, sort_keys=True), flush=True)
        process.stdin.close()
        if process.wait():
            raise RuntimeError("Vision probe failed")


if __name__ == "__main__":
    main()
