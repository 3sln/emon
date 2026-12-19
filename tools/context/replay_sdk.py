"""Record a fixed OCR baseline and compare layered Rust SDK results on the same words."""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess

from receipt import gold, number
from heldout import cents


def score(image, result, baseline):
    metrics = Counter(documents=1, identical=int(result["model"] == baseline))
    cord = image.suffix == ".png"
    truth = image.with_suffix(".json")
    fields = gold(truth) if cord else []
    if cord:
        if not fields:
            return metrics
    else:
        value = cents(json.loads(truth.read_text())["entities"].get("total") or "")
        if value is None:
            return metrics

    def correct(row):
        if not cord:
            return cents(row["value"]) == value
        a, b, d, e = row["box"]
        # Record at the default 300 dpi. Map centipoints to the image's pixel coordinates.
        return any(n == number(row["value"]) and x <= (a+d)/48 <= right
                   and y <= (b+e)/48 <= bottom for n, x, y, right, bottom in fields)

    metrics["valid"] += 1
    candidates = [r for r in result["interpretation"]["rows"]
                  if r["role"] in ("total", "amount_due") and r["selected"]]
    metrics["any_correct"] += any(map(correct, candidates))
    if candidates:
        best = max(candidates, key=lambda r: r["score"])
        metrics["correct" if correct(best) else "wrong"] += 1
        if best.get("conflict"):
            metrics["conflict_correct" if correct(best) else "conflict_wrong"] += 1
        if not correct(best) and any(map(correct, best.get("alternatives", []))):
            metrics["recoverable"] += 1
        if "check" in best:
            metrics["checked_correct" if correct(best) else "checked_wrong"] += 1
        if "corroboration" in best:
            metrics["cash_correct" if correct(best) else "cash_wrong"] += 1
    else:
        metrics["abstain"] += 1
    return metrics


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("cache", type=Path)
    p.add_argument("lexicon", type=Path)
    p.add_argument("--driver", type=Path, default=Path(".cache/emon-rs/target/release/emon-rs"))
    p.add_argument("--extra", type=Path, help="also score the same OCR with this additional shard")
    p.add_argument("--reference", type=Path)
    p.add_argument("--tessdata", type=Path)
    p.add_argument("--sample", choices=["cord", "sroie", "reserve", "verification", "transfer"], required=True)
    args = p.parse_args()
    if args.sample == "cord":
        files = sorted((args.root/"cord-v2/test").glob("cord_*.png"))
    else:
        images = sorted((args.root/"sroie2019/test").glob("sroie_*.jpg"))
        files = {"sroie": images[:60], "reserve": images[-60:],
                 "verification": images[120:180], "transfer": images[200:260]}[args.sample]
    assert len(files) == (100 if args.sample == "cord" else 60)

    def evaluate(image):
        path = args.cache/image.stem
        path.mkdir(parents=True, exist_ok=True)
        opts = ["--lang=eng", "--detail=lines"]
        if args.reference:
            if not args.tessdata or (path/"record").exists():
                raise ValueError("Recording requires --tessdata and a fresh directory")
            cmd = [args.reference, *opts, f"--tesseract={args.tessdata}", f"--record={path}/record", image]
            with (path/"log").open("wb") as log:
                (path/"model.json").write_bytes(subprocess.check_output(cmd, stderr=log, timeout=150))
        cmd = [args.driver, *opts, "--out=semantic", f"--replay={path}/record",
               f"--lexicon={args.lexicon}", image]
        data = subprocess.check_output(cmd, timeout=150)
        (path/"result.json").write_bytes(data)
        baseline = json.loads((path/"model.json").read_bytes())
        metrics = score(image, json.loads(data), baseline)
        if args.extra:
            data = subprocess.check_output([*cmd[:-1], f"--lexicon={args.extra}", image], timeout=150)
            (path/"extra.json").write_bytes(data)
            extra = score(image, json.loads(data), baseline)
            metrics.update({"extra_"+key: count for key, count in extra.items()})
            metrics["gained"] += extra["correct"] > metrics["correct"]
            metrics["lost"] += extra["correct"] < metrics["correct"]
        return metrics

    with ThreadPoolExecutor(4) as pool:
        print(args.sample, sum(pool.map(evaluate, files), Counter()))


if __name__ == "__main__":
    main()
