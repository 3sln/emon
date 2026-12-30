"""Replay pinned issue and receipt corpus fixtures against their exact outputs."""

import argparse
import hashlib
from itertools import zip_longest
import json
from pathlib import Path, PurePosixPath
import re
from shutil import copyfile
import subprocess
import sys
from tempfile import TemporaryDirectory


ROOT = Path(__file__).resolve().parents[2]
LOCK = ROOT / "test/corpus/issue-replays.json"
ISSUE58 = "https://github.com/3sln/emon/issues/58"
ISSUE58_ZIP = "https://github.com/user-attachments/files/36558670/emon_wrong_cases.zip"
OUTPUTS = {"html": "model.html", "json": "model.json"}
CORD_SOURCE = "https://huggingface.co/datasets/naver-clova-ix/cord-v2"
PREVIEW5_PPOCR_POLICY = "ppocr5-en-ef9e8861b652448ad2cb3d1277cd8d6f7341f384afb49b1e2c6da5107287113b"
PREVIEW8_PPOCR_POLICY = "ppocr5-en-e3d059edd13e17ba892f2ec0f94728d879060e2b611975882e5a590890f631bb"
PREVIEW9_PPOCR_POLICY = "ppocr5-en-891f7a5a6d7c046b5484e2c133810025238b32cbcc79848e24a7f07a7e9f2a32"
PREVIEW11_PPOCR_POLICY = "ppocr5-en-f2454a665cf8f42013d5ecb133eddae77aec8c52113d092c8feef1b67a72438d"
CURRENT_PPOCR_POLICY = "ppocr5-en-67249b614c6fc5e74a31b42498ca55991d4a455a2af3882530411be73b2e5d55"
PREVIEW16_PPOCR_POLICY = "ppocr5-en-dc65306531fd1dac48a2164cb761d099762ae0682e1ef8bc29837fa85c3dde98"
PREVIEW13_PPOCR_POLICY = "ppocr5-en-fb767d8b8ace6a86422daada8bc575a55ba060671ebec744c49c66db38ecb88b"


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
    paired = {}
    for case in cases:
        name = case["id"]
        bundle = case.get("issue") == ISSUE58
        if "dataset" in case:
            require(case["dataset"] == "cord-v2" and re.fullmatch(r"cord-test-cord_[0-9]{5}-tess", name),
                    f"{name}: invalid CORD fixture attribution")
            require(len(case["inputs"]) == 1 and case["inputs"][0]["source"] == CORD_SOURCE
                    and case["flags"] == ["--ocr=4", "--ocr-engine=tesseract"],
                    f"{name}: invalid CORD source or replay options")
        else:
            require(re.fullmatch(r"[0-9]+-[a-z0-9-]+", name), f"invalid fixture ID {name!r}")
            require(case["issue"].startswith("https://github.com/3sln/emon/issues/"),
                    f"{name}: missing source issue")
            if bundle:
                require(len(case["inputs"]) == 1, f"{name}: expected one photo")
                photo = case["inputs"][0]
                require(photo["source"] == ISSUE58_ZIP and photo.get("dataset") and photo.get("licence"),
                        f"{name}: missing archive attribution")
                member = safe_path(photo["member"])
                require(len(member.parts) == 3 and member.parts[0] == "cases" and member.name == "image_prepped.jpg",
                        f"{name}: invalid archive member")
                stem = member.parts[1].lower().replace("_", "-")
                engine = {"--ocr-engine=mlkit-text": "mlkit", "--ocr-engines=ppocr-alone": "pp"}.get(case["flags"][1])
                require(engine and name == f"58-{stem}-{engine}", f"{name}: mismatched photo or engine")
                require("annotations.json" in case["sha256"], f"{name}: missing interpretation pin")
                if "annotations_sha256" in case:
                    require(re.fullmatch(r"[a-f0-9]{64}", case["annotations_sha256"]),
                            f"{name}: invalid current interpretation digest")
                paired.setdefault(member, set()).add(case["sha256"][photo["path"]])
            else:
                # An exact public download the report names (#64: a U.S. government form) carries its licence.
                require(all(item["source"].startswith("https://github.com/user-attachments/assets/")
                            or (item["source"].startswith("https://") and item.get("licence"))
                            for item in case["inputs"]), f"{name}: missing attachment source")
        require(name not in ids, f"duplicate fixture ID {name!r}")
        ids.add(name)
        files = case["sha256"]
        inputs = case["inputs"]
        require(inputs and all(item["path"] in files for item in inputs),
            f"{name}: every input needs a source URL and SHA-256")
        require(all(path in files for path in OUTPUTS.values()) and "transcript/transcript.edn" in files,
                f"{name}: missing output or transcript SHA-256")
        for path, digest in files.items():
            safe_path(path)
            require(re.fullmatch(r"[a-f0-9]{64}", digest), f"{name}/{path}: invalid SHA-256")
        if "archive_only" in case:
            require(case["archive_only"] and "report.json" in files, f"{name}: missing archive report")
        else:
            require(re.fullmatch(r"[a-f0-9]{64}", case["model_sha256"]),
                    f"{name}: missing current Model digest")
            # A report's own level and locale (#64: `ocr:1`, es-PR) replay as it read.
            extra = case["flags"][2:]
            require((extra == ["--detail=lines"] if bundle else
                     (extra == [] or (len(extra) == 1 and re.fullmatch(r"--locale=[a-z]{2,3}(-[A-Z]{2})?", extra[0]))))
                    and case["flags"][0] in {"--ocr=4", "--ocr=1"}
                    and case["flags"][1] in {"--ocr-engine=mlkit-text", "--ocr-engine=tesseract",
                                            "--ocr-engines=ppocr-alone"},
                    f"{name}: invalid replay options")
    require(len(paired) == 28 and sum(c.get("issue") == ISSUE58 for c in cases) == 56
            and all(len(hashes) == 1 for hashes in paired.values()),
            "issue 58 requires paired ML Kit and PP-OCR replays of the same 28 images")
    return cases


