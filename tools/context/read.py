"""Cache independent primary and sparse Tesseract passes outside the worktree."""
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


def capture(image):
    for mode in (6, 11):
        out = cache / f"{image.parent.name}-{image.stem}-{mode}.tsv"
        if not out.exists():
            data = subprocess.check_output(
                ["tesseract", str(image), "stdout", "-l", "eng", "--psm", str(mode), "tsv"],
                env=dict(os.environ, OMP_THREAD_LIMIT="1"))
            out.write_bytes(data)


if __name__ == "__main__":
    root, cache = map(Path, sys.argv[1:3])
    pattern = {"cord": "cord-v2/*/*.png", "sroie": "sroie2019/test/sroie_*.jpg"}[
        sys.argv[3] if len(sys.argv) > 3 else "cord"]
    cache.mkdir(exist_ok=True, parents=True)
    with ThreadPoolExecutor(4) as pool:
        list(pool.map(capture, sorted(root.glob(pattern))))
