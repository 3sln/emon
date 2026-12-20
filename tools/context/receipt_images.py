"""Visual duplicate guard for CORD replays. Reads images only, never labels."""
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
import subprocess

from evaluate_native import sample_files


def thumbnail(path):
    data = subprocess.check_output([
        "magick", str(path), "-strip", "-colorspace", "Gray", "-depth", "8",
        "-print", "%w %h\\n", "-resize", "64x64!", "gray:-",
    ])
    size, pixels = data.split(b"\n", 1)
    width, height = map(int, size.split())
    if len(pixels) != 4096:
        raise ValueError("Unexpected thumbnail size")
    return (width, height), pixels


def same_scan(first, second, size):
    # Verify shortlisted pairs at full resolution. Similar layouts alone
    # should not disqualify two receipts.
    result = subprocess.run(["magick", "compare", "-metric", "AE", str(first), str(second), "null:"],
                            capture_output=True, text=True)
    if result.returncode not in (0, 1):
        result.check_returncode()
    changed = float(result.stderr.split()[0])
    return changed <= 0.005 * size[0] * size[1]


def distinct_cord(root):
    """Prefer validation in cross-split collisions, even when scoring test alone."""
    files = {part: sample_files(root, part, True) for part in ("validation", "test")}
    retained = {part: [] for part in files}
    groups = defaultdict(list)
    with ThreadPoolExecutor(max_workers=4) as pool:
        for part, paths in files.items():
            for path, (size, pixels) in zip(paths, pool.map(thumbnail, paths), strict=True):
                duplicate = any(sum(abs(a-b) for a, b in zip(other, pixels)) <= len(pixels)
                                and same_scan(previous, path, size)
                                for previous, other in groups[size])
                # A test image must also be compared with excluded validation images.
                groups[size].append((path, pixels))
                if not duplicate:
                    retained[part].append(path)
    return dict(retained)
