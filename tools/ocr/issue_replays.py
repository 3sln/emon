"""Replay the exact issue fixtures in the authenticated corpus and check output pins."""

import argparse
import hashlib
from itertools import zip_longest
import json
import re
import subprocess
import sys
from pathlib import Path, PurePosixPath


ROOT = Path(__file__).resolve().parents[2]
LOCK = ROOT / "test/corpus/issue-replays.json"
OUTPUTS = {"html": "model.html", "json": "model.json"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def safe_path(raw):
    path = PurePosixPath(raw)
    require(not path.is_absolute() and ".." not in path.parts and path.parts,
            f"invalid fixture path {raw!r}")
    return path


def read_lock():
    data = json.loads(LOCK.read_text(encoding="utf-8"))
    require(data["version"] == 1 and data["cases"], "unsupported or empty issue replay lock")
    cases = data["cases"]
    ids = set()
    for case in cases:
        name = case["id"]
        require(re.fullmatch(r"[0-9]+-[a-z0-9-]+", name) and name not in ids,
                f"invalid or duplicate fixture ID {name!r}")
        ids.add(name)
        require(case["issue"].startswith("https://github.com/3sln/emon/issues/"),
                f"{name}: missing source issue")
        files = case["sha256"]
        inputs = case["inputs"]
        require(inputs and all(item["path"] in files and item["source"].startswith(
            "https://github.com/user-attachments/assets/") for item in inputs),
            f"{name}: every input needs a source URL and SHA-256")
        require(all(path in files for path in OUTPUTS.values()) and "transcript/transcript.edn" in files,
                f"{name}: missing output or transcript SHA-256")
        for path, digest in files.items():
            safe_path(path)
            require(re.fullmatch(r"[a-f0-9]{64}", digest), f"{name}/{path}: invalid SHA-256")
        if "archive_only" in case:
            require(case["archive_only"] and "report.json" in files, f"{name}: missing archive report")
        else:
            require(len(case["flags"]) == 2 and case["flags"][0] == "--ocr=always"
                    and case["flags"][1] in {"--ocr-engine=mlkit-text", "--ocr-engine=tesseract",
                                            "--ocr-engines=ppocr-alone"},
                    f"{name}: invalid replay options")
    return cases


def verify_files(case, directory):
    for relative, digest in case["sha256"].items():
        path = directory / safe_path(relative)
        require(path.is_file(), f"{case['id']}: missing {path.name} (pull the issue-replays corpus)")
        with path.open("rb") as stream:
            actual = hashlib.file_digest(stream, "sha256").hexdigest()
        require(actual == digest, f"{case['id']}/{relative}: corpus SHA-256 differs from the tracked lock")


def display_diff(expected, actual, output):
    if output == "json":
        expected = json.dumps(json.loads(expected), ensure_ascii=False, indent=2)
        actual = json.dumps(json.loads(actual), ensure_ascii=False, indent=2)
    else:
        expected = expected.decode().replace("><", ">\n<")
        actual = actual.decode().replace("><", ">\n<")
    # Report the location and length of a difference without printing fixture text into CI logs.
    for line, (old, new) in enumerate(zip_longest(expected.splitlines(), actual.splitlines()), 1):
        if old != new:
            return f"first changed line {line}"
    return "serialization differs"


def replay(case, directory, driver):
    inputs = [str(directory / item["path"]) for item in case["inputs"]]
    args = [str(driver), *case["flags"], f"--replay={directory / 'transcript'}"]
    if len(inputs) > 1:
        inputs.insert(0, "--images")
    for output, filename in OUTPUTS.items():
        result = subprocess.run([*args, f"--out={output}", *inputs], capture_output=True, timeout=90)
        if result.returncode:
            failure = result.stderr.decode(errors="replace").splitlines()
            headline = failure[0] if failure else "no diagnostic"
            raise ValueError(f"{case['id']}/{filename}: replay exited {result.returncode} ({headline})")
        expected = (directory / filename).read_bytes()
        if result.stdout != expected:
            location = display_diff(expected, result.stdout, output)
            digest = hashlib.sha256(result.stdout).hexdigest()
            raise ValueError(f"{case['id']}/{filename}: output changed ({location}, actual SHA-256 {digest})")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fast", action="store_true", help="verify the lock without the authenticated corpus")
    parser.add_argument("--corpus", type=Path, default=ROOT / "corpus/issue-replays",
                        help="path to the issue-replays category")
    parser.add_argument("--driver", type=Path, help="use an already built reference Rust driver")
    parser.add_argument("case", nargs="*", help="run only these fixture IDs")
    args = parser.parse_args()
    cases = read_lock()
    if args.case:
        requested = set(args.case)
        selected = [case for case in cases if case["id"] in requested]
        require(len(selected) == len(requested), "unknown issue replay case")
        cases = selected
    if args.fast:
        print("  FAST issue-replays: validates the tracked lock without the authenticated corpus")
        print(f"  ok   {len(cases)} attributed issue replay entries have input and output pins")
        return 0

    corpus = args.corpus.resolve()
    require(corpus.is_dir(), "issue replay corpus missing; run bb corpus-pull issue-replays")
    driver = args.driver.resolve() if args.driver else None
    if driver is None and any("archive_only" not in case for case in cases):
        subprocess.run(["bb", "emit"], cwd=ROOT, check=True)
        built = subprocess.run(["kin/scripts/emon-rs-build"], cwd=ROOT, text=True,
                               stdout=subprocess.PIPE, check=True)
        driver = ROOT / built.stdout.strip()
    failures = 0
    for case in cases:
        directory = corpus / case["id"]
        try:
            verify_files(case, directory)
            if "archive_only" in case:
                print(f"  ok   {case['id']} historical inputs, transcript, report and outputs match the lock")
            else:
                replay(case, directory, driver)
                print(f"  ok   {case['id']} exact inputs, transcript, Model and HTML match the lock")
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            print(f"  FAIL {error}", file=sys.stderr)
            failures += 1
    return int(failures != 0)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (KeyError, OSError, ValueError, subprocess.SubprocessError) as error:
        sys.exit(f"  FAIL issue-replays: {error}")