def verify_files(case, directory):
    for relative, digest in case["sha256"].items():
        path = directory / safe_path(relative)
        require(path.is_file(), f"{case['id']}: missing {path.name} (pull the issue-replays corpus)")
        with path.open("rb") as stream:
            actual = hashlib.file_digest(stream, "sha256").hexdigest()
        require(actual == digest, f"{case['id']}/{relative}: corpus SHA-256 differs from the tracked lock")


def display_diff(expected, actual, output):
    if output in ("json", "annotations"):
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


def ppocr_replay_directory(transcript, scratch):
    recording = (transcript / "transcript.edn").read_text(encoding="utf-8")
    aliases = (PREVIEW5_PPOCR_POLICY, PREVIEW8_PPOCR_POLICY, PREVIEW9_PPOCR_POLICY, PREVIEW11_PPOCR_POLICY, PREVIEW13_PPOCR_POLICY, PREVIEW16_PPOCR_POLICY)
    source = next((policy for policy in aliases
                   if f':engine "ppocr" :config "{policy}"' in recording), None)
    if source is None:
        return transcript

    # The policy digest includes page routing and receipt postprocessing. The frozen recordings still
    # supply the original OCR answers, producer metadata and bitmap bytes.
    # Match the known PP request trailer in a temporary copy after pin validation.
    old = " ".join(map(str, map(ord, source)))
    new = " ".join(map(str, map(ord, CURRENT_PPOCR_POLICY)))
    trailer = f" -3100 2 2 {len(source)} "
    request = re.compile(r"(:kind :ocr :req \[[-0-9 ]+" + trailer + ")" + old + r"(?=\])")
    migrated, count = request.subn(lambda match: match[1] + new, recording)
    require(count > 0, f"recorded PP-OCR policy {source} has no matching request trailers")
    for path in transcript.iterdir():
        if path.name != "transcript.edn":
            copyfile(path, scratch / path.name)
    (scratch / "transcript.edn").write_text(migrated, encoding="utf-8")
    return scratch


