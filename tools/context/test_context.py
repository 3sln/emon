import unittest

from heldout import cents, disjoint
from evaluate_native import diagnose, receipt_cents
from receipt_report import affected_roles, summarize
from receipt_cases import audit, inferred_counts, paired_reading, parse, total_comparison
from unittest.mock import patch
from pathlib import Path
from receipt import Word, Pair, number, reconcile, reconstruct
from tiny import Model, best, edit_scores


def pair(value, y=100):
    return Pair('label', (), Word(str(y), 'line', 90, y, 30, 12, 80, str(value)), value)


class ContextTest(unittest.TestCase):
    def test_document_requires_complete_items(self):
        rows = [dict(reference="menu.nm", role="description", result="correct"),
                dict(reference="menu.price", role="line_total", result="correct"),
                dict(reference="", role="item_group", result="split_across_items")]
        self.assertEqual(summarize(rows)["status"], "open")
        rows[-1]["result"] = "correct"
        self.assertEqual(summarize(rows)["status"], "matched")
        rows.append(dict(reference="", role="line_total", result="unmatched_prediction"))
        self.assertEqual(summarize(rows)["status"], "check_extras")
        self.assertEqual(affected_roles(rows), {"line_total"})
        rows[1]["result"] = "empty_reference"
        self.assertEqual(summarize(rows)["status"], "open")
        self.assertEqual(affected_roles(rows), {"line_total"})
        self.assertEqual(summarize([])["status"], "no_targets")

    def test_overlap_is_an_error(self):
        disjoint(['A'], ['B'])
        with self.assertRaises(ValueError):
            disjoint(iter(['A', 'B']), iter(['C', 'A']))

    def test_decimal_convention(self):
        self.assertEqual(cents('RM1,230.50'), 123050)
        self.assertIsNone(cents('1230'))
        self.assertIsNone(cents('1.230,50'))

    def test_paired_ocr_runs_do_not_collide(self):
        primary = dict(runs=[dict(id=0), dict(id=3)], words=[dict(run=0), dict(run=2)])
        secondary = dict(runs=[{"id": 0, "pass": "seal-strip"}], words=[dict(run=0)])
        result = paired_reading(primary, secondary)
        self.assertEqual([w["run"] for w in result["words"]], [0, 2, 4])
        self.assertEqual(result["runs"][-1], {"id": 4, "pass": "seal-strip"})
        self.assertEqual(secondary["words"][0]["run"], 0)

    def test_receipt_reference_types(self):
        self.assertEqual(parse("total", "9.500,00", True), 9500)
        self.assertEqual(parse("total", "*46000", True), 46000)
        self.assertEqual(str(parse("tax", "Rp 5272.73", True)), "5272.73")
        self.assertIsNone(parse("total", "1,000,10", True))
        self.assertEqual(parse("quantity", ".5", True), 0.5)
        self.assertEqual(parse("item_count", "(Qty=4.00)", True), 4)
        self.assertEqual(parse("rounding", "+25", True), 25)
        self.assertEqual(parse("rounding", "-11", True), -11)
        self.assertEqual(parse("quantity", "3X", True), 3)
        self.assertEqual(parse("unit_price", "@12.000", True), 12000)
        self.assertEqual(parse("line_total", "Rp 12,000.00", True), 12000)
        self.assertIsNone(parse("quantity", "2 or 3", True))
        self.assertEqual(parse("item_code", "00123", True), "00123")

    def test_same_total_two_representations(self):
        self.assertEqual(total_comparison({"value": "7", "amount": "7.00"}, 700), "amount_only")
        self.assertEqual(total_comparison({"value": "7.00"}, 700), "printed_only")
        self.assertEqual(total_comparison({"value": "RM7.00", "amount": "7.00"}, 700), "both")
        self.assertEqual(total_comparison(None, 700), "missing")
        self.assertEqual(total_comparison(None, None), "unscorable")

    def test_receipt_group_audit(self):
        refs = [("menu.nm", "description", "Tea", (0, 0, 10, 10), 1),
                ("menu.price", "line_total", "1500", (20, 0, 30, 10), 1)]
        tea = dict(value="Tea", box=[0, 0, 240, 240])
        price = dict(value="1500", box=[480, 0, 720, 240])
        def results(items):
            with patch("receipt_cases.references", return_value=refs):
                return [x[-1] for x in audit(Path("receipt.png"), {"words": []}, dict(rows=[], lineItems=items))]
        self.assertEqual(results([dict(description=tea, line_total=price)]), ["correct"]*3)
        self.assertIn("split_across_items", results([dict(description=tea), dict(line_total=price)]))
        self.assertIn("incomplete", results([dict(description=tea, line_total=dict(price, box=tea["box"]))]))
        self.assertIn("unmatched_prediction", results([dict(description=tea, line_total=price), dict(line_total=price)]))

    def test_count_evidence_preserves_one_to_one_scoring(self):
        from collections import Counter
        refs = [("total.menutype_cnt", "item_count", "2", (0, 0, 10, 10), 1)]
        count = dict(role="item_count", value="2", box=[0, 0, 240, 240], score=900,
                     corroboration="matches-row-count")
        ann = dict(sections=[], rows=[count, dict(count, score=800, corroboration="matches-quantity-sum")])
        checks = Counter()
        with patch("receipt_cases.references", return_value=refs):
            results = list(audit(Path("r.png"), {"words": []}, ann, count_checks=checks))
        self.assertEqual([r[-1] for r in results], ["correct", "unmatched_prediction"])
        self.assertEqual(checks, {("total.menutype_cnt", "matches-row-count"): 1,
                                  ("unmatched", "matches-quantity-sum"): 1})

    def test_inferred_count_does_not_score_as_printed(self):
        refs = [("menu.price", "line_total", "1500", (20, 0, 30, 10), 1),
                ("menu.cnt", "quantity", "3", (0, 0, 10, 10), 1)]
        row = dict(annotations=dict(inferredQuantity=3),
                   cells=[dict(column="line_total", value="1500", box=[480, 0, 720, 240])])
        table = dict(annotations=dict(role="line_items"), rows=[row])
        ann = dict(sections=[dict(tables=[table])], rows=[])
        path = Path("receipt.png")
        with patch("receipt_cases.references", return_value=refs):
            self.assertEqual(list(inferred_counts(path, ann)), ["correct"])
            results = list(audit(path, {"words": []}, ann))
            self.assertEqual([r[-1] for r in results], ["correct", "unresolved", "incomplete"])
            row["annotations"]["inferredQuantity"] = 2
            table["rows"].append(row)
            self.assertEqual(list(inferred_counts(path, ann)), ["wrong", "unlinked"])

    def test_secondary_metric_preserves_strict_scoring(self):
        for text in ("$10.60", "10,60"):
            self.assertIsNone(cents(text))
            self.assertEqual(receipt_cents(text), 1060)
        for text in ("10,600", "$10.6", "10.60%", "10.600"):
            self.assertIsNone(receipt_cents(text))

    def test_failure_partition(self):
        ann = {"rows": [], "fields": []}
        read = {"words": []}
        self.assertEqual(diagnose(ann, read, 1060), "no_single_match")
        read["words"].append({"text": "$10.60"})
        self.assertEqual(diagnose(ann, read, 1060), "word_only")
        ann["fields"].append({"value": "10,60"})
        self.assertEqual(diagnose(ann, read, 1060), "linked_only")
        ann["rows"].append(dict(role="total", value="10.60", selected=True, score=1))
        self.assertEqual(diagnose(ann, read, 1060), "normalized_correct")
        ann["rows"].append(dict(role="amount_due", value="10.59", selected=True, score=2))
        self.assertEqual(diagnose(ann, read, 1060), "ranking")

    def test_receipt_arithmetic(self):
        groups = {'subtotal': [pair(1000, 10)], 'tax': [pair(160, 30)],
                  'service': [pair(150, 50)], 'discount': [pair(100, 70)],
                  'total': [pair(1710), pair(1210)]}
        selected, _ = reconcile(groups)
        self.assertEqual(selected['total'].value, 1210)
        self.assertEqual(groups['total'][0].value, 1710)

    def test_conflicting_equations(self):
        groups = {'cash': [pair(2000, 10)], 'change': [pair(300, 30)],
                  'subtotal': [pair(1000, 50)], 'tax': [pair(160, 70)],
                  'total': [pair(4700), pair(1700), pair(1160)]}
        selected, checks = reconcile(groups)
        self.assertEqual(len(checks), 2)
        self.assertEqual(selected['total'].value, 4700)

    def test_no_invention_or_borrowing(self):
        groups = {'cash': [pair(2000, 10)], 'change': [pair(300, 30)]}
        self.assertNotIn('total', reconcile(groups)[0])
        groups['total'] = [pair(4700), pair(1700, 125)]
        self.assertEqual(reconcile(groups)[0]['total'].value, 4700)

    def test_keep_sources(self):
        words = [Word(f'6:{i}', 'row', x, 0, 10, 12, 82, text)
                 for i,(x,text) in enumerate([(0,'TOTAL'),(60,'24,'),(80,'500')])]
        p, = reconstruct([words], True)
        self.assertEqual((p.value,p.refs,p.prefix,p.word), (24500,('6:0',),words[1],words[2]))
        self.assertIsNone(number('24,50'))

    def test_small_models_and_typo(self):
        rows = [('TOTAL','sale'), ('SUB TOTAL','subtotal'), ('VAT','tax')]
        self.assertEqual(best(edit_scores(rows, 'TOTAI')), 'sale')
        for rank in (0, 3, 32):
            model = Model(rows, 256, rank)
            self.assertEqual(list(map(best,model.scores([x for x,_ in rows]))),
                             [y for _,y in rows])


if __name__ == '__main__':
    unittest.main()
