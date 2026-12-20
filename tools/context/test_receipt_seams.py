import unittest

from receipt_dom import inspect
from receipt_seams import restore, split


class ReceiptSeams(unittest.TestCase):
    def test_back_projection(self):
        read = {"runs": [{"id": 7, "page": 1}],
                "words": [{"id": i, "run": 7, "page": 1, "box": [1, y, 5, y + 4]}
                          for i, y in enumerate((10, 58, 106))]}
        shots, offsets = split(read, 2, .14)
        self.assertEqual([w["run"] for w in shots["words"]], [0, 0, 1, 1])
        self.assertEqual(shots["words"][2]["box"][1], 5)
        restore(shots, offsets)
        self.assertEqual(shots["words"][2]["box"], read["words"][1]["box"])
        self.assertEqual(len(split(read, 2, 0)[0]["words"]), 3)

    def test_visible_text_across_cells(self):
        def cell(page, text):
            return {"kind": "cell", "at": [[page, 0, 0, 1, 1]], "text": text}
        text = "Vegetable soup 12.50 tomato"
        nodes = [cell(1, text), cell(1, text)]
        doc = {"pages": [{"n": 1}, {"n": 2}, {"n": 3}],
               "body": {"kind": "table", "children": nodes},
               "dropped": [{"reason": "seam-duplicate", "page": 2, "text": text}]}
        nodes.append(cell(3, text))
        self.assertEqual(inspect(doc)["repeat_seams"], 0)
        nodes.extend([cell(2, "VEGETABLE"), cell(2, "soup 1250 tomato")])
        self.assertEqual(inspect(doc)["repeat_seams"], 2)