def replay_outputs(case, directory, driver, transcript, lexicon):
    inputs = [str(directory / item["path"]) for item in case["inputs"]]
    args = [str(driver), *case["flags"], f"--replay={transcript}"]
    if len(inputs) > 1:
        inputs.insert(0, "--images")
    outputs = dict(OUTPUTS)
    if "annotations.json" in case["sha256"]:
        outputs["annotations"] = "annotations.json"
    for output, filename in outputs.items():
        options = [f"--lexicon={lexicon}"] if output == "annotations" else []
        result = subprocess.run([*args, f"--out={output}", *options, *inputs], capture_output=True, timeout=90)
        if result.returncode:
            failure = result.stderr.decode(errors="replace").splitlines()
            headline = failure[0] if failure else "no diagnostic"
            raise ValueError(f"{case['id']}/{filename}: replay exited {result.returncode} ({headline})")
        # Verify the archived bytes separately. Pin newer interpretations
        # independently when they differ from the original recording.
        expected_hash = case["sha256"][filename]
        if output == "json":
            expected_hash = case["model_sha256"]
        elif output == "annotations":
            expected_hash = case.get("annotations_sha256", expected_hash)
        digest = hashlib.sha256(result.stdout).hexdigest()
        if digest != expected_hash:
            expected = (directory / filename).read_bytes()
            location = display_diff(expected, result.stdout, output)
            raise ValueError(f"{case['id']}/{filename}: output changed ({location}, actual SHA-256 {digest})")


def replay(case, directory, driver, lexicon):
    transcript = directory / "transcript"
    if case["flags"][1] != "--ocr-engines=ppocr-alone":
        replay_outputs(case, directory, driver, transcript, lexicon)
        return
    with TemporaryDirectory(prefix="emon-ppocr-replay-") as scratch:
        compatible = ppocr_replay_directory(transcript, Path(scratch))
        replay_outputs(case, directory, driver, compatible, lexicon)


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
        print(f"  ok   {len(cases)} attributed replay entries have input and output pins")
        return 0

    corpus = args.corpus.resolve()
    require(corpus.is_dir(), "issue replay corpus missing; run bb corpus-pull issue-replays")
    driver = args.driver.resolve() if args.driver else None
    if driver is None and any("archive_only" not in case for case in cases):
        subprocess.run(["bb", "emit"], cwd=ROOT, check=True)
        built = subprocess.run(["kin/scripts/emon-rs-build"], cwd=ROOT, text=True,
                               stdout=subprocess.PIPE, check=True)
        driver = ROOT / built.stdout.strip()
    with TemporaryDirectory(prefix="emon-issue-") as scratch:
        lexicon = Path(scratch) / "everything.lex"
        if any("annotations.json" in case["sha256"] for case in cases):
            subprocess.run([sys.executable, ROOT / "tools/compose_lexicon.py", "--pack", "everything",
                            "-o", lexicon], check=True)
        return verify_cases(cases, corpus, driver, lexicon)


def verify_cases(cases, corpus, driver, lexicon):
    failures = 0
    for case in cases:
        directory = corpus / case["id"]
        try:
            verify_files(case, directory)
            if "archive_only" in case:
                print(f"  ok   {case['id']} historical inputs, transcript, report and outputs match the lock")
            else:
                replay(case, directory, driver, lexicon)
                print(f"  ok   {case['id']} exact inputs, transcript and pinned outputs match the lock")
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            print(f"  FAIL {error}", file=sys.stderr)
            failures += 1
    return int(failures != 0)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (KeyError, OSError, ValueError, subprocess.SubprocessError) as error:
        sys.exit(f"  FAIL issue-replays: {error}")
