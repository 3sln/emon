"""Post-hoc error attribution on the frozen SROIE verification slice."""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess

from heldout import cents


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("cache", type=Path)
    p.add_argument("--driver", type=Path, default=Path(".cache/emon-rs/target/release/emon-rs"))
    args = p.parse_args()
    files = sorted((args.root/"sroie2019/test").glob("sroie_*.jpg"))[120:180]
    assert len(files) == 60

    def inspect(image):
        path = args.cache/image.stem
        expected = cents(json.loads(image.with_suffix(".json").read_text())["entities"].get("total") or "")
        if expected is None:
            return "unscorable"
        result = json.loads((path/"result.json").read_bytes())
        fields = result["interpretation"]["rows"]
        totals = [r for r in fields if r["role"] in ("total", "amount_due") and r["selected"]]
        if totals and cents(max(totals, key=lambda r: r["score"])["value"]) == expected:
            return "ranked_first"
        if any(cents(r["value"]) == expected for r in fields):
            return "other_field_or_alternative"
        cmd = [args.driver, "--lang=eng", "--detail=lines", "--out=reading",
               f"--replay={path}/record", image]
        words = json.loads(subprocess.check_output(cmd, timeout=150))["words"]
        if any(cents(w["text"]) == expected for w in words):
            return "single_word_anywhere"
        for i, w in enumerate(words):
            for n in (2, 3):
                part = words[i:i+n]
                if all(a["run"] == w["run"] and a["page"] == w["page"] for a in part):
                    if cents("".join(a["text"] for a in part)) == expected:
                        return "adjacent_fragments_anywhere"
        return "no_strict_match"

    with ThreadPoolExecutor(4) as pool:
        print(Counter(pool.map(inspect, files)))


if __name__ == "__main__":
    main()
