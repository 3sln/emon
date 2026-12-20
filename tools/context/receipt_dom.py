"""Screen resolved receipt DOMs for repeated text across consecutive photos."""
import argparse
from collections import Counter, defaultdict
import json
import subprocess
from tempfile import TemporaryDirectory
from pathlib import Path


def inspect(document):
    """Count long repeated fragments once per seam, excluding the drop ledger."""
    pages = defaultdict(list)
    stats = Counter(documents=1)

    def visit(node):
        if node["kind"] in ("table", "row", "break"):
            stats[node["kind"]] += 1
        if node.get("text"):
            sources = {box[0] for box in node.get("at", [])}
            if len(sources) == 1:
                pages[next(iter(sources))].append(node["text"])
        for child in node.get("children", []):
            visit(child)

    visit(document["body"])
    previous = set()
    for page in document["pages"]:
        text = "".join(c for c in "".join(pages[page["n"]]).casefold() if c.isalnum())
        spans = {text[i:i + 20] for i in range(len(text) - 19)}
        if previous & spans:
            stats["repeat_seams"] += 1
        previous = spans
    stats["seams"] = len(document["pages"]) - 1
    stats["with_repeat"] = int(bool(stats["repeat_seams"]))
    stats["with_table"] = int(bool(stats["table"]))
    stats["with_drop"] = int(any(d["reason"] == "seam-duplicate" for d in document.get("dropped", [])))
    return stats


def photos(image, driver, pack, jitter):
    """Read three overlapping JPEGs independently in one ordered document."""
    dims = subprocess.check_output(["magick", "identify", "-format", "%w %h", image])
    width, height = map(int, dims.split())
    with TemporaryDirectory() as tmp:
        shots = []
        for i, (top, bottom) in enumerate([(0, .48), (.34, .80), (.66, 1)]):
            a, b = int(height * top), int(height * bottom)
            target = Path(tmp) / f"{i}.jpg"
            options = []
            if jitter:
                options = ["-resize", ("104%", "97%", "101%")[i], "-background", "white",
                           "-rotate", ("1.1", "-1.5", "0.7")[i],
                           "-brightness-contrast", ("3x2", "-4x-3", "1x1")[i]]
            subprocess.run(["magick", image, "-crop", f"{width}x{b-a}+0+{a}", "+repage",
                            *options, "-quality", "91", target], check=True)
            shots.append(target)
        return json.loads(subprocess.check_output([
            driver.resolve(), "--ocr-engine=apple-vision", "--out=resolved",
            f"--lexicon={pack}", "--images", *shots]))["document"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", nargs="+", type=Path)
    parser.add_argument("--vision", type=Path, help="Rust Vision driver for source images")
    parser.add_argument("--pack", type=Path)
    parser.add_argument("--jitter", action="store_true")
    args = parser.parse_args()
    if bool(args.vision) != bool(args.pack) or (args.jitter and not args.vision):
        parser.error("image mode requires --vision and --pack")
    total = Counter()
    for path in args.files:
        if args.vision:
            document = photos(path, args.vision, args.pack, args.jitter)
        else:
            model = json.loads(path.read_bytes())
            document = model.get("document", model)
        counts = inspect(document)
        print(path.name, dict(counts))
        total.update(counts)
    print("total", dict(total))
