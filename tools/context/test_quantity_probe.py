import unittest
from pathlib import Path
from unittest.mock import patch

import numpy as np

from quantity_probe import extract, proposals, similarity
from receipt_images import distinct_cord


class QuantityProbe(unittest.TestCase):
    def test_repeated_shape_and_blank(self):
        image = np.full((80, 80), 255, dtype=np.uint8)
        self.assertIsNone(extract(image, 40, 40, 40))
        image[23:57, 35:45] = 0
        first = extract(image, 40, 40, 40)
        self.assertEqual(first[2], (35, 23, 45, 57))
        self.assertEqual(similarity(first, extract(image, 42, 41, 40)), 1)
        image[23:57, 30:50] = 0
        self.assertLess(similarity(first, extract(image, 40, 40, 40)), 1)

    def test_location_and_slope_guards(self):
        def cell(x, y):
            return {"box": [v*24 for v in (x-5, y-10, x+5, y+10)]}

        def item(y, count=False):
            row = dict(description=dict(sources=[cell(60, y)]), line_total=cell(120, y))
            if count:
                row["quantity"] = dict(cell(20, y), value="2")
            return row

        def ink(x, y, h):
            return np.ones((20, 20), dtype=bool), .5, (x-5, y-10, x+5, y+10)

        items = [item(20, True), item(50), item(50)]
        matches = list(proposals(items, ink, True))
        self.assertEqual(len(matches), 1)
        self.assertEqual(matches[0][1], dict(cell(20, 50), value="2"))
        self.assertNotIn("quantity", items[1])
        items[1]["line_total"] = cell(120, 80)
        self.assertFalse(list(proposals(items[:2], ink, True)))

    def test_distinct_scans_prioritizes_validation(self):
        with patch("receipt_images.sample_files", side_effect=[["a", "b"], ["c", "d"]]), \
             patch("receipt_images.thumbnail", return_value=((10, 10), bytes(4096))), \
             patch("receipt_images.same_scan", side_effect=lambda a, b, size: b in ("b", "c")):
            self.assertEqual(distinct_cord(Path(".")), {"validation": ["a"], "test": ["d"]})
