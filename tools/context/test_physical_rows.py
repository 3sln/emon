import copy
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from physical_rows import compare, kin_input, regroup, verify_corpus


def word(i, run, text, box):
    return dict(id=i, page=1, line=i, run=run, text=text, confidence=900, box=box)


class PhysicalRows(unittest.TestCase):
    def setUp(self):
        self.read = dict(words=[
            word(0, 0, "Total", [0, 0, 900, 480]),
            word(1, 0, "Card", [0, 480, 900, 960]),
            word(2, 0, "12.00", [2000, 0, 3200, 960]),
            word(3, 1, "12", [2000, 0, 2400, 960]),
            word(4, 1, "12.00", [2000, 960, 3200, 1440]),
        ])
        self.probe = dict(height=20, words=[
            word(0, 0, "12.00", [2000, 0, 3200, 480]),
            word(1, 0, "12.00", [2000, 480, 3200, 960]),
        ])

    def test_two_equal_prices_keep_distinct_rows_and_exclude_only_the_overlapping_fragment(self):
        saved = copy.deepcopy(self.read)
        result = regroup(self.read, self.probe, "region")["words"]
        self.assertEqual([w["text"] for w in result], ["Total", "Card", "12.00", "12.00", "12.00"])
        self.assertNotEqual(result[2]["line"], result[3]["line"])
        self.assertEqual(result[-1], self.read["words"][-1])
        self.assertEqual(self.read, saved)
        self.assertEqual(len(regroup(self.read, self.probe, "split")["words"]), 6)

    def test_partial_price_or_adjacent_digits_abstain(self):
        self.probe["words"][1]["text"] = "12"
        self.assertIs(regroup(self.read, self.probe, "region"), self.read)
        self.probe["words"][1]["text"] = "12.00"
        self.read["words"].append(word(5, 0, "00", [3230, 0, 3500, 960]))
        self.assertIs(regroup(self.read, self.probe, "region"), self.read)

    def test_cached_pair_must_come_from_one_pass(self):
        self.read["words"].extend([dict(w, run=i+2, id=i+5) for i, w in enumerate(self.probe["words"])])
        self.assertIs(regroup(self.read, self.probe, "cached"), self.read)
        self.read["words"][-1]["run"] = 2
        self.assertIsNot(regroup(self.read, self.probe, "cached"), self.read)

    def test_rereads_do_not_inherit_an_unused_seal_run(self):
        self.read["runs"] = [{"id": 2, "pass": "seal-strip"}]
        lines = kin_input(self.read, self.probe).splitlines()
        self.assertEqual(lines[0], "7 5 480")
        self.assertEqual(lines[-1].split()[7:9], ["3", "0"])

    def test_unmatched_predictions_do_not_cancel_across_roles(self):
        old = [("", "total", None, "unmatched_prediction")]
        new = [("", "card_payment", None, "unmatched_prediction")]
        self.assertEqual(compare(old, new), {"removed.total": 1, "extra.card_payment": 1})

    def test_verification_checks_source_identity_and_file_hashes(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "image").write_bytes(b"scan")
            case = dict(image="image", sha256=sha256(b"scan").hexdigest(), group="controls")
            obs = dict(self.read["words"][2], kind="merged")
            rows = dict(originalCount=5, observations=[obs])
            for key, data in (("reading", self.read), ("resolved", dict(index=dict(priceRows=rows)))):
                raw = json.dumps(data).encode()
                (root / key).write_bytes(raw)
                case[key] = key
                case[key + "Sha256"] = sha256(raw).hexdigest()
            folder = root / "bundle"
            folder.mkdir()
            for key in ("reading", "resolved"):
                (root / key).rename(folder / key)
            (folder / "manifest.json").write_text(json.dumps([case]))
            self.assertEqual(verify_corpus(folder, None, None)["controls"]["live_splits"], 1)
            (folder / "reading").write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "Changed verification input"):
                verify_corpus(folder, None, None)
