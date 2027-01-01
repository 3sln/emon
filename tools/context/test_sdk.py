"""Offline end-to-end tests for the public reading, layout and interpretation paths."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/"tools"))
from purchase_rows import purchases
from compose_lexicon import compose, rust_library, SOURCES

DRIVER = ROOT/".cache/emon-rs/target/release/emon-rs"


def pdf(lines, heading=False):
    stream = b"BT /F1 16 Tf 40 700 Td 26 TL " + b" ".join(
        b"(" + line.encode("latin1") + b") Tj T*" for line in lines) + b" ET"
    if heading:
        stream = stream.replace(b"16 Tf", b"20 Tf").replace(b"Tj T*", b"Tj T* /F1 12 Tf", 1)
    return stream_pdf(stream)


def stream_pdf(stream, bold=False):
    extra = b" /F2 6 0 R" if bold else b""
    items = [b"<< /Type /Catalog /Pages 2 0 R >>",
             b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
             b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] "
             b"/Resources << /Font << /F1 4 0 R" + extra + b" >> >> /Contents 5 0 R >>",
             b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
             b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"\nendstream"]
    if bold:
        items.append(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>")
    return make_pdf(items)


def make_pdf(items):
    out = b"%PDF-1.4\n"
    offsets = []
    for i, item in enumerate(items):
        offsets.append(len(out))
        out += b"%d 0 obj\n" % (i+1) + item + b"\nendobj\n"
    pos = len(out)
    size = len(items) + 1
    out += b"xref\n0 %d\n0000000000 65535 f \n" % size + b"".join(
        b"%010d 00000 n \n" % off for off in offsets)
    return out + b"trailer\n<< /Root 1 0 R /Size %d >>\nstartxref\n%d\n%%%%EOF" % (size, pos)


class Composition(unittest.TestCase):
    def test_same_format(self):
        self.assertEqual(compose(["everything"], []), compose([], [], shards=SOURCES))
        self.assertEqual((ROOT/"host/rust/src/lexicons.rs").read_text(), rust_library())
        self.assertEqual(compose(["finance"], ["nb"]), compose(["finance"], ["no-NO"]))
        self.assertIn("enUS", compose(["receipts"], ["en-US"]))
        self.assertNotIn("enGB", compose(["receipts"], ["en-US"]))
        self.assertNotIn("122en--", compose(["receipts"], ["en"]))
        self.assertIn("total GST", compose(["receipts"], ["en-MY"]))
        self.assertNotIn("enMY", compose(["receipts"], ["en-US"]))
        self.assertNotIn("Oma summa", compose(["everything"], []))
        for tag in ("sv-SE", "da-DK", "nb-NO", "nn-NO", "fi-FI", "is-IS"):
            self.assertTrue(compose(["receipts"], [tag]))


@unittest.skipUnless(DRIVER.exists(), "build kin/scripts/emon-rs-build first")
class SDK(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name)
        self.pack = self.folder/"built.lex"
        self.pack.write_text(compose(["everything"], []))

    def interpret(self, lines, guess=None, mode="annotations", packs=None):
        doc = self.folder/"input.pdf"
        doc.write_bytes(pdf(lines))
        opts = [f"--locale-guess={guess}"] if guess else []
        for pack in [self.pack] if packs is None else packs:
            opts.append(f"--lexicon={pack}")
        data = subprocess.check_output([DRIVER, f"--out={mode}", *opts, doc]).decode()
        return data if mode.endswith("html") else json.loads(data)

    def test_signature_widgets_with_ocr_disabled(self):
        path = ROOT/"test/signatures/sig-digital.pdf"
        body = json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))["body"]
        section, = body["children"]
        self.assertEqual(section["children"][0]["text"], "Service Approval")
        signatures = [n for n in section["children"] if n.get("subkind") == "digital-signature"]
        self.assertEqual([n["signed"] for n in signatures], [True, True, False])
        self.assertTrue(all(n["at"] for n in signatures))

    def test_scan_layout_copies_are_not_pdf_text(self):
        for name in ("columns-two", "furn-title-pagenum", "h-plain"):
            with self.subTest(name=name):
                replay = ROOT / "test/ocr/scan" / name
                scan = ROOT / "test/corpus/synth/scan" / (name + ".pdf")
                raw = json.loads(subprocess.check_output(
                    [DRIVER, "--out=reading", f"--replay={replay}", scan]))
                self.assertTrue(raw["words"])
                runs = {r["id"] for r in raw["runs"]}
                for word in raw["words"]:
                    self.assertIn(word["run"], runs)
                    self.assertEqual(word["source"]["kind"], "ocr")
                    self.assertIn("pixelsXYWH", word)

    def test_custom(self):
        source = self.folder/"store.tsv"
        source.write_text("en\tgeneric\ttotal\tFinal tally\n")
        extra = self.folder/"store.lex"
        extra.write_text(compose([], [], shards=[source]))
        doc = ["Final tally 100.00"]
        self.assertFalse(self.interpret(doc)["rows"])
        result = self.interpret(doc, packs=[extra])
        self.assertEqual(result["rows"][0]["role"], "total")
        self.assertEqual(result, self.interpret(doc, packs=[extra, self.pack, extra]))
        extra.write_text("010en--\tFinal tally\n030en--\tFinal tally")
        self.assertFalse(self.interpret(doc, packs=[extra])["rows"])
        extra.write_text("010en--\tFinal tally\n031en--\tFinal tally")
        self.assertEqual(self.interpret(doc+["Cash 120.00"], packs=[self.pack, extra])["rows"][0]["role"], "tax")

    def test_unlabeled_contacts_use_printed_evidence(self):
        lines = ["Regards,", "Alice Smith", "alice.smith@example.org", "+44 20 7946 0018"]
        result = self.interpret(lines, guess="fi-FI")
        fields = result["rows"]
        self.assertEqual([(f["fieldKey"], f["value"]) for f in fields],
                         list(zip(["person_name", "email", "phone"], lines[1:])))
        self.assertEqual([f["inference"] for f in fields],
                         ["email-name-match", "email-pattern", "international-phone"])
        self.assertEqual([s["word"] for s in fields[0]["sources"]], [1, 2])
        resolved = self.interpret(lines, mode="resolved")
        keys = {f["key"] for f in resolved["index"]["facets"]}
        self.assertTrue({"email", "phone", "person_name"} <= keys)
        self.assertEqual([f["role"] for f in self.interpret(
            ["An Example", "info@example.org"])["rows"]], ["email"])
        self.assertFalse(self.interpret(
            ["not@an.email.", "x@localhost", "x@foo..org", "1234567890",
             "+00000000000", "Revenue +1234567890"])["rows"])
        self.assertFalse(self.interpret(lines, packs=[])["rows"])
        self.assertEqual(len(self.interpret(
            ["Email: alice.smith@example.org", "Phone: +44 20 7946 0018"])["rows"]), 2)

    def test_street_block_uses_locale_and_printed_country(self):
        block = ["42 Example Street", "Seattle, WA 98101"]
        local = self.interpret(block, guess="en-US")["rows"]
        self.assertEqual([(f["role"], f["value"]) for f in local],
                         [("address", " ".join(block))])
        self.assertEqual(local[0]["inference"], "mailing-block")
        self.assertFalse(self.interpret(block, guess="fi-FI")["rows"])
        self.assertFalse(self.interpret(block, guess="en-GB")["rows"])
        self.assertFalse(self.interpret(block[:1], guess="en-US")["rows"])
        self.assertFalse(self.interpret(["42 Example Street", "This is prose."], guess="en-US")["rows"])
        overseas = self.interpret(block+["USA"], guess="fi-FI")["rows"]
        self.assertEqual([f["value"] for f in overseas], [" ".join(block+["USA"])])

    def test_identity_fields(self):
        result = self.interpret(["Name: Ada Example", "Address: 42 Demo Road", "SSN: 000-00-0000",
                                 "CURP: TEST000000HXXZZZ00", "Birth date: 03/04/1999",
                                 "Passport number: AA000000", "Email: test@example.org",
                                 "First name: Ada", "Social Security Number: 000-00-0001"])
        fields = result["rows"]
        self.assertEqual(len(fields), 9)
        self.assertIsNone(result["family"])
        self.assertEqual(len(set(f["fieldId"] for f in fields)), 9)
        self.assertEqual([f["fieldKey"] for f in fields],
                         ["person_name", "address", "ssn", "curp", "birth_date", "passport_number",
                          "email", "first_name", "ssn"])
        for f in fields:
            self.assertEqual(f["section"], "identity")
            expected = "sensitive" if f["fieldKey"] in ("ssn", "curp", "birth_date", "passport_number") else "potentially_sensitive"
            self.assertEqual(f["sensitivity"], expected)
            self.assertNotIn("currency", f)
        self.assertEqual(fields[0]["value"], "Ada Example")
        self.assertEqual(fields[1]["value"], "42 Demo Road")
        self.assertEqual(fields[2]["value"], "000-00-0000")
        self.assertEqual(fields[4]["value"], "03/04/1999")
        self.assertEqual(fields[0]["box"], [fields[0]["sources"][0]["box"][0], fields[0]["sources"][0]["box"][1],
                                            fields[0]["sources"][1]["box"][2], fields[0]["sources"][1]["box"][3]])
        self.assertEqual([v["word"] for v in fields[0]["sources"]], [1, 2])
        self.assertEqual(result["fields"][0]["sources"], fields[0]["sources"])
        account = self.interpret(["Account number: 0001 0222"])["rows"][0]
        self.assertEqual((account["value"], account["section"]), ("0001 0222", "account"))

    def test_repeated_names_supply_local_evidence(self):
        block = ["Ada Example", "Oak Street", "Test City", "12345"]
        rows = self.interpret(["Name: Ada Example"] + block + block)["rows"]
        repeats = [f for f in rows if f.get("inference") == "repeated-name"]
        self.assertEqual([f["anchorWord"] for f in repeats], [1, 1])
        self.assertEqual([f["valueWord"] for f in repeats], [3, 10])
        self.assertEqual([f["value"] for f in rows if f["role"] == "address"],
                         ["Oak Street Test City 12345"] * 2)
        for line in ["Ada Example gave a talk.", "Ada Examples", "Other Ada Example"]:
            self.assertEqual(len(self.interpret(["Name: Ada Example", line])["rows"]), 1)
        rows = self.interpret(["Ada Example", "ada.example@example.org", "Ada Example"])["rows"]
        self.assertNotIn("repeated-name", [f.get("inference") for f in rows])

    def test_name_evidence_travels_across_pages_but_phone_context_stays_local(self):
        pages = [b"BT /F1 12 Tf 40 700 Td (Name: Ada Example) Tj ET",
                 b"BT /F1 12 Tf 40 700 Td 20 TL (2065550101) Tj T* (Ada Example) Tj T* (2065550102) Tj ET"]
        objects = [b"<< /Type /Catalog /Pages 2 0 R >>",
                   b"<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] >>"]
        objects.extend(b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] "
                       b"/Resources << /Font << /F1 5 0 R >> >> /Contents %d 0 R >>" % i
                       for i in (6, 7))
        objects.append(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        objects.extend(b"<< /Length %d >>\nstream\n" % len(s) + s + b"\nendstream" for s in pages)
        path = self.folder/"multipage.pdf"
        path.write_bytes(make_pdf(objects))
        rows = json.loads(subprocess.check_output(
            [DRIVER, "--out=annotations", "--locale-guess=en-US", f"--lexicon={self.pack}", path]))["rows"]
        self.assertEqual([(f["page"], f["value"]) for f in rows if f["role"] == "person_name"],
                         [(1, "Ada Example"), (2, "Ada Example")])
        self.assertEqual([f["value"] for f in rows if f["role"] == "phone"], ["2065550102"])

    def test_order_and_invoice_references(self):
        # Use each locale's shard alone for the order, plus English for the invoice.
        cases = {"en-US": "Purchase Order No.", "fr-CA": "Numéro de commande",
                 "es-MX": "Número de orden de compra", "pt-BR": "Número do pedido",
                 "fi-FI": "Tilausnro", "sv-SE": "Beställningsnummer",
                 "da-DK": "Ordrenummer", "nb-NO": "Bestillingsnummer",
                 "nn-NO": "Ordrenummer", "is-IS": "Pöntunarnúmer",
                 "de-DE": "Bestell-Nr.", "it-IT": "Numero ordine",
                 "nl-NL": "Bestelnummer", "zh-HK": "採購單號",
                 "zh-CN": "采购订单号", "ja-JP": "発注番号", "ko-KR": "발주 번호"}
        for locale, label in cases.items():
            with self.subTest(locale=locale):
                self.pack.write_text(compose(["invoices"], ["en", locale]))
                letters = label + ":"
                codes = bytes(range(65, 65 + len(letters)))
                path = self.mapped_form(
                    b"BT /F2 12 Tf 40 700 Td (" + codes + b") Tj /F1 12 Tf ( PO-0045) Tj ET\n"
                    b"BT /F1 12 Tf 40 660 Td (Invoice No: A-100) Tj ET", letters)
                doc = json.loads(subprocess.check_output(
                    [DRIVER, "--out=annotations", f"--lexicon={self.pack}", path]))
                self.assertEqual([(x["role"], x["value"]) for x in doc["rows"]],
                                 [("order_number", "PO-0045"), ("invoice_number", "A-100")])

    def test_order_reference_boundaries(self):
        def orders(line):
            return [x["value"] for x in self.interpret(["ACME", line, "Total 45.00"])["rows"]
                    if x["role"] == "order_number"]

        for label in ("PO No.", "P.O. No."):
            self.assertEqual(orders(label + " 000456"), ["000456"])
        for line in ("P.O. Box 12345", "PO Box: 12345", "PO Date: 2025-01-02",
                     "Order Date: 12/12/2025", "Order total: 45.00", "PO: 12345"):
            self.assertEqual(orders(line), [], line)
        self.assertEqual(orders("Tilausnumero: 000456"), ["000456"])
        self.pack.write_text(compose(["invoices"], ["en"]))
        self.assertEqual(orders("Tilausnumero: 000456"), [])

    def arabic_form(self, stream):
        letters = "الاسم"[::-1] + "الهاتف"[::-1] + ":"
        return self.mapped_form(stream, letters)

    def mapped_form(self, stream, letters):
        cmap = (f"begincmap\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\n{len(letters)} beginbfchar\n"
                + "".join(f"<{65+i:02X}> <{ord(c):04X}>\n" for i, c in enumerate(letters))
                + "endbfchar\nendcmap").encode()

        def obj(data):
            return b"<< /Length %d >>\nstream\n" % len(data) + data + b"\nendstream"

        path = self.folder/"mapped.pdf"
        path.write_bytes(make_pdf([
            b"<< /Type /Catalog /Pages 2 0 R >>",
            b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] "
            b"/Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> /Contents 6 0 R >>",
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /ToUnicode 7 0 R >>",
            obj(stream), obj(cmap)]))
        return path

    def test_wide_arabic_form_with_latin_answers(self):
        stream = []
        for i in range(6):
            y = 700 - 18*i
            stream.append(f"BT /F1 12 Tf 40 {y} Td (Ada Example) Tj ET")
            stream.append(f"BT /F2 12 Tf 315 {y} Td (LABCDE FGHIJK) Tj ET")
        path = self.arabic_form("\n".join(stream).encode())
        doc = json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))
        self.assertEqual(len(doc["pages"][0]["layout"]), 1)
        self.assertEqual([p["text"] for p in doc["body"]["children"]], ["الهاتف الاسم:", "Ada Example"] * 6)

    def test_mixed_script_field_direction(self):
        # A second font supplies Arabic glyphs in visual order on the right.
        stream = (b"BT /F1 12 Tf 40 700 Td (Ada Example) Tj ET\n"
                  b"BT /F2 12 Tf 315 700 Td (ABCDE) Tj ET\n"
                  b"BT /F1 12 Tf 40 680 Td (206-555-0101) Tj ET\n"
                  b"BT /F2 12 Tf 315 680 Td (FGHIJK) Tj ET")
        path = self.arabic_form(stream)
        result = json.loads(subprocess.check_output(
            [DRIVER, "--out=annotations", "--ocr=0", "--locale-guess=ar-SA",
             f"--lexicon={self.pack}", path]))
        html = subprocess.check_output([DRIVER, "--out=html", "--ocr=0", path]).decode()
        order = [html.index(t) for t in ("الاسم", "Ada Example", "الهاتف", "206-555-0101")]
        self.assertEqual(order, sorted(order))
        rows = result["rows"]
        self.assertEqual({f["label"] for f in result["fields"]}, {"الاسم", "الهاتف"})
        self.assertEqual({f["role"]: f["value"] for f in rows},
                         {"person_name": "Ada Example", "phone": "206-555-0101"})
        words = json.loads(subprocess.check_output(
            [DRIVER, "--out=reading", "--ocr=0", path]))["words"]
        for row in rows:
            self.assertEqual(row["value"], " ".join(words[s["word"]]["text"] for s in row["sources"]))

    def test_aligned_fields_with_value_before_label(self):
        def extract(rows, order=None):
            stream = []
            for i, (label, value) in enumerate(rows):
                y = 700 - 20*i
                stream.append(f"BT /F1 12 Tf 190 {y} Td ({value}) Tj ET")
                stream.append(f"BT /F1 12 Tf 40 {y-.5} Td ({label}) Tj ET")
            if order:
                stream = [stream[i] for i in order]
            path = self.folder/"columns.pdf"
            path.write_bytes(stream_pdf("\n".join(stream).encode()))
            return json.loads(subprocess.check_output(
                [DRIVER, "--out=annotations", "--ocr=0", f"--lexicon={self.pack}", path]))

        rows = [("Company name", "Example Trading"), ("Address", "42 Demo Road"),
                ("Telephone", "206-555-0101"), ("Contact person", "Jane Doe")]

        def check_layout():
            html = subprocess.check_output(
                [DRIVER, "--out=html", "--ocr=0", self.folder/"columns.pdf"]).decode()
            positions = [html.index(t) for pair in rows for t in pair]
            self.assertEqual(positions, sorted(positions))

        result = extract(rows)
        check_layout()
        fields = {f["label"]: f for f in result["fields"]}
        for label, value in rows:
            self.assertEqual(fields[label]["value"], value)
            self.assertLess(fields[label]["valueWords"][0], fields[label]["labelWords"][0])
        roles = {f["role"]: f["value"] for f in result["rows"]}
        self.assertEqual(roles["phone"], "206-555-0101")
        self.assertEqual(roles["address"], "42 Demo Road")
        self.assertEqual(roles["organization"], "Example Trading")
        self.assertFalse(extract([rows[0]])["fields"])
        self.assertFalse(extract([("The morning", "This account"),
                                  ("was clear", "began in June")])["fields"])
        parallel = extract([("Name: ______", "Name: ______"), ("Phone: _____", "Phone: _____")])
        # A prompt can retain its own printed underscores, never the other column's label.
        self.assertTrue(all(f["value"].strip("_") == "" for f in parallel["fields"]))
        for order in [[1, 3, 5, 7, 0, 2, 4, 6], [6, 0, 4, 2, 3, 5, 7, 1]]:
            alternate = extract(rows, order)
            check_layout()
            self.assertEqual({f["role"]: f["value"] for f in alternate["rows"]}, roles)
            self.assertEqual({f["label"]: f["value"] for f in alternate["fields"]}, dict(rows))

    def test_wide_form_gap_keeps_answers_with_prompts(self):
        rows = [("For the attention of:", "Managing Director"), ("Address of office:", "42 Demo Street"),
                ("Telephone number:", "206 555 0101"), ("Fax number:", "206 555 0102"),
                ("Company name:", "Example Trading"), ("Contact person:", "Jane Doe")]

        def layout(pairs):
            stream = []
            for i, (label, value) in enumerate(pairs):
                y = 700 - 18*i
                stream.append(f"BT /F1 12 Tf 40 {y} Td ({label}) Tj ET")
                stream.append(f"BT /F1 12 Tf 310 {y} Td ({value}) Tj ET")
            path = self.folder/"wide.pdf"
            path.write_bytes(stream_pdf("\n".join(stream[1::2] + stream[::2]).encode()))
            return json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))

        form = layout(rows)
        self.assertEqual(len(form["pages"][0]["layout"]), 1)
        self.assertEqual([p["text"] for p in form["body"]["children"]], [s for row in rows for s in row])
        mixed = [(a, a if i % 2 else b) for i, (a, b) in enumerate(rows)]
        for parallel in [[(a, a) for a, b in rows], [(a[:-1], b) for a, b in rows], mixed]:
            self.assertEqual(len(layout(parallel)["pages"][0]["layout"]), 2)

    def test_two_aligned_addresses_with_unfilled_prompts(self):
        stream = []
        labels = ["If to the Company:", "With a copy to:", "If to the auditor:", "With a copy to:"]
        for label, y in zip(labels, [700, 640, 580, 568]):
            stream.append(f"BT /F1 10 Tf 40 {y} Td ({label}) Tj ET")
        for name, y in [("Jane Example, President", 700), ("Sam Example, Director", 640)]:
            for j, text in enumerate([name, "Acme Trading, Inc.", "4600 East Demo Avenue", "Denver, CO 80216"]):
                stream.append(f"BT /F1 10 Tf 210 {y-12*j} Td ({text}) Tj ET")
        stream.append("BT /F1 10 Tf 40 550 Td (Any notice must be delivered to the address supplied.) Tj ET")
        path = self.folder/"notices.pdf"
        path.write_bytes(stream_pdf("\n".join(stream).encode()))
        doc = json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))
        runs = [n["text"] for n in doc["body"]["children"]]
        self.assertEqual(runs[:4:2], labels[:2])
        self.assertTrue(runs[1].startswith("Jane Example"))
        self.assertTrue(runs[3].startswith("Sam Example"))
        self.assertIn("Any notice must be delivered to the address supplied.", runs[-1])

        # Two coincident baselines alone should not collapse independent columns.
        shifted = [line.replace("210 ", "230 ") if 8 <= i < 12 else line
                   for i, line in enumerate(stream)]
        path.write_bytes(stream_pdf("\n".join(shifted).encode()))
        doc = json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))
        self.assertTrue(any(f["col"] == 1 for f in doc["pages"][0]["layout"]))

    def test_partial_table_does_not_clip_signature_prompts(self):
        stream = []
        for i in range(3):
            y = 700 - 48*i
            stream.extend([f"BT /F1 10 Tf 200 {y} Td (EXAMPLE COMPANY) Tj ET",
                           f"BT /F1 10 Tf 177 {y-12} Td (By:) Tj ET",
                           f"200 {y-14} m 420 {y-14} l S",
                           f"BT /F1 10 Tf 200 {y-12} Td (/s/ Jane Example) Tj ET",
                           f"BT /F1 10 Tf 200 {y-24} Td (Name:) Tj ET",
                           f"BT /F1 10 Tf 250 {y-24} Td (Jane Example) Tj ET",
                           f"BT /F1 10 Tf 200 {y-36} Td (Title:) Tj ET",
                           f"BT /F1 10 Tf 250 {y-36} Td (Director of Sales) Tj ET"])
        path = self.folder/"signatures.pdf"
        path.write_bytes(stream_pdf("\n".join(stream).encode()))
        html = subprocess.check_output([DRIVER, "--ocr=0", "--out=html", path]).decode()
        self.assertNotIn("Director of Sales EXAMPLE COMPANY", html)
        self.assertNotIn("EXAMPLE COMPANY By:", html)
        for token in ["By:", "/s/ Jane Example", "Name:", "Title:"]:
            self.assertEqual(html.count(token), 3, token)

    def test_split_signature_aligned_with_intact_field(self):
        path = self.folder/"signature.pdf"
        path.write_bytes(stream_pdf(
            b"BT /F1 10 Tf 40 700 Td (By:) Tj ET\n"
            b"BT /F1 10 Tf 78 700.6 Td (/s/ Jane Example) Tj ET\n"
            b"BT /F1 10 Tf 40 688 Td (Name:) Tj ET\n"
            b"BT /F1 10 Tf 78 688 Td (Jane Example) Tj ET\n"
            b"BT /F1 10 Tf 40 676 Td (Title:) Tj ET\n"
            b"BT /F1 10 Tf 78 676 Td (Director) Tj ET"))
        html = subprocess.check_output([DRIVER, "--ocr=0", "--out=html", path]).decode()
        self.assertLess(html.index("By:"), html.index("/s/ Jane Example"))
        self.assertLess(html.index("/s/ Jane Example"), html.index("Name:"))

    def test_detached_ordinal_keeps_pdf_sources(self):
        base = b"BT /F1 12 Tf 40 700 Td (23) Tj ET\nBT /F1 12 Tf 64 700 Td (September 2016) Tj ET"
        other = b"BT /F1 12 Tf 40 675 Td (Text below) Tj ET"
        suffix = b"BT /F1 8 Tf 53.34 704 Td (rd) Tj ET"
        path = self.folder/"raised.pdf"
        for parts in [(base, other, suffix), (suffix, other, base)]:
            stream = b"\n".join(parts)
            path.write_bytes(stream_pdf(stream))
            html = subprocess.check_output([DRIVER, "--ocr=0", "--out=html", path]).decode()
            self.assertIn("23<sup>rd</sup> September 2016", html)
            self.assertNotIn("<time", html)
            opts = [DRIVER, "--ocr=0", f"--lexicon={self.pack}", path]
            semantic = subprocess.check_output([*opts, "--out=semantic-html"]).decode()
            self.assertIn('<time datetime="2016-09-23">23<sup>rd</sup> September 2016</time>', semantic)
            facts = json.loads(subprocess.check_output([*opts, "--out=annotations"]))["temporal"]
            self.assertEqual(facts, [dict(node=1, start=0, text="23rd September 2016", datetime="2016-09-23")])
            reading = json.loads(subprocess.check_output([DRIVER, "--ocr=0", "--out=reading", path]))
            words = reading["words"]
            day = next(i for i, w in enumerate(words) if w["text"] == "23")
            self.assertEqual([w["text"] for w in words[day:day+4]], ["23", "rd", "September", "2016"])
            for w in words:
                op, = w["source"]["operators"]
                self.assertTrue(stream[:op["decodedOffset"]].rstrip().endswith(b")"))
                self.assertIn(w["text"].encode(), stream[:op["decodedOffset"]].rsplit(b"(", 1)[-1])
        for wrong in (base.replace(b"23", b"13"), base.replace(b"700 Td (23", b"690 Td (23")):
            path.write_bytes(stream_pdf(b"\n".join([wrong, other, suffix])))
            html = subprocess.check_output([DRIVER, "--ocr=0", "--out=html", path]).decode()
            self.assertNotIn("<sup>rd</sup>", html)
            self.assertIn("rd", html)

    def test_written_dates(self):
        for printed, iso in [
            ("September 23rd, 2016", "2016-09-23"), ("29 FEB 2024", "2024-02-29"),
            ("4 de mayo de 2025", "2025-05-04"), ("2. März 2022", "2022-03-02"),
            ("1 août 2023", "2023-08-01"), ("31-Dec-2020", "2020-12-31"),
            ("4. kesäkuuta 2025", "2025-06-04"), ("12 maj 2019", "2019-05-12"),
            ("7. desember 2020", "2020-12-07"), ("6. marts 2021", "2021-03-06"),
            ("15. janúar 2024", "2024-01-15"), ("5th Day of March, 2019", "2019-03-05"),
            ("February 14 , 2012", "2012-02-14"),
        ]:
            with self.subTest(printed=printed):
                lines = [f"On {printed}."]
                self.assertEqual(self.interpret(lines)["temporal"],
                                 [dict(node=1, start=3, text=printed, datetime=iso)])
                self.assertIn(f'On <time datetime="{iso}">{printed}</time>.',
                              self.interpret(lines, mode="semantic-html"))
        for printed in ("29 February 2025", "13rd March 2026", "May 2026", "3 Jun 22",
                        "31 April 2024", "2 Mayhem 2024", "XMarch 12, 2024", "2 May 2024x"):
            self.assertEqual(self.interpret([printed])["temporal"], [], printed)
        for quoted in ('"September 30, 2003"', '7 January 2018."', '18 Feb., 1994'):
            self.assertEqual(len(self.interpret([quoted])["temporal"]), 1, quoted)
        first, second = self.interpret(["April 1, 2021 and 03/04/2026"])["temporal"]
        self.assertEqual(first["datetime"], "2021-04-01")
        self.assertEqual(second["alternatives"], ["2026-04-03", "2026-03-04"])

    def test_inline_date_references_exported_paragraph(self):
        path = self.folder / "bold-date.pdf"
        path.write_bytes(stream_pdf(
            b"BT /F1 12 Tf 40 700 Td (The payment is due on ) Tj /F2 12 Tf "
            b"(June 11, 2018) Tj /F1 12 Tf ( by noon.) Tj ET", bold=True))
        opts = [DRIVER, "--ocr=0", f"--lexicon={self.pack}", path]
        block = json.loads(subprocess.check_output(opts))["body"]["children"][0]
        fact, = json.loads(subprocess.check_output([*opts, "--out=annotations"]))["temporal"]
        self.assertEqual(fact["node"], block["id"])
        self.assertEqual(block["text"][fact["start"]:][:len(fact["text"])], "June 11, 2018")

    def test_dates_with_styled_months(self):
        path = self.folder / "month.pdf"
        for prefix, x in (("Date: ", 72), ("", 40)):
            for suffix in (" 11, 2018", " 31, 2018", " 2018", " 11, 2018A"):
                printed = f"June{suffix}"
                stream = (f"BT /F1 12 Tf 40 700 Td ({prefix}{printed}) Tj ET "
                          f"0.6 w {x} 698.6 m {x+26} 698.6 l S")
                path.write_bytes(stream_pdf(stream.encode()))
                opts = [DRIVER, "--ocr=0", f"--lexicon={self.pack}", path]
                html = subprocess.check_output([*opts, "--out=semantic-html"]).decode()
                facts = json.loads(subprocess.check_output([*opts, "--out=annotations"]))["temporal"]
                if suffix == " 11, 2018":
                    self.assertIn(f'{prefix}<time datetime="2018-06-11"><u>June</u>{suffix}</time>', html)
                    self.assertEqual(facts, [dict(node=1, start=len(prefix), text=printed, datetime="2018-06-11")])
                else:
                    self.assertIn(f"{prefix}<u>June</u>{suffix}", html)
                    self.assertNotIn("<time", html)
                    self.assertEqual(facts, [])

    def test_multiple_raised_dates_in_one_paragraph(self):
        path = self.folder / "dates.pdf"
        path.write_bytes(stream_pdf(
            b"BT /F1 12 Tf 40 700 Td (23) Tj ET\n"
            b"BT /F1 8 Tf 53.34 704 Td (rd) Tj ET\n"
            b"BT /F1 12 Tf 64 700 Td (September 2016 and 21) Tj ET\n"
            b"BT /F1 8 Tf 190.75 704 Td (st) Tj ET\n"
            b"BT /F1 12 Tf 200 700 Td (March 2017) Tj ET\n"))
        opts = [DRIVER, "--ocr=0", f"--lexicon={self.pack}", path]
        html = subprocess.check_output([*opts, "--out=semantic-html"]).decode()
        self.assertIn('<time datetime="2016-09-23">23<sup>rd</sup> September 2016</time> and '
                      '<time datetime="2017-03-21">21<sup>st</sup> March 2017</time>', html)
        facts = json.loads(subprocess.check_output([*opts, "--out=annotations"]))["temporal"]
        self.assertEqual(facts, [
            dict(node=1, start=0, text="23rd September 2016", datetime="2016-09-23"),
            dict(node=1, start=len("23rd September 2016 and "), text="21st March 2017", datetime="2017-03-21"),
        ])

    def test_tight_written_date_ranges(self):
        for left, right in [("Jan. 1, 1996", "Dec. 31, 1996"),
                            ("1 January 1996", "31 December 1996")]:
            line = f"Period ({left}-{right})"
            dates = self.interpret([line])["temporal"]
            self.assertEqual([(d["text"], d["datetime"], d["start"]) for d in dates],
                             [(left, "1996-01-01", 8), (right, "1996-12-31", 9 + len(left))])
            self.assertIn(f'<time datetime="1996-01-01">{left}</time>-'
                          f'<time datetime="1996-12-31">{right}</time>',
                          self.interpret([line], mode="semantic-html"))
        for line in ("Jan 1, 1996-ABC", "ID-Jan 1, 1996", "Jan 1, 1996-Feb 31, 1996",
                     "Jan 1, 1996-Dec 31, 1996A"):
            self.assertEqual(self.interpret([line])["temporal"], [], line)

    def test_ordinal_receipt_dates(self):
        def dates(printed):
            result = self.interpret(["Receipt", printed, "Rice 4.00", "Total 4.00"])
            return [f["value"] for f in result["rows"] if f["role"] == "date"]

        for day in ("1st", "2nd", "3rd", "4th", "11TH", "12th", "13th", "21st", "22nd", "23rd", "31st"):
            self.assertEqual(dates(day + " March 2026"), [day + "March2026"])
        for day in ("11st", "12nd", "13rd", "23th", "32nd"):
            self.assertEqual(dates(day + " March 2026"), [])
        self.assertEqual(dates("23rd Product 2026"), [])

        path = self.folder/"raised-receipt.pdf"
        path.write_bytes(stream_pdf(
            b"BT /F1 12 Tf 40 724 Td (Receipt) Tj ET\n"
            b"BT /F1 12 Tf 40 700 Td (23) Tj ET\n"
            b"BT /F1 12 Tf 64 700 Td (September 2016) Tj ET\n"
            b"BT /F1 12 Tf 40 675 Td (Rice 4.00) Tj ET\n"
            b"BT /F1 12 Tf 40 650 Td (Total 4.00) Tj ET\n"
            b"BT /F1 8 Tf 53.34 704 Td (rd) Tj ET"))
        result = json.loads(subprocess.check_output(
            [DRIVER, "--ocr=0", "--out=annotations", f"--lexicon={self.pack}", path]))
        date, = [f for f in result["rows"] if f["role"] == "date"]
        self.assertEqual(date["value"], "23rdSeptember2016")
        self.assertEqual(len(date["sources"]), 4)

    def test_isolated_numeric_field_with_offset_baseline(self):
        path = self.folder/"offset.pdf"
        path.write_bytes(stream_pdf(
            b"BT /F1 12 Tf 40 740 Td (Shipping details) Tj ET\n"
            b"BT /F1 12 Tf 40 700 Td (Delivery Address:) Tj ET\n"
            b"BT /F1 12 Tf 190 701.8 Td (91 Oak Avenue) Tj ET\n"
            b"BT /F1 12 Tf 40 655 Td (Other details) Tj ET"))
        html = subprocess.check_output([DRIVER, "--ocr=0", "--out=html", path]).decode()
        self.assertLess(html.index("Delivery Address:"), html.index("91 Oak Avenue"))
        self.assertNotIn('data-emon-number="91"', html)

    def test_indented_field_starts_a_new_row(self):
        rows = [("Product Code:", "CLCC0701"), ("Product Name:", "Unstick Gum and Adhesive Remover"),
                ("Company Name:", "Ultra Brands")]
        stream = []
        for i, (label, value) in enumerate(rows):
            y = 700 - 15*i
            stream.append(f"BT /F1 12 Tf 240 {y} Td ({value}) Tj ET")
            stream.append(f"BT /F1 12 Tf {50 if i == 2 else 40} {y-.5} Td ({label}) Tj ET")
        stream.append("BT /F1 12 Tf 430 669.5 Td (Phone Number:) Tj ET")
        path = self.folder/"indented.pdf"
        path.write_bytes(stream_pdf("\n".join(stream).encode()))
        body = json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))["body"]
        self.assertEqual([p["text"] for p in body["children"]],
                         [t for row in rows for t in row] + ["Phone Number:"])

    def test_complete_fields_do_not_pull_in_neighboring_column(self):
        path = self.folder/"parallel.pdf"
        path.write_bytes(stream_pdf(
            b"BT /F1 12 Tf 225 700 Td (Committee report) Tj ET\n"
            b"BT /F1 12 Tf 40 699.5 Td (Unit: Finance) Tj ET\n"
            b"BT /F1 12 Tf 225 685 Td (Department summary) Tj ET\n"
            b"BT /F1 12 Tf 40 684.5 Td (Unit: Sales) Tj ET\n"
            b"BT /F1 12 Tf 225 670 Td (Office hours) Tj ET"))
        body = json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))["body"]
        self.assertCountEqual([p["text"] for p in body["children"]],
                              ["Committee report", "Unit: Finance", "Department summary",
                               "Unit: Sales", "Office hours"])

    def test_phone_inside_contact_line(self):
        def phones(line):
            return [r for r in self.interpret([line])["rows"] if r["role"] == "phone"]

        for line, value in [
                ("Office Tel (206) 555-0101 Fax (206) 555-0102", "(206) 555-0101"),
                ("Call by phone: 206-555-0101 or by email", "206-555-0101"),
                ("Telephone Number: (206)-555-0101 Facsimile: 206-555-0102", "(206)-555-0101"),
                ("Office Tel. +44 (0)20 7946 0018 ext. 125 Fax 12345678", "+44 (0)20 7946 0018 ext. 125")]:
            with self.subTest(line=line):
                fields = phones(line)
                self.assertEqual([f["value"] for f in fields], [value])
                self.assertEqual(len(fields[0]["sources"]), len(value.split()))
        self.assertEqual([f["value"] for f in phones("Tel 206-555-0101 Mob 206-555-0102")],
                         ["206-555-0101", "206-555-0102"])
        for line in ["Office Fax 206-555-0101", "Office Tel +999 123456789 Fax 12345678",
                     "Call by phone: 123 or by email", "Phone account number 2065550101",
                     "Office Tel 206 555 0101 1234567890 Fax 12345678"]:
            self.assertFalse(phones(line), line)

    def test_phone_context_and_number_conflicts(self):
        def phones(lines, guess="en-US"):
            return [r["value"] for r in self.interpret(lines, guess=guess)["rows"]
                    if r["role"] == "phone"]

        for sep in (" ", " / "):
            self.assertEqual(phones(["Phone: 206-555-0101"+sep+"206-555-0102"]),
                             ["206-555-0101", "206-555-0102"])
        self.assertEqual(phones(["Phone: 206-555-0101 1234567890"]), ["206-555-0101"])
        for prefix in ["Tel.", "Cel.", "Mob.", "Phone:"]:
            self.assertEqual(phones([prefix+" 206 555 0101"]), ["206 555 0101"])
        for lines in [["Name: Ada Example", "2065550101"], ["ada@example.org", "2065550101"],
                      ["2065550101", "ada@example.org"], ["Address: 42 Demo Road", "2065550101"],
                      ["Name: Ada Example", "Other information", "Ada Example", "2065550101"]]:
            self.assertEqual(phones(lines), ["2065550101"], lines)
        self.assertEqual(phones(["ada@example.org", "22123456"], "nb-NO"), ["22123456"])
        self.assertEqual(phones(["+358 40 123 4567"]), ["+358 40 123 4567"])
        for value in ["206.555.0101", "(206) 555-0101 ext. 203", "+44 (0) 20 7946 0018"]:
            self.assertEqual(phones(["Telephone: "+value]), [value])
        self.assertFalse(phones(["ada@example.org", "2025-10-18"], "nb-NO"))
        for lines in [["2065550101"], ["Account number:", "+12065550101"],
                      ["Account number: 2065550101"], ["Reference number", "+12065550101"],
                      ["ada@example.org", "Account number: 2065550101"],
                      ["ada@example.org", "22123456"], ["ada@example.org", "2025-10-18"],
                      ["+999 123456789"], ["+120655501"], ["+1206555012345"],
                      ["Phone: 123"], ["Phone: Not available"], ["Phone: +999123456789"]]:
            self.assertFalse(phones(lines), lines)

    def test_mailing_block(self):
        lines = ["Ada Example", "Oak Street", "Test City", "12345", "Name: Ada Example"]
        result = self.interpret(lines)
        addr, = [r for r in result["rows"] if r["fieldKey"] == "address"]
        self.assertEqual(addr["value"], "Oak Street Test City 12345")
        self.assertEqual(addr["inference"], "mailing-block")
        self.assertEqual(len(addr["sources"]), 5)
        self.assertEqual(addr["box"][1], addr["sources"][0]["box"][1])
        self.assertEqual(addr["box"][3], addr["sources"][-1]["box"][3])
        for unrelated in [["Someone Else"] + lines[1:], lines[:3] + ["Other text", lines[4]]]:
            self.assertFalse(any(r["fieldKey"] == "address" for r in self.interpret(unrelated)["rows"]))

    def test_domain_composition(self):
        for pack, labels, roles in [
            ("identity", ["Name: Ada Doe", "SSN: 000-00-0000", "Total 10.00"], ["person_name", "ssn"]),
            ("finance", ["Name: Ada Doe", "SSN: 000-00-0000", "Total 10.00"], ["total"]),
            ("document", ["Reference: QX34", "Issue date: 12/04/2026", "Total 12.00"],
             ["reference_number", "issue_date"]),
        ]:
            self.pack.write_text(compose([pack], ["en"]))
            self.assertEqual([r["role"] for r in self.interpret(labels)["rows"]], roles)
        for tag, label in [("en", "SSN or ITIN"), ("fi", "HETU"), ("nb", "Fødselsnummer"), ("sv", "Personnummer"),
                           ("da", "CPR"), ("is", "Kennitala"), ("es", "DNI")]:
            self.pack.write_text(compose(["identity"], [tag]))
            row, = self.interpret([label + ": XX000000"])["rows"]
            self.assertEqual((row["role"], row["sensitivity"]), ("government_id", "sensitive"))

    def test_form_and_stream_operands(self):
        import zlib

        def stream(raw, extra=b""):
            encoded = zlib.compress(raw)
            return (b"<< /Filter /FlateDecode /Length %d " % len(encoded) + extra
                    + b">>\nstream\n" + encoded + b"\nendstream")

        first = b"BT /F1 16 Tf 40 700 Td (Name: ) Tj (Ad) Tj "
        second = b"[(a) 0 ( Doe)] TJ ET q /Form1 Do Q"
        form = b"BT /F1 16 Tf 40 600 Td (SSN: 000-00-0000) Tj ET"
        doc = self.folder/"forms.pdf"
        doc.write_bytes(make_pdf([b"<< /Type /Catalog /Pages 2 0 R >>",
            b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /CropBox [10 20 580 780] "
            b"/Resources << /Font << /F1 4 0 R >> /XObject << /Form1 7 0 R >> >> /Contents [5 0 R 6 0 R] >>",
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            stream(first), stream(second),
            stream(form, b"/Type /XObject /Subtype /Form /BBox [0 0 600 800] /Resources << /Font << /F1 4 0 R >> >>")]))
        result = json.loads(subprocess.check_output([DRIVER, "--out=annotations", f"--lexicon={self.pack}", doc]))
        name, ssn = result["rows"]
        self.assertEqual(name["value"], "Ada Doe")
        src = name["sources"][0]
        self.assertEqual(src["pageObject"], 3)
        self.assertEqual(src["cropBox"], [1000, 2000, 58000, 78000])
        self.assertEqual([(op["object"], op["decodedOffset"], op["glyphs"]) for op in src["operators"]],
                         [(5, first.rindex(b"Tj"), [0, 2]), (6, second.index(b"TJ"), [0, 1])])
        op, = ssn["sources"][0]["operators"]
        self.assertEqual((op["object"], op["generation"], op["decodedOffset"]), (7, 0, form.index(b"Tj")))
        self.assertEqual(op["glyphs"], [5, 16])
        self.assertEqual(ssn["sources"][0]["pageObject"], 3)

    def test_temporal(self):
        lines = ["Date 03/04/2026", "Time 9:15 PM"]
        self.assertEqual(len(self.interpret(lines)["temporal"][0]["alternatives"]), 2)
        self.assertEqual(self.interpret(lines, "en-US")["temporal"][0]["datetime"], "2026-03-04")
        lines.append("Date 23/04/2026")
        html = self.interpret(lines, "en-US", "semantic-html")
        self.assertIn('<time datetime="2026-04-03">03/04/2026</time>', html)
        self.assertIn('<time datetime="21:15">9:15 PM</time>', html)
        self.assertNotIn("<time ", self.interpret(["Date 03/04/2026", "Time 25:13:22"], mode="semantic-html"))

    def test_locales(self):
        for tag, code in [("sv-SE", "SEK"), ("no-NO", "NOK"), ("da-DK", "DKK"),
                          ("fi-FI", "EUR"), ("is-IS", "ISK")]:
            result = self.interpret(["Total 100.00"], tag)
            self.assertEqual(result["rows"][0]["currency"], code)
            self.assertEqual(result["regionSource"], "guess")
        result = self.interpret(["Datum 03/04/2026", "Tid 13:42", "Delsumma 100,00",
                                 "Moms 25,00", "Summa 125,00 kr", "Kontant 150,00", "Växel 25,00"], "en-US")
        self.assertEqual(result["locale"], "sv")
        self.assertIsNone(result["regionSource"])
        self.assertIsNone(self.interpret(["Total 100.00"], "invalid")["locale"])

    def test_competing_ocr_readings(self):
        target = DRIVER.parent
        runner = self.folder/"receipt-runner"
        subprocess.run(["rustc", "--edition=2021", ROOT/"tools/context/receipt_runner.rs",
                        "-L", f"dependency={target}/deps", "--extern", f"emon={target}/libemon.rlib",
                        "-o", runner], check=True)

        # Two separate ledgers on one page. The second has a contradictory
        # delta, so inheriting the first column sign would be unsafe.
        records = []
        for line, parts in enumerate([
                [(500, "Debit"), (800, "Credit"), (1100, "Balance")],
                *[[(500, "5.00"), (1100, balance)] for balance in ("95.00", "90.00", "85.00")],
                [(500, "Debit"), (800, "Credit"), (1100, "Balance")],
                *[[(500, "5.00"), (1100, balance)] for balance in ("75.00", "70.00", "65.00", "70.00")]]):
            for x, text in parts:
                record = [1, line, x, 200*line, x+150, 200*line+100, 900, 0, 0, *map(ord, text)]
                records.append(" ".join(map(str, record)))
        data = "\n".join([str(len(records)), *records, ""]).encode()
        result = json.loads(subprocess.check_output([runner, self.pack], input=data))
        tables = [s["tables"][0] for s in result["sections"]]
        self.assertEqual([len(t["rows"]) for t in tables], [3, 4])
        self.assertEqual(tables[0]["columns"][0]["annotations"]["defaultSign"], -1)
        self.assertNotIn("defaultSign", tables[1]["columns"][0]["annotations"])

        # Adjacent words on a sloping OCR line still overlap even when
        # the last word no longer overlaps the first by half its height.
        records = []
        for line, words in enumerate([["Example", "Foods", "Ltd"], ["18", "Market", "Street", "West"],
                                      ["Central", "London"], ["Tel:", "01234567890"],
                                      ["Rice", "12.00"], ["Total", "12.00"], ["Cash", "12.00"]]):
            for j, text in enumerate(words):
                x, y = j*320, line*170 - (20*j if line == 1 else 0)
                records.append(" ".join(map(str, [1, line, x, y, x+290, y+100, 900, 0, 0, *map(ord, text)])))
        data = "\n".join([str(len(records)), *records, ""]).encode()
        result = json.loads(subprocess.check_output([runner, self.pack], input=data))
        address, = [r for r in result["rows"] if r["role"] == "address"]
        self.assertEqual(address["value"], "18 Market Street West Central London")

        # The tax class, currency and amount are separate OCR columns.
        # Do not include the class in the amount provenance. A qualifier
        # before a dollar sign remains part of the printed currency.
        for prefix, unit, expected, first in [("C", "RM", "RM88.17", 3),
                                               ("A", "USD", "USD88.17", 3),
                                               ("C", "$", "C$88.17", 2)]:
            fields = [(0, 0, 180, "Total"), (0, 250, 440, "Gross"), (1, 560, 580, prefix),
                      (2, 660, 720, unit), (3, 880, 1100, "88.17")]
            records = [" ".join(map(str, [1, line, x, 0, end, 100, 985, 0, 0, *map(ord, word)]))
                       for line, x, end, word in fields]
            data = "\n".join([str(len(records)), *records, ""]).encode()
            total, = json.loads(subprocess.check_output([runner, self.pack], input=data))["rows"]
            self.assertEqual(total["value"], expected)
            self.assertEqual([s["word"] for s in total["sources"]], list(range(first, 5)))
            self.assertEqual(total["box"][0], fields[first][1])

        # Labels were emitted before the numeric column. The amount is
        # slightly tilted, beyond the ordinary horizontal alignment limit.
        def displaced(words, price="RM59.00"):
            fields = [(0, j*300, 0, word) for j, word in enumerate(words)]
            fields.extend([(1, 0, 200, "Method"), (2, 0, 400, "Receipt"), (3, 1600, 60, price)])
            records = [" ".join(map(str, [1, line, x, y, x+240, y+100, 980, 0, 0, *map(ord, word)]))
                       for line, x, y, word in fields]
            data = "\n".join([str(len(records)), *records, ""]).encode()
            rows = json.loads(subprocess.check_output([runner, self.pack], input=data))["rows"]
            return [r for r in rows if r["role"] in ("total", "amount_due")]

        for label, role in [("Net Total", "total"), ("Grand Total", "total"), ("Amount Due", "amount_due")]:
            row, = displaced(label.split())
            self.assertEqual((row["role"], row["label"], row["value"]), (role, label, "RM59.00"))
            self.assertEqual((row["labelWords"], row["valueWord"]), ([0, 2], 4))
        self.assertFalse(displaced(["Net", "Total", "Units"]))
        self.assertFalse(displaced(["Total", "Items"]))
        for unit, currency in [("(RM)", "MYR"), ("(USD):", "USD"), ("(EUR)*", "EUR")]:
            total, = displaced(["Total", unit], "59.00")
            self.assertEqual((total["value"], total["currency"]), ("59.00", currency))
            self.assertEqual([s["word"] for s in total["sources"]], [4])
        self.assertFalse(displaced(["Total", "(USD)"], "EUR59.00"))
        self.assertFalse(displaced(["Total", "(GST)"], "59.00"))
        self.assertFalse(displaced(["Total", "(RM1)"], "59.00"))
        total, = displaced(["Total", "Rp."], "39.000")
        self.assertEqual((total["value"], total["currency"]), ("39.000", "IDR"))
        self.assertFalse(displaced(["Total", "Rp."], "USD39.00"))
        self.assertFalse(displaced(["Total", "Qty."], "39.000"))

        # The cash label is closer to change than to its own printed amount.
        def tilted_cash(amount="50.00", label="Cash", run=0, duplicate=False):
            words = [("Total", 0, 0), ("45.50", 1000, 0), (amount, 1000, 125),
                     (label, 0, 195), ("4.50", 1000, 250), ("Change", 0, 280)]
            if duplicate:
                words.append((amount, 1000, 127))
            records = []
            for i, (word, x, y) in enumerate(words):
                record = [1, i, x, y, x+150, y+100, 960, run if i == 2 else 0, 0, *map(ord, word)]
                records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            result = json.loads(subprocess.check_output([runner, self.pack], input=data))
            return [r for r in result["rows"] if r["role"] == "cash"]

        cash, = tilted_cash()
        self.assertEqual((cash["label"], cash["value"], cash["inference"]), ("Cash", "50.00", "tilted-row"))
        self.assertEqual([s["word"] for s in cash["sources"]], [2])
        self.assertFalse(tilted_cash(amount="50.01"))
        self.assertFalse(tilted_cash(label="Paid"))
        self.assertFalse(tilted_cash(run=1))
        self.assertFalse(tilted_cash(duplicate=True))

        # The tall total box overlaps the next amount. Separate it from
        # cash only when their centres are also sufficiently far apart.
        def crowded_tender(y):
            words = [("Total", 0, 0, 100), ("45.50", 1000, 0, 180),
                     ("Cash", 0, 125, 100), ("50.00", 1000, y, 100),
                     ("Change", 0, 260, 100), ("4.50", 1000, 260, 100)]
            records = [" ".join(map(str, [1, i, x, z, x+150, z+h, 960, 0, 0, *map(ord, word)]))
                       for i, (word, x, z, h) in enumerate(words)]
            data = "\n".join([str(len(records)), *records, ""]).encode()
            result = json.loads(subprocess.check_output([runner, self.pack], input=data))
            return {r["role"]: r["value"] for r in result["rows"]}

        self.assertEqual(crowded_tender(105), {"cash": "50.00", "total": "45.50", "change": "4.50"})
        self.assertFalse({"cash", "total"} <= crowded_tender(75).keys())

        def payments(label="VISA", amount="53.00", run=0, split=False, duplicate=False, dx=0,
                     second=False, fused=False, change=None):
            words = [("Total", 0, 0), ("53.00", 1000, 0), (label, 0, 210)]
            if not fused:
                words.append(("0123", 175, 210))
            price_index = len(words)
            words.append((amount, 1000+dx, 155))
            if change is not None:
                words.extend([("Change", 0, 400), (change, 1000, 400)])
            if split:
                words.extend([("Cash", 0, 400), ("12.00", 1000, 400)])
            if duplicate:
                words.append((amount, 1000, 170))
            records = []
            for i, (word, x, y) in enumerate(words):
                record = [1, i, x, y, x+150, y+100, 960, run if i == price_index else 0, 0, *map(ord, word)]
                records.append(" ".join(map(str, record)))
            if second:
                for i, (word, x, y) in enumerate(words[:price_index]):
                    record = [1, i, x, y, x+150, y+100, 990, 1, 0, *map(ord, word)]
                    records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            result = json.loads(subprocess.check_output([runner, self.pack], input=data))
            return [r for r in result["rows"] if r["role"] in ("card_payment", "electronic_payment")]

        def payment_column(*args, **kwargs):
            payment, = payments(*args, **kwargs)
            return payment

        for label, role in [("VISA", "card_payment"), ("OVO", "electronic_payment")]:
            payment = payment_column(label)
            self.assertEqual((payment["role"], payment["label"], payment["value"]), (role, label, "53.00"))
            self.assertEqual([s["word"] for s in payment["sources"]], [4])
        payment = payment_column(second=True)
        self.assertEqual(payment["corroboration"], "matches-payment-total")
        self.assertEqual(payment["valueWord"], 4)
        self.assertEqual([a["value"] for a in payment["alternatives"]], ["0123"])
        for options in [dict(amount="52.00"), dict(run=1), dict(split=True), dict(duplicate=True), dict(dx=250)]:
            self.assertEqual(payment_column(**options)["valueWord"], 3)

        def fused_payment(label, **options):
            return payments(label, fused=True, **options)

        for label, role in [("VISA1234", "card_payment"), ("OVO0176", "electronic_payment")]:
            payment, = fused_payment(label)
            self.assertEqual((payment["role"], payment["label"], payment["value"]), (role, label, "53.00"))
            self.assertEqual(payment["corroboration"], "matches-payment-total")
            self.assertEqual([s["word"] for s in payment["sources"]], [3])
        for label in ("SKU1234", "VISA12345", "OV00176", "VISA123"):
            self.assertFalse(fused_payment(label))
        self.assertFalse(fused_payment("VISA1234", amount="52.00"))
        self.assertFalse(fused_payment("VISA1234", run=1))
        self.assertFalse(fused_payment("VISA1234", split=True))
        self.assertFalse(fused_payment("VISA1234", duplicate=True))
        self.assertFalse(fused_payment("VISA1234", change="1.00"))
        self.assertEqual(len(fused_payment("VISA1234", change="0.00")), 1)

        def printed_rows(lines, tilt=0):
            records = []
            for line, parts in enumerate(lines):
                for x, word in parts:
                    y = 150 + 160*line - (tilt if x == 1000 else 0)
                    record = [1, line, x, y, x+150, y+100, 970, 0, 0, *map(ord, word)]
                    records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            return json.loads(subprocess.check_output([runner, self.pack], input=data))

        def coded_basket(last="1.007"):
            return printed_rows([
                [(0, "00011"), (180, "Milk"), (1000, "3.00A")],
                [(180, "1.50"), (355, "x"), (530, "2")],
                [(0, "00022"), (180, "Rice"), (1000, "2.00T")],
                [(180, "0.500"), (355, "KG"), (530, "x"), (705, "4.00/KG")],
                [(0, "00033"), (180, "Tea"), (1000, last)],
                [(0, "Subtotal"), (1000, "6.00")],
                [(0, "Tax"), (1000, "0.60")],
                [(0, "Total"), (1000, "6.60")],
            ], tilt=65)

        goods = purchases(coded_basket())
        self.assertEqual([(i["description"]["value"], i["line_total"]["value"]) for i in goods],
                         [("Milk", "3.00"), ("Rice", "2.00"), ("Tea", "1.00")])
        self.assertEqual([(i["quantity"]["value"], i["unit_price"]["value"]) for i in goods[:2]],
                         [("2", "1.50"), ("0.500", "4.00/KG")])
        self.assertNotIn("1.01", [i["line_total"]["value"] for i in purchases(coded_basket("1.017"))])

        def voucher(base="25.00", mask="********1234"):
            return printed_rows([
                [(100, "Processor")], [(100, "Garden"), (275, "Cafe")],
                [(100, "Calle"), (275, "33"), (450, "200")], [(100, mask)],
                [(100, "Venta")], [(100, "Importe"), (825, "MXN"), (1000, base)],
                [(100, "Propina"), (825, "MXN"), (1000, "2.50")],
                [(100, "Total"), (825, "MXN"), (1000, "27.50")],
                [(100, "Fecha"), (275, "27/10")], [(100, "/24")],
            ])

        slip = voucher()
        self.assertEqual(purchases(slip), [])
        fields = {r["role"]: r for r in slip["rows"]}
        self.assertEqual(fields["organization"]["value"], "Garden Cafe")
        self.assertEqual(fields["subtotal"]["amount"], "25.00")
        self.assertEqual(fields["subtotal"]["currency"], "MXN")
        self.assertEqual(fields["date"]["value"], "27/10/24")
        for uncertain in (voucher("24.00"), voucher(mask="Reference")):
            self.assertNotIn("subtotal", [r["role"] for r in uncertain["rows"]])

        def footer_count(label, count="3", shift=0, reverse=False, tilted=False, first_qty="2"):
            lines = [[(0, "2"), (150, "Tea"), (1000, "4.00")],
                     [(0, "1"), (150, "Coffee"), (1000, "3.00")]]
            if first_qty is None:
                lines[0].pop(0)
            else:
                lines[0][0] = (0, first_qty)
            if count is None:
                lines.extend([[(150, "Total"), (1000, "7.00")], [(0, label)]])
            elif label == "Total":
                lines.append([(shift, count), (150+shift, label), (1000, "7.00")])
            else:
                lines.append([(150, "Total"), (1000, "7.00")])
                if count.startswith(":"):
                    lines.append([(0, label), (150, count), (1000, "7.00")])
                else:
                    lines.append([(0, label), (1000, "7.00")] if ":" in label else [(0, count), (150, label)])
            if tilted:
                lines[2], lines[3] = [(150, label), (300, count), (1000, "7.00")], lines[2]
            lines.append([(150, "Cash"), (1000, "7.00")])
            records = []
            for i, parts in enumerate(lines):
                if reverse and i == 3:
                    parts.reverse()
                for x, word in parts:
                    y = i*165
                    if tilted and i == 2:
                        y -= {150: 28, 300: 0, 1000: 55}[x]
                    record = [1, i, x, y, x+100, y+100, 950, 0, 0, *map(ord, word)]
                    records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            result = json.loads(subprocess.check_output([runner, self.pack], input=data))
            self.assertEqual([r["value"] for r in result["rows"] if r["role"] == "total"], ["7.00"])
            if tilted:
                self.assertEqual([p["description"]["value"] for p in purchases(result)], ["Tea", "Coffee"])
            return [r for r in result["rows"] if r["role"] == "item_count"]

        for reverse in (True, False):
            count, = footer_count("Items,", reverse=reverse)
            self.assertEqual((count["label"], count["value"]), ("Items,", "3"))
            self.assertEqual([s["word"] for s in count["sources"]], [8 + reverse])
        for word in ("3.00xItems", "3,00×Items", "3XItems"):
            count, = footer_count(word, None)
            self.assertEqual((count["label"], count["value"]), ("Items", word[:-6]))
            self.assertEqual(count["valueEndScalar"], len(word) - 6)
            self.assertEqual(count["corroboration"], "matches-quantity-sum")
            self.assertEqual(count["labelWords"], [8, 9])
        for word in ("3.05xItems", "3xTea", "3.00Items", "0xItems"):
            self.assertFalse(footer_count(word, None))
        count, = footer_count("Items", "2")
        self.assertEqual(count["corroboration"], "matches-row-count")
        for first_qty in ("1", None):
            count, = footer_count("Items", "2", first_qty=first_qty)
            self.assertNotIn("corroboration", count)
        count, = footer_count("ITEMS:3")
        self.assertEqual(count["value"], "3")
        count, = footer_count("Items", ":13")
        self.assertEqual((count["label"], count["value"], count["valueStartScalar"]), ("Items", "13", 1))
        self.assertEqual([s["word"] for s in count["sources"]], [9])
        self.assertNotIn("corroboration", count)
        count, = footer_count("Items", ":3", tilted=True)
        self.assertEqual(count["value"], "3")
        count, = footer_count("Total")
        self.assertEqual((count["label"], count["value"]), ("", "3"))
        self.assertFalse(footer_count("Total", count="4"))
        self.assertFalse(footer_count("Total", shift=400))

        def large_count(trailing=False, amount="480.00", offset=0, unit=False):
            records = []
            for i, (name, q, total) in enumerate([
                ("Coffee", "120", amount), ("Milk", "2", "6.00"),
                ("Total", "", "486.00"), ("Cash", "", "486.00"),
            ]):
                parts = [(0, name), (1200, total)]
                if q:
                    parts = [(offset if i else 0, q), (400, name), (1200, total)]
                    if trailing:
                        parts = [(0, name), (800, q), (1200, total)]
                    if unit and i == 1:
                        parts.insert(1, (400, "3.00"))
                for x, word in parts:
                    y = i*200
                    record = [1, i, x, y, x+140, y+100, 950, 0, 0, *map(ord, word)]
                    records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            return purchases(json.loads(subprocess.check_output([runner, self.pack], input=data)))[0]

        for trailing in (True, False):
            coffee = large_count(trailing=trailing)
            self.assertEqual(coffee["quantity"]["value"], "120")
            self.assertEqual(coffee["quantity"]["valueWord"], int(trailing))
            self.assertNotIn("unit_price", coffee)
        for opts in [dict(amount="480.01"), dict(offset=150), dict(trailing=True, unit=True)]:
            coffee = large_count(**opts)
            self.assertEqual(coffee["unit_price"]["value"], "120")
            self.assertNotIn("quantity", coffee)

        def tilted_names(slope, repeat=False, limit=4, price_first=False):
            records = []
            names = [("Dark", "Tea"), ("Mint", "Candy"), ("Green", "Apple"), ("Hot", "Coffee")]
            for run in range(3):
                for i, price in enumerate(["4.00", "3.00", "2.00", "5.00"]):
                    first, last = names[0 if repeat else i]
                    parts = [(100, str(i+1), 0), (180, first, slope//5), (430, last, slope//2)]
                    if i >= limit:
                        parts = []
                    parts.insert(0 if price_first else len(parts), (1050, price, slope))
                    for x, word, dy in parts:
                        y = 160 + i*105 - dy
                        end = x + (50 if x == 100 else 200)
                        bottom = y + (90 if x == 100 else 100)
                        record = [1, i*2 + (x == 1050), x, y, end, bottom, 950, run, 0, *map(ord, word)]
                        records.append(" ".join(map(str, record)))
                for line, label in enumerate(["Total", "Cash"], 8):
                    for x, word in [(100, label), (1050, "14.00")]:
                        y = line * 120
                        record = [1, line, x, y, x+200, y+100, 950, run, 0, *map(ord, word)]
                        records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            return purchases(json.loads(subprocess.check_output([runner, self.pack], input=data)))

        for slope, price_first in [(0, False), (95, False), (95, True)]:
            items = tilted_names(slope, price_first=price_first)
            self.assertEqual([i["description"]["value"] for i in items],
                             ["Dark Tea", "Mint Candy", "Green Apple", "Hot Coffee"])
            self.assertEqual([i["line_total"]["value"] for i in items], ["4.00", "3.00", "2.00", "5.00"])
            self.assertEqual([i["quantity"]["value"] for i in items], ["1", "2", "3", "4"])
            self.assertEqual([i["quantity"]["valueWord"] for i in items], [j*4 + price_first for j in range(4)])
        # Without the final name, moving just the middle rows would reuse
        # the exact same source words in two purchases.
        incomplete = tilted_names(95, limit=3)
        self.assertEqual(len(incomplete), 4)
        self.assertEqual(len({i["description"]["valueWord"] for i in incomplete}), 4)
        self.assertEqual([i["description"]["value"] for i in tilted_names(0, repeat=True)], ["Dark Tea"]*4)

        def stacked_price(rate="4.00", shift=0, second="Forest", joined=None,
                          split_code="00024", conflict=False):
            # The first pass sees the extended price. A lower line in
            # the second pass supplies the item's code, count and rate.
            records = []
            passes = [
                [[(100, "Forest"), (360, "Coffee"), (1000, "12.00")]],
                [[(100, second), (360, "Coffee")], [(100, "01234"), (355, "3"), (510, rate)]],
            ]
            if joined:
                # One pass joins the figures after the code. A third
                # sees the detail line alone and separates the digits.
                passes[1][1] = [(110, "00024"), (355, joined)]
                passes.append([[], [(110, split_code), (355, "3"), (510, rate)]])
                if conflict:
                    passes.append([[], [(110, split_code), (355, "30"), (510, "4.00")]])
            for run, lines in enumerate(passes):
                for line, parts in enumerate(lines):
                    y = 100 + line * 125 + (shift if run else 0)
                    for x, word in parts:
                        width = 50 if x == 355 and word != joined else 355 if word == joined else 200
                        record = [1, line, x, y, x+width, y+100, 950, run, 0, *map(ord, word)]
                        records.append(" ".join(map(str, record)))
                for line, label in enumerate(["Total", "Cash"], 5):
                    for x, word in [(100, label), (1000, "12.00")]:
                        y = line * 140
                        record = [1, line, x, y, x+200, y+100, 950, run, 0, *map(ord, word)]
                        records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            return purchases(json.loads(subprocess.check_output([runner, self.pack], input=data)))

        for joined, code, run in [(None, "01234", 1), ("34.00", "00024", 2)]:
            purchase, = stacked_price(joined=joined)
            self.assertEqual([purchase[field]["value"] for field in
                              ("description", "item_code", "quantity", "unit_price", "line_total")],
                             ["Forest Coffee", code, "3", "4.00", "12.00"])
            self.assertEqual([purchase[field]["sources"][0]["run"] for field in
                              ("item_code", "quantity", "unit_price", "line_total")], [1, run, run, 0])
        # 304.00 can be segmented as 3 plus 04.00 or 30 plus 4.00.
        self.assertEqual(len(stacked_price(joined="304.00", rate="04.00")), 1)
        self.assertEqual(len(stacked_price(joined="304.00", rate="04.00", conflict=True)), 2)
        for opts in [dict(shift=220), dict(rate="5.00"), dict(second="Garden"),
                     dict(joined="35.00"), dict(joined="34.00", split_code="00023")]:
            self.assertEqual(len(stacked_price(**opts)), 2, opts)

        def clipped_names(passes=2, prefix="U", shift=0, tail="Candy", first="Candy"):
            records = []
            for run in range(passes):
                for line, parts in enumerate([
                    [(0, prefix), (100, "Dark"), (350, "Tea"), (700, "2"), (1000, "4.00")],
                    [(0, "Green"), (310, "Mint"), (570, tail if run else first)],
                    [(0, "1x"), (260, "3.00")],
                    [(0, "Total"), (1000, "7.00")], [(0, "Cash"), (1000, "7.00")],
                ]):
                    for x, word in parts:
                        y = line * 140 + run * shift
                        end = x + (60 if len(word) == 1 else 220)
                        record = [1, line, x, y, end, y+100, 950, run, 0, *map(ord, word)]
                        records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            return purchases(json.loads(subprocess.check_output([runner, self.pack], input=data)))

        tea, candy = clipped_names()
        self.assertEqual(tea["description"]["value"], "U Dark Tea")
        self.assertEqual(tea["quantity"]["value"], "2")
        self.assertEqual(candy["description"]["value"], "Green Mint Candy")
        self.assertEqual([s["word"] for s in candy["description"]["sources"]], [5, 6, 7])
        self.assertEqual(candy["quantity"]["value"], "1x")
        self.assertEqual(clipped_names(prefix="X")[0]["description"]["value"], "Dark Tea")
        self.assertEqual(clipped_names(tail="Other")[1]["description"]["value"], "Green Mint")
        self.assertEqual(clipped_names(first="Rp.", tail="Rp.")[1]["description"]["value"], "Green Mint")
        self.assertEqual(clipped_names(shift=900)[0]["description"]["value"], "Dark Tea")
        self.assertEqual([it["description"]["value"] for it in clipped_names(1)], ["Dark Tea", "Green"])

        # A number in a product name can hide a detached leading count.
        # Two physical rows establish the column. A repeated pass cannot.
        def mixed_name(anchors, runs=1, offset=0, height=100):
            records = []
            for run in range(runs):
                for line, parts in enumerate([
                    [(0, "2"), (200, "Coffee"), (1000, "4.00")],
                    [(0, "1"), (200, "Tea"), (1000, "3.00")],
                    [(offset, "3"), (200, "Blend"), (450, "17"), (620, "Dark"), (1000, "12.00")],
                    [(0, "Total"), (1000, "19.00")], [(0, "Cash"), (1000, "19.00")],
                ]):
                    for x, word in parts:
                        if x == 0 and anchors <= line < 2:
                            continue
                        y = line * 160
                        bottom = y + (height if word == "3" else 100)
                        record = [1, line, x, y, x+150, bottom, 950, run, 0, *map(ord, word)]
                        records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            return purchases(json.loads(subprocess.check_output([runner, self.pack], input=data)))[-1]

        item = mixed_name(2)
        self.assertEqual(item["description"]["value"], "Blend 17 Dark")
        self.assertEqual(item["quantity"]["value"], "3")
        self.assertEqual([s["word"] for s in item["quantity"]["sources"]], [6])
        self.assertNotIn("quantity", mixed_name(1, runs=2))
        self.assertNotIn("quantity", mixed_name(2, offset=100))
        # Overlap alone can attach the same short digit to two tall price boxes.
        self.assertNotIn("quantity", mixed_name(2, height=45))

        def price_pair(rate, price):
            records = []
            for line, parts in enumerate([
                [(0, "Coffee"), (700, rate), (1000, price)], [(0, "Tea"), (1000, "3.00")],
                [(0, "Total"), (1000, "15.00")], [(0, "Cash"), (1000, "15.00")],
            ]):
                for x, word in parts:
                    y = line * 160
                    record = [1, line, x, y, x+150, y+100, 950, 0, 0, *map(ord, word)]
                    records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            result = json.loads(subprocess.check_output([runner, self.pack], input=data))
            row, tea = result["sections"][0]["tables"][0]["rows"]
            self.assertNotIn("inferredQuantity", tea["annotations"])
            self.assertEqual([c["column"] for c in row["cells"]], ["description", "line_total", "unit_price"])
            return row["annotations"]

        self.assertEqual(price_pair("4.00", "12.00"), {
            "inferredQuantity": 3, "quantityInference": "line-total-divided-by-unit-price"})
        self.assertEqual(price_pair("4.00", "4.00")["inferredQuantity"], 1)
        for rate, price in [("4.00", "9.00"), ("0.00", "4.00"), ("EUR4.00", "USD12.00")]:
            self.assertNotIn("inferredQuantity", price_pair(rate, price))

        def totals_after_items(candidate="10.00", tax="1.00", total="11.00", quantity=False):
            records = []
            lines = [("Tea", "5.00"), ("Tea", "5.00"), ("Unreadable", candidate),
                     ("Tax", tax), ("Total", total), ("Cash", total)]
            for line, (label, value) in enumerate(lines):
                parts = [(0, label), (1000, value)]
                if quantity and line == 2:
                    parts.insert(1, (700, "1"))
                for x, word in parts:
                    y = line * 160
                    record = [1, line, x, y, x+200, y+100, 940, 0, 0, *map(ord, word)]
                    records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            return json.loads(subprocess.check_output([runner, self.pack], input=data))

        result = totals_after_items()
        subtotal, = [r for r in result["rows"] if r["role"] == "subtotal"]
        self.assertEqual((subtotal["value"], subtotal["inference"]), ("10.00", "item-sum-and-tax"))
        self.assertEqual([s["word"] for s in subtotal["sources"]], [5])
        self.assertEqual([i["description"]["value"] for i in purchases(result)], ["Tea", "Tea"])
        for opts in [dict(total="21.00"), dict(candidate="9.00", total="10.00"),
                     dict(quantity=True), dict(tax="EUR1.00", total="USD11.00")]:
            result = totals_after_items(**opts)
            self.assertNotIn("subtotal", [r["role"] for r in result["rows"]])
            self.assertEqual(len(purchases(result)), 3)

        # An OCR pass stopping before the separator shares the label and left edge.
        records = []
        for run, (price, right) in enumerate([("35", 1150), ("35.000", 1500)]):
            for x, end, word in [(0, 500, "Subtotal"), (1000, right, price)]:
                record = [1, 0, x, 0, end, 100, 950, run, 0, *map(ord, word)]
                records.append(" ".join(map(str, record)))
        data = "\n".join([str(len(records)), *records, ""]).encode()
        subtotal, = json.loads(subprocess.check_output([runner, self.pack], input=data))["rows"]
        self.assertEqual(subtotal["value"], "35.000")
        self.assertEqual([r["value"] for r in subtotal["alternatives"]], ["35"])

        # One engine splits the price, another keeps it whole. Use the
        # right edge of the entire span to associate the two observations.
        records = []
        for run in range(2):
            price = [(600, 770, "20."), (790, 1000, "000")] if run == 0 else [(600, 1000, "20.000")]
            for line, parts in enumerate([[(0, 400, "Rice"), *price],
                                          [(0, 400, "Total"), (600, 1000, "20.000")],
                                          [(0, 400, "Cash"), (600, 1000, "20.000")]]):
                for left, right, text in parts:
                    record = [1, line, left, 200*line, right, 200*line+100, 900, run, 0, *map(ord, text)]
                    records.append(" ".join(map(str, record)))
        data = "\n".join([str(len(records)), *records, ""]).encode()
        item, = purchases(json.loads(subprocess.check_output([runner, self.pack], input=data)))
        self.assertEqual(item["line_total"]["value"], "20.000")
        self.assertEqual(len(item["line_total"]["sources"]), 2)

        def item_readings(names):
            records = []
            for run, parts in enumerate(names):
                for line, row in enumerate([parts, [(0, "Subtotal")], [(0, "Total")], [(0, "Cash")]]):
                    for x, text in [*row, (1000, "20.00")]:
                        y = 200 * line
                        record = [1, line, x, y, x + (350 if text == "Milk2" else 150), y+100, 950, run, 0, *map(ord, text)]
                        records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            item, = purchases(json.loads(subprocess.check_output([runner, self.pack], input=data)))
            return item

        fused = [(0, "Milk2")]
        self.assertEqual(item_readings([fused])["description"]["value"], "Milk2")
        item = item_readings([fused, [(0, "Milk"), (200, "2")]])
        self.assertEqual((item["description"]["value"], item["quantity"]["value"]), ("Milk", "2"))
        self.assertEqual((item["description"]["valueWord"], item["quantity"]["valueWord"]), (8, 9))
        other = item_readings([fused, [(0, "Milk"), (200, "3")]])
        self.assertEqual(other["description"]["value"], "Milk2")
        for tail, expected in [("Rp.", "Milk"), ("Tea", "Milk Tea")]:
            item = item_readings([[(0, "Milk"), (780, tail)]])
            self.assertEqual(item["description"]["value"], expected)

        def count_column(x):
            records = []
            lines = [[(0, "2"), (300, "Combo"), (500, "1"), (1200, "8.00")],
                     [(x, "3"), (300, "Coffee"), (1200, "6.00")],
                     [(0, "Total"), (1200, "14.00")], [(0, "Cash"), (1200, "14.00")]]
            for line, parts in enumerate(lines):
                for left, text in parts:
                    y = line * 160
                    record = [1, line, left, y, left+150, y+100, 950, 0, 0, *map(ord, text)]
                    records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            return purchases(json.loads(subprocess.check_output([runner, self.pack], input=data)))

        # Only the aligned count column supports including the final 1 in the name.
        combo, coffee = count_column(0)
        self.assertEqual((combo["description"]["value"], combo["quantity"]["value"]), ("Combo 1", "2"))
        self.assertEqual(combo["quantity"]["valueWord"], 0)
        self.assertEqual([s["word"] for s in combo["description"]["sources"]], [1, 2])
        self.assertEqual(coffee["quantity"]["value"], "3")
        self.assertEqual(count_column(140)[0]["description"]["value"], "Combo")

        def interrupted(parts):
            records = []
            rows = [[(0, "Green"), (700, "2"), (1000, "8.00")], parts,
                    [(0, "Soup"), (700, "1"), (1000, "5.00")],
                    [(0, "Total"), (1000, "13.00")], [(0, "Cash"), (1000, "13.00")]]
            for line, row in enumerate(rows):
                for x, text in row:
                    y = line * 140
                    record = [1, line, x, y, x+150, y+100, 950, 0, 0, *map(ord, text)]
                    records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            return purchases(json.loads(subprocess.check_output([runner, self.pack], input=data)))

        tea, soup = interrupted([(0, "Iced"), (220, "Tea")])
        name = tea["description"]
        self.assertEqual(name["value"], "Green Iced Tea")
        self.assertEqual((name["valueWord"], name["valueEnd"]), (0, 1))
        self.assertEqual((name["continuationWord"], name["continuationEnd"]), (3, 5))
        self.assertEqual([s["word"] for s in name["sources"]], [0, 3, 4])
        self.assertEqual(name["box"], [0, 0, 370, 240])
        self.assertEqual(tea["quantity"]["valueWord"], 1)
        self.assertEqual(tea["line_total"]["valueWord"], 2)
        self.assertEqual(soup["description"]["value"], "Soup")
        for middle in [[(0, "+Milk")], [(240, "Milk")], [(0, "Milk"), (1000, "2.00")]]:
            name = interrupted(middle)[0]["description"]
            self.assertEqual(name["value"], "Green")
            self.assertNotIn("continuationWord", name)

        # An isolated I is not itself a count. A second pass at the same
        # position can supply a real 1 and unblock subsequent children.
        records = []
        for line, parts in enumerate([[(0, "1"), (200, "Combo"), (1200, "20.00")],
                                      [(350, "I"), (550, "Milk")], [(350, "1"), (550, "Bread")],
                                      [(0, "Total"), (1200, "20.00")], [(0, "Cash"), (1200, "20.00")]]):
            for left, text in parts:
                record = [1, line, left, 150*line, left+100, 150*line+100, 900, 0, 0, *map(ord, text)]
                records.append(" ".join(map(str, record)))
        for token, x, expected in [("1", 350, True), ("2", 350, False), ("1", 550, False)]:
            other = f"1 0 {x} 150 {x+100} 250 950 1 0 {ord(token)}"
            data = "\n".join([str(len(records)+1), *records, other, ""]).encode()
            item, = purchases(json.loads(subprocess.check_output([runner, self.pack], input=data)))
            if expected:
                milk, bread = item["modifiers"]
                self.assertEqual([c["description"]["value"] for c in (milk, bread)], ["Milk", "Bread"])
                self.assertEqual(milk["quantity"]["value"], "1")
                self.assertEqual(milk["quantity"]["sources"][0]["run"], 1)
            else:
                self.assertNotIn("modifiers", item)

        # Long modifier lists can continue after a tax marker at the price edge.
        def combo(suffix, extra=(), missing=False, narrow=False, priced=False, addon=False):
            lines = [[(0, "1"), (200, "Meal"), (1200, "20.00"), (1320, suffix)]]
            for i in range(10):
                parts = [(550, "Green"), (730, "Tea"), (930, "Large")]
                if narrow and i == 2:
                    parts.insert(0, (350, "I"))
                elif not missing or i != 2:
                    parts.insert(0, (350, "1"))
                if addon and i == 2:
                    parts.append((1200, "4.00"))
                if priced and i == 2:
                    parts = [(0, "1"), (200, "Soup"), (1200, "4.00")]
                    lines.append(parts)
                    break
                lines.append(parts)
            amount = "24.00" if priced or addon else "20.00"
            lines.extend([[(0, "Total"), (1200, amount)], [(0, "Cash"), (1200, amount)]])
            records = []
            for line, parts in enumerate(lines):
                for left, text in parts:
                    y = 150 * line
                    record = [1, line, left, y, left+100, y+100, 900, 0, 0, *map(ord, text)]
                    records.append(" ".join(map(str, record)))
            for run, (x, token) in enumerate(extra, 1):
                records.append(f"1 0 {x} 450 {x+100} 550 950 {run} 0 {ord(token)}")
            data = "\n".join([str(len(records)), *records, ""]).encode()
            items = purchases(json.loads(subprocess.check_output([runner, self.pack], input=data)))
            if priced:
                self.assertEqual(len(items), 2)
                self.assertEqual(items[1]["description"]["value"], "Soup")
                self.assertEqual(items[1]["line_total"]["value"], "4.00")
            return items[0]

        meal = combo("T")
        self.assertEqual(len(meal["modifiers"]), 10)
        self.assertEqual(meal["modifiers"][-1]["description"]["value"], "Green Tea Large")
        self.assertEqual([s["word"] for s in meal["line_total"]["sources"]], [2])
        self.assertNotIn("modifiers", combo("VAT"))
        self.assertEqual(len(combo("T", priced=True)["modifiers"]), 2)
        mixed = combo("T", addon=True)["modifiers"]
        self.assertEqual(len(mixed), 10)
        self.assertEqual(mixed[2]["line_total"]["value"], "4.00")
        self.assertEqual([i for i, m in enumerate(mixed) if "line_total" in m], [2])
        unclear = combo("T", narrow=True)["modifiers"]
        self.assertEqual(len(unclear), 10)
        self.assertEqual(unclear[2]["description"]["value"], "Green Tea Large")
        self.assertNotIn("quantity", unclear[2])
        recovered = combo("T", [(350, "2")], True)["modifiers"]
        self.assertEqual(len(recovered), 10)
        self.assertEqual(recovered[2]["quantity"]["value"], "2")
        self.assertEqual(recovered[2]["quantity"]["sources"][0]["run"], 1)
        for extra in [[], [(130, "2")], [(350, "2"), (350, "1")]]:
            self.assertEqual(len(combo("T", extra, True)["modifiers"]), 2)

        # Keep each count with the closest row when tall OCR boxes overlap.
        records = []
        for line, parts in enumerate([["1", "Coffee", "3.00"], ["2", "Tea", "4.00"],
                                      ["Total", "7.00"], ["Cash", "7.00"]]):
            for left, text in zip([0, 200, 600] if len(parts) == 3 else [200, 600], parts):
                top = [0, 72, 250, 450][line] + (5 if left == 600 else 0)
                record = [1, line, left, top, left+150, top+100, 900, 0, 0, *map(ord, text)]
                records.append(" ".join(map(str, record)))
        data = "\n".join([str(len(records)), *records, ""]).encode()
        items = purchases(json.loads(subprocess.check_output([runner, self.pack], input=data)))
        self.assertEqual([(item["description"]["value"], item["quantity"]["value"])
                          for item in items], [("Coffee", "1"), ("Tea", "2")])

        def stacked_item(top, bottom, right):
            records = []
            for line, parts in enumerate([top, bottom, [(0, "Total"), (right, bottom[-1][1])],
                                           [(0, "Cash"), (right, bottom[-1][1])]]):
                for left, text in parts:
                    y = 150 * line
                    record = [1, line, left, y, left+100, y+100, 900, 0, 0, *map(ord, text)]
                    records.append(" ".join(map(str, record)))
            data = "\n".join([str(len(records)), *records, ""]).encode()
            item, = purchases(json.loads(subprocess.check_output([runner, self.pack], input=data)))
            return item

        item = stacked_item([(0, "Tea"), (150, "(L)")], [(0, "1"), (450, "3.00"), (900, "3.00")], 900)
        self.assertEqual(item["description"]["value"], "Tea (L)")
        self.assertEqual(item["description"]["valueEnd"], 2)

        # A repeated price beside the barcode still represents one purchase.
        item = stacked_item([(0, "Towels"), (200, "1"), (300, "/box"), (600, "45.00")],
                            [(0, "123456789"), (900, "45.00")], 900)
        self.assertEqual(item["line_total"]["valueWord"], 5)
        self.assertEqual(item["unit_price"]["valueWord"], 3)
        self.assertEqual(item["item_code"]["value"], "123456789")

        # A pack size can extend past the price column on the following line.
        item = stacked_item([(0, "Napkins"), (500, "12"), (650, "Pcs")],
                            [(0, "2x"), (300, "3.00"), (600, "6.00")], 600)
        self.assertEqual(item["description"]["value"], "Napkins 12 Pcs")
        self.assertEqual(item["quantity"]["value"], "2x")

        def interpret(runs):
            words = []
            for run, lines in enumerate(runs):
                for line, (label, value, confidence) in enumerate(lines):
                    y = 200 * line
                    for x, text in [(0, label), (600, value)]:
                        record = [1, line, x, y, x + 400, y + 100, confidence, run, 0, *map(ord, text)]
                        words.append(" ".join(map(str, record)))
            payload = "\n".join([str(len(words)), *words, ""]).encode()
            return json.loads(subprocess.check_output([runner, self.pack], input=payload))["rows"]

        rows = interpret([[("Total", "10.00", 990), ("Cash", "25.00", 900), ("Change", "5.00", 900)],
                          [("Total", "20.00", 700)], [("Total", "30.00", 600)]])
        self.assertEqual(len(rows), 3)
        best, = [r for r in rows if r["role"] == "total"]
        self.assertEqual((best["value"], best["run"], best["ocrConfidence"]), ("20.00", 1, 700))
        self.assertTrue(best["selected"] and best["conflict"])
        self.assertEqual(best["check"], "cash-change")
        self.assertEqual(best["sources"][0]["kind"], "ocr")
        self.assertNotIn("operators", best["sources"][0])
        self.assertTrue(all(a["fieldId"] == best["fieldId"] for a in best["alternatives"]))
        others = best["alternatives"]
        self.assertEqual([(r["value"], r["run"]) for r in others], [("10.00", 0), ("30.00", 2)])
        self.assertTrue(all(not r["selected"] and "alternatives" not in r for r in others))
        self.assertEqual(best["scoreMargin"], best["score"] - max(r["score"] for r in others))
        self.assertIsNone(rows[0]["scoreMargin"])
        # A till can stop at subtotal. Keep the source and both roles.
        settlement = [("Subtotal", "15.80", 960), ("Cash", "20.00", 960), ("Your Change", "4.20", 960)]
        rows = interpret([settlement])
        total, = [r for r in rows if r["role"] == "total"]
        subtotal, = [r for r in rows if r["role"] == "subtotal"]
        self.assertEqual((total["value"], total["amount"], total["check"]), ("15.80", "15.80", "cash-change"))
        self.assertEqual(total["sources"], subtotal["sources"])
        self.assertEqual(total["inference"], "tender-match")
        self.assertNotEqual(total["fieldId"], subtotal["fieldId"])
        self.assertFalse(total["conflict"])
        for observed, expected in [("15.80", True), ("16.80", False)]:
            rows = interpret([settlement, [("Subtotal", observed, 900)]])
            self.assertEqual(any(r["role"] == "total" for r in rows), expected)
        for lines in [settlement[:2], settlement[:2] + [("Change", "4.10", 960)],
                      [("Subtotal", "EUR15.80", 960), ("Cash", "USD20.00", 960), settlement[-1]],
                      settlement + [("Card Paid", "3.00", 960)], settlement + [settlement[1]],
                      settlement + [settlement[0]]]:
            self.assertNotIn("total", [r["role"] for r in interpret([lines])])
        explicit, = [r for r in interpret([settlement + [("Total", "12.80", 960)]]) if r["role"] == "total"]
        self.assertEqual(explicit["value"], "12.80")
        self.assertFalse(explicit.get("alternatives"))

        # Preserve the observed dash. Only an ordered, reconciled cash
        # settlement can establish its interpretation as a decimal point.
        for cash, change in [("20-50", "15-20"), ("20.50", "15.20")]:
            rows = interpret([[("Total", "5-30", 960), ("Cash", cash, 960), ("Change", change, 960)]])
            total, = [r for r in rows if r["role"] == "total"]
            self.assertEqual((total["value"], total["amount"], total["check"]), ("5-30", "5.30", "cash-change"))
            self.assertEqual(total["sources"][0]["word"], 1)
        for rest in [[], [("Cash", "20-50"), ("Change", "15-25")],
                     [("Cash", "USD20.50"), ("Change", "EUR15.20")],
                     [("Change", "15.20"), ("Cash", "20.50")],
                     [("Cash", "20.50"), ("Change", "15.20"), ("Change", "15.10")]]:
            rows = interpret([[("Total", "5-30", 960), *((k, v, 960) for k, v in rest)]])
            self.assertNotIn("total", [r["role"] for r in rows])
        self.assertNotIn("total", [r["role"] for r in self.interpret(
            ["Total 5-30", "Cash 20.50", "Change 15.20"])["rows"]])

        # Disagreeing subtotal observations do not participate in cash minus change.
        rows = interpret([[("Subtotal", "150.00", 990), ("Total", "114.90", 990),
                           ("Cash", "200.00", 900), ("Change", "25.10", 900)],
                          [("Subtotal", "150.01", 800), ("Total", "174.90", 700)]])
        best, = [r for r in rows if r["role"] == "total"]
        self.assertEqual((best["value"], best["check"]), ("174.90", "cash-change"))
        self.assertEqual(best["alternatives"][0]["value"], "114.90")

        tied, = interpret([[("Total", "10.00", 900)], [("Total", "11.00", 900)]])
        self.assertEqual((tied["run"], tied["scoreMargin"], tied["conflict"]), (0, 0, True))
        same, = interpret([[("Total", "10.00", 900)], [("Total", "10,00", 900)]])
        self.assertFalse(same["conflict"])
        clock, = interpret([[("Time", "10:35", 900)], [("Time", "10:36", 820)]])
        self.assertTrue(clock["conflict"])

    def test_net_sales_subtotal(self):
        result = self.interpret(["Coffee 5.00", "Net Sales 5.00", "Tax 0.50", "Total 5.50", "Cash 5.50"])
        subtotal, = [r for r in result["rows"] if r["role"] == "subtotal"]
        self.assertEqual((subtotal["label"], subtotal["value"]), ("Net Sales", "5.00"))
        self.assertEqual([i["description"]["value"] for i in purchases(result)], ["Coffee"])

    def test_composed_totals(self):
        for label, role in [("Total After Adj Incl GST", "amount_due"), ("Total Due (GST Inc)", "amount_due"),
                            ("TakeOut Total (incl GST)", "total"), ("Total (Eat In)", "total"),
                            ("Summa pyöristyksen jälkeen", "amount_due"), ("Total After Rounding", "amount_due")]:
            row, = self.interpret([label+" 10,60"])["rows"]
            self.assertEqual((row["role"], row["label"], row["amount"]), (role, label, "10.60"))
        for label in ["Total tax", "Total items", "Total savings", "Total unrelated incl GST", "After rounding"]:
            self.assertFalse(any(r["role"] in ("total", "amount_due") for r in self.interpret([label+" 10.00"])["rows"]))
        self.pack.write_text(compose(["invoices"], ["en"]))
        self.assertFalse(self.interpret(["Total After Rounding 10.00"])["rows"])

    def test_settlement(self):
        lines = ["Subtotal 10.00", "Tax 1.02", "Service Charge 2.00", "Tip 1.00", "Discount 1.00",
                 "Rounding -0.02", "Total 13.02", "Total After Adj Incl GST 13.00"]
        rows = self.interpret(lines)["rows"]
        self.assertEqual(rows[2]["role"], "service_charge")
        self.assertEqual(rows[5]["amount"], "-0.02")
        self.assertNotIn("check", rows[-2])
        self.assertEqual(rows[-1]["check"], "settlement")
        self.assertEqual(rows[-1]["value"], "13.00")
        gross = ["Total 10.98", "Rounding 0.02", "Total After Rounding 11.00"]
        self.assertEqual(self.interpret(gross)["rows"][-1]["check"], "settlement")
        self.assertNotIn("check", self.interpret(gross[::2])["rows"][-1])
        for extra in ["Rounding 0.02", "Service Charge 5.00"]:
            result = self.interpret(lines + [extra])
            self.assertNotIn("check", result["rows"][7])
        self.assertFalse(any(r["role"] == "total" for r in self.interpret(lines[:6])["rows"]))

    def test_independent_total_checks(self):
        def checks(lines):
            return [r.get("check") for r in self.interpret(lines)["rows"] if r["role"] == "total"]

        self.assertEqual(checks(["Subtotal 9.00", "Tax 1.00", "Total 10.00",
                                 "Cash 15.00", "Cash 16.00", "Change 5.00"]),
                         ["subtotal+tax+tip-discount"])
        for lines in (["Subtotal 9.00", "Tax 2.00", "Total 10.00", "Cash 15.00", "Change 5.00"],
                      ["Total 10.00", "Cash 15.00", "Change 5.00", "Change 6.00"],
                      ["Total USD10.00", "Cash EUR15.00", "Change EUR5.00"],
                      ["Subtotal 9.00", "Subtotal 8.00", "Total 10.00", "Cash 10.00"]):
            with self.subTest(lines=lines):
                self.assertEqual(checks(lines), [None])

    def test_typed_values(self):
        for text in ["$10.60", "RM10.60", "10.60USD", "10,60"]:
            row, = self.interpret(["Total " + text])["rows"]
            self.assertEqual((row["amount"], row["value"]), ("10.60", text))
        rate, number = self.interpret(["Interest Rate: 3.95% p.a.", "Account number: 00123"])["rows"]
        self.assertEqual((rate["percent"], rate["value"]), ("3.95", "3.95% p.a."))
        self.assertEqual(number["value"], "00123")
        self.assertNotIn("amount", number)

    def test_repository_receipts(self):
        fixtures = sorted((ROOT/"test/corpus/synth/pdf").glob("receipt-*.pdf"))
        self.assertGreaterEqual(len(fixtures), 8)
        for path in fixtures:
            with self.subTest(layout=path.stem):
                result = json.loads(subprocess.check_output([DRIVER, "--out=annotations", f"--lexicon={self.pack}", path]))
                rows = result["rows"]
                fields = {r["role"]: r for r in rows}
                self.assertEqual(fields["organization"]["value"], "Market Kitchen")
                self.assertEqual(fields["date"]["value"], "2026-10-22")
                items = purchases(result)
                if path.stem == "receipt-long":
                    expected = [(f"Item {i:02}", "1", "2.00", "2.00") for i in range(54)]
                    summary = ("107.00", "8.56", "117.56")
                else:
                    expected = [("Bread", "1", "3.00", "3.00"), ("Soup", "2", "4.00", "8.00")]
                    summary = ("10.00", "0.80", "12.80")
                    if path.stem == "receipt-leaders":
                        expected[0] = ("Bread", None, None, "3.00")
                    if path.stem == "receipt-modifiers":
                        expected.append(("extra cheese", None, None, "1.50"))
                        summary = ("11.50", "0.92", "14.42")
                self.assertEqual(tuple(fields[k]["amount"] for k in ("subtotal", "tax", "total")), summary)
                self.assertEqual(fields["discount"]["amount"], "1.00")
                self.assertEqual(fields["tip"]["amount"], "2.00")
                self.assertNotIn("card_payment", fields)
                if path.stem in ("receipt-card", "receipt-long"):
                    self.assertEqual(fields["card_number"]["sensitivity"], "sensitive")
                    self.assertEqual(fields["card_number"]["value"], "**** 1234")
                self.assertEqual([tuple(item.get(k, {}).get("value") for k in
                                        ("description", "quantity", "unit_price", "line_total"))
                                  for item in items], expected)

    def test_split_item_prices(self):
        lines = ["Receipt", "Coffee 2 10. 00 20. 00", "Rice 1 16 , 500",
                 "Subtotal 16,520", "Total 16,520"]
        coffee, rice = purchases(self.interpret(lines))
        for field, value, length in [(coffee["unit_price"], "10.00", 2),
                                     (coffee["line_total"], "20.00", 2),
                                     (rice["line_total"], "16,500", 3)]:
            self.assertEqual(field["value"], value)
            self.assertEqual(field["valueEnd"] - field["valueWord"], length)
            self.assertEqual(len(field["sources"]), length)
        self.assertEqual(coffee["quantity"]["value"], "2")
        self.assertNotIn("unit_price", rice)

    def test_split_price(self):
        for printed, value in [("16, 500", "16,500"), ("Rp224, 908", "Rp224,908"), ("10. 60", "10.60")]:
            row, = self.interpret(["Total " + printed])["rows"]
            self.assertEqual(row["value"], value)
            self.assertEqual(len(row["sources"]), 2)
        self.assertFalse(any(r["value"] == "1060" for r in self.interpret(["Total 10 60"])["rows"]))

    def test_free_item_and_group_fragments(self):
        for printed, count in [("0", 1), ("0.00", 1), ("000", 0), ("00", 0)]:
            result = self.interpret(["Receipt", "Bag 1 " + printed, "Subtotal 3.00", "Total 3.00"])
            self.assertEqual(len(purchases(result)), count, printed)
        result = self.interpret(["Tea 1 3.00 3.00", "Subtotal 3.00", "Total 3.00"])
        self.assertEqual(purchases(result)[0]["description"]["value"], "Tea")

    def test_split_item_counts(self):
        for count in ["2 PCS", "2PCS", "2Prs"]:
            result = self.interpret(["Receipt", "Blue Socks", count + " 3.00 6.00",
                                     "Subtotal 6.00", "Total 6.00"])
            item, = purchases(result)
            self.assertEqual(item["description"]["value"], "Blue Socks")
            self.assertEqual(item["quantity"]["value"], count.split()[0])
        item, = purchases(self.interpret(["Receipt", "Roll 3pcs", "1 5.00 5.00",
                                "Subtotal 5.00", "Total 5.00"]))
        self.assertEqual(item["description"]["value"], "Roll 3pcs")
        self.assertEqual(item["quantity"]["value"], "1")

    def test_item_reductions(self):
        result = self.interpret(["Receipt", "901016 Apple 2 x 3.00 6.00", "Discount (20%) 4.80",
                                 "Coffee 2.00", "Subtotal 6.80", "Total 6.80", "Cash 6.80"])
        apple, coffee = purchases(result)
        self.assertEqual([apple[k]["value"] for k in ("item_code", "description", "line_total", "item_subtotal")],
                         ["901016", "Apple", "6.00", "4.80"])
        self.assertNotIn("item_discount", coffee)
        result = self.interpret(["Receipt", "Apple 6.00", "Discount -1.00", "Toast 1.00",
                                 "Subtotal 6.00", "Total 6.00", "Cash 6.00"])
        self.assertEqual(purchases(result)[0]["item_discount"]["value"], "-1.00")
        result = self.interpret(["Receipt", "Chocolate 50% 6.00", "Subtotal 6.00",
                                 "Discount -1.00", "Total 5.00", "Cash 5.00"])
        item, = purchases(result)
        self.assertNotIn("item_subtotal", item)
        self.assertNotIn("item_discount", item)
        self.assertIn("discount", [r["role"] for r in result["rows"]])

    def test_receipt_header_boundaries(self):
        lines = ["Receipt", "Date:11/02/23", "Rice 1 Rp.25.000",
                 "Subtotal Rp.25.000", "Total Rp.25.000", "Cash Rp.25.000"]
        fields = {r["role"]: r for r in self.interpret(lines)["rows"]}
        self.assertEqual(fields["date"]["value"], "11/02/23")
        self.assertEqual(fields["date"]["valueStartScalar"], 5)
        self.assertEqual(len(fields["date"]["sources"]), 1)
        self.assertNotIn("organization", fields)
        self.assertEqual(fields["total"]["amount"], "25000.00")
        self.assertEqual(fields["total"]["currency"], "IDR")
        for printed in ["11-Feb-2023", "11/February/23"]:
            lines[1] = printed
            date, = [r for r in self.interpret(lines)["rows"] if r["role"] == "date"]
            self.assertEqual(date["value"], printed)
        for printed in ["Date:32/02/23", "Order:11/02/23", "11-SKU-2023"]:
            lines[1] = printed
            self.assertNotIn("date", [r["role"] for r in self.interpret(lines)["rows"]])

    def test_inline_fields(self):
        result = self.interpret(["Receipt", "Coffee 4.00", "Items:1", "Total:4.00", "Cash:5.00", "Change:1.00"])
        fields = {r["role"]: r for r in result["rows"]}
        for role, label, amount in [("item_count", "Items:", "1"), ("total", "Total:", "4.00"),
                                    ("cash", "Cash:", "5.00"), ("change", "Change:", "1.00")]:
            row = fields[role]
            self.assertEqual((row["label"], row["value"]), (label, amount))
            self.assertEqual(row["valueStartScalar"], len(label))
            self.assertEqual(row["labelWords"], [row["valueWord"], row["valueEnd"]])
            self.assertEqual(len(row["sources"]), 1)
        self.assertFalse(self.interpret(["Total:4.00x", "Items:1x", "Order:100"])["rows"])

    def test_corroborating_totals(self):
        for lines, expected in [
            (["Total 10.02", "Rounding -0.02", "Total 10.00"], "10.00"),
            (["Total 15.00", "Total 12.00", "Cash -20.00", "Change 8.00"], "12.00"),
            (["Total 15.00", "Total 12.00", "Cash -12.00"], "15.00"),
            (["Total 4.00", "Grand Total 5.00", "Card 5.00"], "5.00"),
            (["Total 10.02", "Total 10.00", "Cash 12.02", "Change 2.00"], "10.02"),
        ]:
            totals = [r for r in self.interpret(lines)["rows"] if r["role"] == "total"]
            self.assertEqual(max(totals, key=lambda r: r["score"])["value"], expected)

    def test_joined_receipt_header_words(self):
        def fields(street, contact="Tel:123456"):
            lines = ["Example Trading SDN BHD", street, "43000 Kajang", contact,
                     "Tax Invoice", "Rice 12.00", "Total 12.00", "Cash 12.00"]
            return {r["role"]: r for r in self.interpret(lines)["rows"]}

        for street in ("12,JALAN MELATI", "No.12,JLN MELATI", "12, JALAN MELATI"):
            with self.subTest(street=street):
                header = fields(street)
                self.assertEqual(header["organization"]["value"], "Example Trading SDN BHD")
                self.assertEqual(header["address"]["value"], street + " 43000 Kajang")
        for street in ("TMN Melati", "Dataran Melati", "Block 2"):
            self.assertEqual(fields(street, "https://example.org")["address"]["value"],
                             street + " 43000 Kajang")
        self.assertNotIn("address", fields("12,Example MELATI"))
        self.pack.write_text(compose(["identity", "receipts"], ["en"]))
        self.assertNotIn("address", fields("12,JALAN MELATI"))

    def test_receipt_evidence(self):
        lines = ["Example Foods Ltd", "18 Market Street", "London", "Tel: 01234567890",
                 "Coffee 2 3.00 6.00", "Toast 1 2.00 2.00", "Subtotal 8.00", "Tax 1.00",
                 "Total 9.00", "Cash 10.00", "Change 1.00", "03/04/2026"]
        result = self.interpret(lines)
        fields = {r["role"]: r for r in result["rows"]}
        self.assertEqual(fields["organization"]["value"], "Example Foods Ltd")
        self.assertEqual(fields["address"]["value"], "18 Market Street London")
        self.assertEqual(fields["address"]["inference"], "receipt-address")
        self.assertEqual(fields["address"]["sensitivity"], "potentially_sensitive")
        self.assertEqual(fields["date"]["value"], "03/04/2026")
        coffee, toast = purchases(result)
        self.assertEqual([coffee[k]["value"] for k in ("description", "quantity", "unit_price", "line_total")],
                         ["Coffee", "2", "3.00", "6.00"])
        self.assertEqual(toast["description"]["value"], "Toast")
        for field in coffee.values():
            self.assertEqual([s["word"] for s in field["sources"]],
                             list(range(field["valueWord"], field["valueEnd"])))
        self.pack.write_text(compose(["receipts"], ["en"]))
        self.assertNotIn("address", [r["role"] for r in self.interpret(lines)["rows"]])
        self.pack.write_text(compose(["identity"], ["en"]))
        self.assertFalse(purchases(self.interpret(lines)))

    def test_credit_after_rounded_payable(self):
        summary = ["Total 42.33", "Rounding 42.35"]
        for tender in ("Credit", "Debit"):
            result = self.interpret([*summary, tender + " 42.35"])
            self.assertEqual(result["genre"], "receipt")
            fields = {r["role"]: r for r in result["rows"]}
            self.assertEqual(fields["card_payment"]["value"], "42.35")
            self.assertEqual(fields["card_payment"]["label"], tender)
            self.assertEqual(fields["amount_due"]["amount"], "42.35")
        for lines in ([*summary, "Credit 40.00"],
                      [*summary, "Credit 42.35", "Balance 305.00"],
                      ["Account Number: AB12345", *summary, "Debit 42.35"],
                      ["Total 40.00", "Rounding 42.35", "Credit 42.35"],
                      ["Total USD42.33", "Rounding USD42.35", "Credit EUR42.35"],
                      ["Total 42.33", "Credit 42.35", "Rounding 42.35"]):
            with self.subTest(lines=lines):
                result = self.interpret(lines)
                self.assertNotIn("card_payment", [r["role"] for r in result["rows"]])

    def test_inferred_payment(self):
        lines = ["Total 72.74", "Rounding 72.75", "Cash 100.00", "Change 27.25"]
        best = max(self.interpret(lines)["rows"], key=lambda r: r["score"])
        self.assertEqual((best["value"], best["inference"]), ("72.75", "rounded-payable"))
        self.assertFalse(any(r.get("inference") == "rounded-payable" for r in
                             self.interpret(["Total 10.00", "Rounding 72.75"])["rows"]))
        def recovered(lines):
            return [r["value"] for r in self.interpret(lines)["rows"] if r.get("inference") == "tender-match"]
        self.assertEqual(recovered(["Unclear 12.30", "Cash 20.00", "Change 7.70"]), ["12.30"])
        self.assertFalse(recovered(["Unclear 12.30", "Cash 20.00", "Change 7.00"]))
        self.assertFalse(recovered(["Cash 20.00", "Change 7.70"]))
        self.assertFalse(recovered(["Unclear 12.30", "Cash 20.00", "Change 7.70", "Change 8.00"]))

    def test_bank_heading(self):
        doc = self.folder/"heading.pdf"
        def banks(lines, heading=True):
            doc.write_bytes(pdf(lines, heading))
            out = subprocess.check_output([DRIVER, "--out=annotations", f"--lexicon={self.pack}", doc])
            return [r for r in json.loads(out)["rows"] if r["role"] == "bank_name"]
        account = "Account number: 00123"
        for title in ["Example Regional Bank", "Example Banking Group", "ExampleBank Limited"]:
            row, = banks([title, account])
            self.assertEqual((row["value"], row["inference"]), (title, "bank-heading"))
        self.assertFalse(banks(["Bank Statement", account]))
        self.assertFalse(banks(["Example Bank", account], False))
        self.assertFalse(banks(["Example Bank", "Total 3.00"]))
        self.assertEqual([r["value"] for r in banks(["Example Bank", account, "Bank name: Other Bank"])], ["Other Bank"])

    def test_arithmetic(self):
        lines = ["Subtotal 100.00", "Tax 16.00", "Tip 10.00", "T0tal USD 126.00"]
        result = self.interpret(lines, "fi-FI")
        row = result["rows"][-1]
        self.assertEqual(row["edits"], 1)
        self.assertEqual(row["check"], "subtotal+tax+tip-discount")
        self.assertEqual(row["currency"], "USD")
        self.assertEqual(result["rows"][0]["currencySource"], "document")
        self.assertNotIn("check", self.interpret(lines+["Cash 200.00", "Change 50.00"])["rows"][3])
        self.assertFalse(self.interpret(["Total 12:43", "Tax 10%"])["rows"])

    def test_foreign_sub_lines_stay_in_the_transaction_table(self):
        # D1273: a card's foreign transaction prints the amount, the currency and the rate on three lines
        # under its description, the first a little further below the row than the lines that follow.
        def row(y, date, desc, amount, sub=()):
            out = [(45, y, date), (164, y, desc), (540, y, amount)]
            return out + [(164, y + 13.2 + 9.6*k, t) for k, t in enumerate(sub)]
        words, y = [(45, 100, "Date"), (164, 100, "Description"), (540, 100, "Amount")], 124
        foreign = ("$801.00", "MXN", "18.387521968 Exchange Rate")
        for i in range(7):
            sub = foreign if i % 3 == 1 else ()
            words += row(y, "Nov %d" % (i + 3), "EXAMPLE MERCHANT %d CITY" % i, "$%d.25" % (i + 9), sub)
            y += (13.2 + 9.6*2 + 16.8) if sub else 24
        stream = b"BT /F1 8 Tf " + b" ".join(b"1 0 0 1 %.2f %.2f Tm (%s) Tj" % (x, 800 - y, t.encode("latin1"))
                                            for x, y, t in words) + b" ET"
        doc = self.folder/"sublines.pdf"
        doc.write_bytes(stream_pdf(stream))
        model = json.loads(subprocess.check_output([DRIVER, "--out=json", doc]))
        tables = []
        def walk(n):
            if n.get("kind") == "table": tables.append(n)
            for c in n.get("children", []): walk(c)
        walk(model["body"])
        self.assertEqual(len(tables), 1)
        text = json.dumps(tables[0])
        for i in range(7): self.assertIn("EXAMPLE MERCHANT %d CITY" % i, text)
        self.assertIn("Exchange Rate", text)

    def ruled_statement(self, name, extra=(), payment=False):
        # A card statement ruled under every transaction (fake merchants); foreign charges print their
        # amount, currency and rate on three lines under the description.
        segments, words, rules = [(45, 105), (105, 164), (164, 487), (487, 591)], list(extra), []
        y = 138.25
        rules.append(y - 10.6)
        words += [(45.12, y, "Trans Date"), (105.12, y, "Post Date"), (163.92, y, "Description"), (560.4, y, "Amount")]
        y += 16.8
        foreign = ("$801.00", "MXN", "18.387521968 Exchange Rate")
        for i in range(10):
            sub = foreign if i in (1, 2, 3, 7) else ()
            rules.append(y - 10.6)
            amount = "- $50.00" if payment and i == 9 else "$%d.25" % (i + 9)
            words += [(45.12, y, "Nov %d" % (i + 3)), (105.12, y, "Nov %d" % (i + 4)),
                      (163.92, y, "EXAMPLE MERCHANT %d CITY" % i), (587.5 - 4.6*len(amount), y, amount)]
            last = y
            for k, t in enumerate(sub):
                last = y + 13.2 + 9.6*k
                words.append((163.92, last, t))
            y = last + 16.8
        rules.append(y - 10.6)
        stream = b"q 0.5 w " + b" ".join(b"%.1f %.1f m %.1f %.1f l S" % (a, 792 - r, b, 792 - r)
                                         for r in rules for a, b in segments) + b" Q BT /F1 9.47 Tf "
        stream += b" ".join(b"1 0 0 1 %.2f %.2f Tm (%s) Tj" % (x, 792 - y, t.encode("latin1")) for x, y, t in words) + b" ET"
        doc = self.folder/name
        doc.write_bytes(stream_pdf(stream))
        return doc

    def test_a_ledger_gives_its_dates_and_descriptions(self):
        # D1278: a running-balance ledger gives date and description cells as a card table does; its month-and-day
        # dates take their year from the period printed as a line of its own.
        cols = [45, 110, 380, 480]
        words = [(45, 70, "Oct 1 - Oct 31, 2031"), (45, 100, "Date"), (110, 100, "Description"),
                 (380, 100, "Amount"), (480, 100, "Balance")]
        balance, y = 1000_00, 118.0
        for d in range(8):
            change = (-1 if d % 3 else 1) * (1500 + 125 * d)
            balance += change
            sign = "-" if change < 0 else "+"
            words += [(45, y, "Oct %d" % (d + 2)), (110, y, "Example payee number %d" % d),
                      (380, y, "%s$%d.%02d" % (sign, abs(change) // 100, abs(change) % 100)),
                      (480, y, "$%d.%02d" % (balance // 100, balance % 100))]
            y += 18
        stream = b"BT /F1 9 Tf " + b" ".join(b"1 0 0 1 %.2f %.2f Tm (%s) Tj" % (x, 792 - y, t.encode("latin1"))
                                             for x, y, t in words) + b" ET"
        doc = self.folder/"ledger.pdf"
        doc.write_bytes(stream_pdf(stream))
        out = json.loads(subprocess.check_output([DRIVER, "--out=resolved", f"--lexicon={self.pack}", doc]))
        self.assertIn("transactions", [f["key"] for f in out["index"]["facets"]])
        records = []
        def walk(n):
            records.extend(n.get("metadata", []))
            for c in n.get("children", []): walk(c)
        walk(out["document"]["body"])
        cells = [m for m in records if m.get("kind") == "cell"]
        self.assertIn("2031-10-02", {m.get("iso") for m in cells if m["key"] == "date"})
        self.assertEqual(sum(m["key"] == "description" for m in cells), 8)
        keys = {m.get("key") for m in records if m.get("kind") == "column"}
        self.assertTrue({"date", "description", "balance"} <= keys)

    def test_a_card_record_may_print_its_amount_on_the_next_line(self):
        # D1280: a card statement leaves the sale date empty and prints a foreign charge's amount on the line under
        # the description, beside the foreign figure. The dated row and the line under it are one transaction; a
        # payment in the summary shows the card convention; the state column ends the description.
        words = [(45, 40, "Billing Period: 03/02/31-04/01/31"), (45, 56, "Previous balance"), (300, 56, "$980.00"),
                 (45, 68, "Payments"), (300, 68, "-$250.00"), (45, 80, "Credits"), (300, 80, "-$5.00"),
                 (45, 92, "Purchases"), (300, 92, "+$310.00"),
                 (45, 170, "Sale"), (100, 170, "Post"), (45, 182, "Date"), (100, 182, "Date"),
                 (160, 182, "Description"), (540, 182, "Amount")]
        y = 200.0
        for d in range(5):
            words += [(100, y, "03/%02d" % (d + 3)), (160, y, "EXAMPLE STORE %d CITYNAME" % d), (420, y, "MX"),
                      (160, y + 15, "1,%03d.50 MEXICAN PESO" % (100 * d)), (545, y + 15, "$%d.25" % (60 + d))]
            y += 30
        rules = b" ".join(b"40 %.1f m 580 %.1f l S" % (792 - r, 792 - r) for r in (162, 187, y - 14))
        stream = b"q 0.5 w " + rules + b" Q BT /F1 9 Tf " + b" ".join(
            b"1 0 0 1 %.2f %.2f Tm (%s) Tj" % (x, 792 - y, t.encode("latin1")) for x, y, t in words) + b" ET"
        doc = self.folder/"split-card.pdf"
        doc.write_bytes(stream_pdf(stream))
        out = json.loads(subprocess.check_output([DRIVER, "--out=resolved", f"--lexicon={self.pack}", doc]))
        records = []
        def walk(n):
            records.extend(n.get("metadata", []))
            for c in n.get("children", []): walk(c)
        walk(out["document"]["body"])
        cells = [m for m in records if m.get("kind") == "cell"]
        self.assertEqual(sorted(m["amount"] for m in cells if m["key"] == "amount"),
                         ["60.25", "61.25", "62.25", "63.25", "64.25"])
        self.assertIn("2031-03-03", {m.get("iso") for m in cells if m["key"] == "date"})
        self.assertIn("EXAMPLE STORE 0 CITYNAME MX", {m.get("value") for m in cells if m["key"] == "description"})
        amount, = [m for m in records if m.get("kind") == "column" and m.get("key") == "amount"]
        self.assertEqual(amount.get("defaultSign"), -1)

    def test_a_short_ledger_headed_as_a_confirmed_one_is_a_ledger(self):
        # D1282: a savings account with an opening row, one interest payment and a closing row is too short for the
        # running-balance check. Headed as the checking ledger above it, it is a ledger, never a card table.
        def ledger(top, rows):
            out = [(45, top, "DATE"), (110, top, "DESCRIPTION"), (380, top, "AMOUNT"), (480, top, "BALANCE")]
            y = top + 18
            for date, text, amount, balance in rows:
                out += [(45, y, date), (110, y, text)]
                if amount: out.append((380, y, amount))
                out.append((480, y, balance))
                y += 18
            return out
        checking, balance = [("Oct 1", "Opening Balance", "", "$1,000.00")], 1000_00
        for d in range(8):
            change = (-1 if d % 3 else 1) * (2500 + 100 * d)
            balance += change
            checking.append(("Oct %d" % (d + 2), "Example payee %d" % d,
                             ("-" if change < 0 else "+") + "$%d.%02d" % (abs(change) // 100, abs(change) % 100),
                             "$%d.%02d" % (balance // 100, balance % 100)))
        savings = [("Oct 1", "Opening Balance", "", "$4,020.53"), ("Oct 31", "Monthly Interest Paid", "+$9.84", "$4,030.37"),
                   ("Oct 31", "Closing Balance", "", "$4,030.37")]
        words = [(45, 60, "Oct 1 - Oct 31, 2031"), (45, 80, "Checking")] + ledger(100, checking)
        words += [(45, 300, "Savings")] + ledger(320, savings)
        stream = b"BT /F1 9 Tf " + b" ".join(b"1 0 0 1 %.2f %.2f Tm (%s) Tj" % (x, 792 - y, t.encode("latin1"))
                                             for x, y, t in words) + b" ET"
        doc = self.folder/"two-ledgers.pdf"
        doc.write_bytes(stream_pdf(stream))
        out = json.loads(subprocess.check_output([DRIVER, "--out=resolved", f"--lexicon={self.pack}", doc]))
        records = []
        def walk(n):
            records.extend(n.get("metadata", []))
            for c in n.get("children", []): walk(c)
        walk(out["document"]["body"])
        self.assertFalse([m for m in records if m.get("check") == "card_convention"])
        self.assertIn("ledger_heading", {m.get("check") for m in records if m.get("kind") == "table"})
        self.assertIn("9.84", {m.get("amount") for m in records if m.get("kind") == "cell" and m.get("key") == "amount"})

    def test_a_card_record_with_its_sale_date_takes_the_amount_on_its_foreign_line(self):
        # D1283: Citi prints a rule under every line, both dates and the merchant on a record's first line and the
        # foreign amount with the charge on the second, under a cardholder's name and a `Purchases Prior to` heading.
        # D1284: the payment above them prints its post date only, and the header ends over it.
        words = [(36, 60, "Billing Period: 10/19/31-11/18/31"), (36, 190, "Sale"), (99, 190, "Post"), (36, 199, "Date"), (99, 199, "Date"),
                 (162, 199, "Description"), (540, 199, "Amount"), (36, 210, "Payments, Credits and Adjustments"),
                 (99, 218, "11/12"), (162, 218, "ONLINE PAYMENT, THANK YOU"), (540, 218, "-$75.00"),
                 (36, 236, "EXAMPLE A HOLDER"), (36, 253, "Purchases Prior to 11/18/31")]
        y = 266.0
        for d in range(3):
            words += [(36, y, "11/%02d" % (d + 3)), (99, y, "11/%02d" % (d + 4)),
                      (162, y, "EXAMPLE STORE %d CITYNAME YUC" % d), (300, y, "MX"),
                      (180, y + 13, "1,%03d.50 MEXICAN PESO" % (100 * d)), (546, y + 13, "$%d.25" % (60 + d))]
            y += 25
        words += [(36, y + 20, "Fees Charged"), (36, y + 38, "TOTAL FEES FOR THIS PERIOD"), (552, y + 38, "$0.00")]
        rules = [187, 204, 222] + [t + 2 for t in sorted({yy for _, yy, _ in words if 266 <= yy < y})]
        stream = (b"q 0.5 w " + b" ".join(b"36 %.1f m 576 %.1f l S" % (792 - r, 792 - r) for r in rules) + b" Q BT /F1 9 Tf "
                  + b" ".join(b"1 0 0 1 %.2f %.2f Tm (%s) Tj" % (x, 792 - yy, t.encode("latin1")) for x, yy, t in words)
                  + b" ET")
        doc = self.folder/"card-sale-dates.pdf"
        doc.write_bytes(stream_pdf(stream))
        out = json.loads(subprocess.check_output([DRIVER, "--out=resolved", f"--lexicon={self.pack}", doc]))
        records = []
        def walk(n):
            records.extend(n.get("metadata", []))
            for c in n.get("children", []): walk(c)
        walk(out["document"]["body"])
        amounts = sorted(m.get("amount") for m in records if m.get("kind") == "cell" and m.get("key") == "amount")
        self.assertEqual(["-75.00", "60.25", "61.25", "62.25"], amounts)
        dates = sorted(m.get("iso") for m in records if m.get("kind") == "cell" and m.get("key") == "date")
        self.assertEqual(["2031-11-03", "2031-11-04", "2031-11-05", "2031-11-12"], dates)

    def test_a_payment_alone_under_its_heading_is_a_card_record(self):
        # D1285: Citi prints the payment in its own small table, under the account summary, above the purchases' table.
        # Beside the document's card table, a table of one record in its shape is a card table too.
        words = [(36, 60, "Billing Period: 10/19/31-11/18/31"), (36, 75, "New balance:"), (200, 75, "$108.50"), (36, 88, "Minimum payment due:"), (200, 88, "$25.00"),
                 (36, 110, "ACCOUNT SUMMARY"), (36, 125, "Date"), (99, 125, "Description"), (520, 125, "Amount"),
                 (36, 138, "Payments, Credits and Adjustments"), (36, 150, "11/12"), (99, 150, "AUTOPAY PAYMENT RECEIVED"), (520, 150, "-$75.00"),
                 (36, 200, "EXAMPLE A HOLDER"), (36, 216, "Standard Purchases")]
        y = 240.0
        for d in range(3):
            words += [(36, y, "11/%02d" % (d + 3)), (99, y, "EXAMPLE STORE %d CITYNAME YUC" % d), (300, y, "MX"),
                      (120, y + 13, "1,%03d.50 MEXICAN PESO" % (100 * d)), (526, y + 13, "$%d.25" % (60 + d))]
            y += 25
        words += [(36, y + 30, "Fees Charged"), (36, y + 48, "TOTAL FEES FOR THIS PERIOD"), (532, y + 48, "$0.00")]
        rules = [120, 132, 156] + [t + 2 for t in sorted({yy for _, yy, _ in words if 240 <= yy < y})]
        stream = (b"q 0.5 w " + b" ".join(b"36 %.1f m 576 %.1f l S" % (792 - r, 792 - r) for r in rules) + b" Q BT /F1 9 Tf "
                  + b" ".join(b"1 0 0 1 %.2f %.2f Tm (%s) Tj" % (x, 792 - yy, t.encode("latin1")) for x, yy, t in words) + b" ET")
        doc = self.folder/"card-payment-table.pdf"
        doc.write_bytes(stream_pdf(stream))
        out = json.loads(subprocess.check_output([DRIVER, "--out=resolved", f"--lexicon={self.pack}", doc]))
        records = []
        def walk(n):
            records.extend(n.get("metadata", []))
            for c in n.get("children", []): walk(c)
        walk(out["document"]["body"])
        amounts = sorted(m.get("amount") for m in records if m.get("kind") == "cell" and m.get("key") == "amount")
        self.assertEqual(["-75.00", "60.25", "61.25", "62.25"], amounts)

    def test_a_printed_account_suffix_is_the_transactions_account(self):
        # D1286: `Account ending in 4321` is the account's suffix, never its number, and the transactions belong to it.
        for caption in ("Account ending in", "Tarjeta terminada en"):  # D1288: and in Spanish
            words = [(36, 60, "Billing Period: 10/19/31-11/18/31"), (36, 75, "New balance:"), (200, 75, "$108.50"), (36, 88, "Minimum payment due:"), (200, 88, "$25.00"), (36, 100, caption), (200, 100, "4321"),
                     (36, 110, "ACCOUNT SUMMARY"), (36, 125, "Date"), (99, 125, "Description"), (520, 125, "Amount"),
                     (36, 138, "Payments, Credits and Adjustments"), (36, 150, "11/12"), (99, 150, "AUTOPAY PAYMENT RECEIVED"), (520, 150, "-$75.00"),
                     (36, 200, "EXAMPLE A HOLDER"), (36, 216, "Standard Purchases")]
            y = 240.0
            for d in range(3):
                words += [(36, y, "11/%02d" % (d + 3)), (99, y, "EXAMPLE STORE %d CITYNAME YUC" % d), (300, y, "MX"),
                          (120, y + 13, "1,%03d.50 MEXICAN PESO" % (100 * d)), (526, y + 13, "$%d.25" % (60 + d))]
                y += 25
            words += [(36, y + 30, "Fees Charged"), (36, y + 48, "TOTAL FEES FOR THIS PERIOD"), (532, y + 48, "$0.00")]
            rules = [120, 132, 156] + [t + 2 for t in sorted({yy for _, yy, _ in words if 240 <= yy < y})]
            stream = (b"q 0.5 w " + b" ".join(b"36 %.1f m 576 %.1f l S" % (792 - r, 792 - r) for r in rules) + b" Q BT /F1 9 Tf "
                      + b" ".join(b"1 0 0 1 %.2f %.2f Tm (%s) Tj" % (x, 792 - yy, t.encode("latin1")) for x, yy, t in words) + b" ET")
            doc = self.folder/"card-account-suffix.pdf"
            doc.write_bytes(stream_pdf(stream))
            out = json.loads(subprocess.check_output([DRIVER, "--out=resolved", f"--lexicon={self.pack}", doc]))
            records = []
            def walk(n):
                records.extend(n.get("metadata", []))
                for c in n.get("children", []): walk(c)
            walk(out["document"]["body"])
            rows = json.loads(subprocess.check_output([DRIVER, "--out=annotations", f"--lexicon={self.pack}", doc]))["rows"]
            suffix = [r for r in rows if r["fieldKey"] == "account_suffix" and r["selected"]]
            self.assertEqual(["4321"], [r["value"] for r in suffix])
            self.assertEqual("sensitive", suffix[0]["sensitivity"])
            self.assertFalse([r for r in rows if r["fieldKey"] == "account_number"])
            facets = out["index"]["facets"]
            accounts = [i for i, f in enumerate(facets) if f["key"] == "account"]
            self.assertEqual(1, len(accounts))
            self.assertTrue([f for f in facets if f["key"] == "transactions"])
            self.assertTrue(all(f.get("parent") == accounts[0] for f in facets if f["key"] == "transactions"))

    def test_each_ledger_belongs_to_the_account_its_heading_names(self):
        # D1287: a bank statement heads each account's ledger with its name and number (`Primary - 47502913866`).
        doc = ROOT/"samples/bank-statement-real.pdf"
        out = json.loads(subprocess.check_output([DRIVER, "--out=resolved", "--ocr=0", f"--lexicon={self.pack}", doc]))
        nodes = {}
        def walk(n):
            nodes[n["id"]] = n
            for c in n.get("children", []): walk(c)
        walk(out["document"]["body"])
        facets = out["index"]["facets"]
        numbers = {}
        for i, f in enumerate(facets):
            if f["key"] == "account_number":
                m = nodes[f["node"]]["metadata"][f["metadata"]]
                self.assertEqual(("sensitive", "heading"), (m["sensitivity"], m["check"]))
                numbers[f["parent"]] = (m["name"], m["value"])
        self.assertEqual([("Primary", "47502913866"), ("Mia", "47518830427"), ("Sam", "47593364051")], list(numbers.values()))
        ledgers = [f["parent"] for f in facets if f["key"] == "transactions"]
        self.assertEqual(list(numbers), ledgers)

    def test_a_receipt_printing_mexican_marks_is_read_in_mexico(self):
        # D1291: the receipt's own marks (RFC, IVA, C.P., M.N., de C.V., México) set its region before the caller's guess;
        # Spain prints IVA and C.P. too, so those alone do not.
        def read(lines, name):
            stream = b"BT /F1 10 Tf " + b" ".join(b"1 0 0 1 %.2f %.2f Tm (%s) Tj" % (x, 792 - y, t.encode("latin1"))
                                                  for x, y, t in lines) + b" ET"
            doc = self.folder/name
            doc.write_bytes(stream_pdf(stream))
            return json.loads(subprocess.check_output([DRIVER, "--out=resolved", "--locale-guess=en-US",
                                                       f"--lexicon={self.pack}", doc]))
        def totals(out):
            found = []
            def walk(n):
                found.extend(m for m in n.get("metadata", []) if m.get("kind") == "field" and m.get("key") == "total")
                for c in n.get("children", []): walk(c)
            walk(out["document"]["body"])
            return found
        items = [(60, 200, "TORTILLAS 1KG"), (300, 200, "25.00"), (60, 215, "FRIJOL 900G"), (300, 215, "38.50"),
                 (60, 245, "SUBTOTAL"), (300, 245, "63.50"), (60, 260, "TOTAL"), (300, 260, "63.50")]
        mexico = read([(60, 80, "ABARROTES EJEMPLO S.A. DE C.V."), (60, 95, "RFC: AEJ010101AB1"),
                       (60, 110, "AV. EJEMPLO 100 C.P. 64000 MONTERREY, N.L.")] + items +
                      [(60, 280, "IVA INCLUIDO"), (60, 295, "SESENTA Y TRES PESOS 50/100 M.N.")], "mx.pdf")
        context = mexico["index"]["context"]
        self.assertEqual("document", context["regionSource"])
        self.assertTrue(context["locale"].endswith("-MX"), context["locale"])
        self.assertTrue(totals(mexico))
        self.assertTrue(all(t.get("currency") == "MXN" for t in totals(mexico)), totals(mexico))
        # D1293: the context carries a printed region's currency, for a document whose amounts are not read.
        self.assertEqual(("MXN", "document"), (context.get("currency"), context.get("currencySource")))
        header = read([(60, 80, "ABARROTES EJEMPLO S.A. DE C.V."), (60, 95, "RFC: AEJ010101AB1"),
                       (60, 110, "AV. EJEMPLO 100 C.P. 64000 MONTERREY, N.L."), (60, 200, "GRACIAS POR SU COMPRA")],
                      "header.pdf")["index"]["context"]
        self.assertEqual(("document", "MXN", "locale"),
                         (header["regionSource"], header.get("currency"), header.get("currencySource")))
        spain = read([(60, 80, "ULTRAMARINOS EJEMPLO S.L."), (60, 95, "NIF: B12345678"),
                      (60, 110, "CALLE EJEMPLO 10 C.P. 28001 MADRID")] + items + [(60, 280, "IVA INCLUIDO")], "es.pdf")
        self.assertNotEqual("document", spain["index"]["context"]["regionSource"])
        shop = read([(60, 80, "CAFE EJEMPLO"), (60, 95, "Calle Uno 5, Merida, Yucatan 97000, Mexico"),
                     (60, 200, "Cafe americano"), (300, 200, "MXN 45.00"), (60, 260, "Total"), (300, 260, "MXN 45.00")],
                    "shop.pdf")
        self.assertEqual("document", shop["index"]["context"]["regionSource"])

    def test_a_continued_card_ledger_keeps_its_columns_over_its_total_lines(self):
        # D1290: a card statement's continuation page holds two records under `Trans Date  Post Date  Description`,
        # then its totals and the fee and interest summaries, each a label and an amount across the date columns.
        words = [(554, 18, "Page 5 of 6"), (413, 29, "Example Card | Visa ending in 1234"),
                 (388, 40, "Oct 14, 2031 - Nov 13, 2031 | 31 days in Billing Cycle"), (253, 64, "Transactions (Continued)"),
                 (45, 86, "Trans Date"), (105, 86, "Post Date"), (164, 86, "Description"), (561, 86, "Amount"),
                 (164, 99, "$20.00"), (164, 108, "MXN"), (164, 118, "18.500000000 Exchange Rate"), (45, 135, "Nov 11"), (105, 135, "Nov 12"), (164, 135, "EXAMPLE MOBILE EXAMPLE.COM GA"), (566, 135, "$9.25"),
                 (45, 152, "Nov 12"), (105, 152, "Nov 13"), (164, 152, "EXAMPLE FEES 555-555-0100 SC"), (556, 152, "$130.00"),
                 (45, 169, "A CARDHOLDER #1234: Total Transactions"), (549, 169, "$1,139.25"),
                 (45, 199, "Total Transactions for This Period"), (543, 199, "$1,139.25"), (307, 226, "Fees"),
                 (45, 246, "Trans Date"), (105, 246, "Post Date"), (164, 246, "Description"), (561, 246, "Amount"),
                 (45, 266, "Total Fees for This Period"), (562, 266, "$0.00"), (281, 293, "Interest Charged"),
                 (45, 312, "Interest Charge on Purchases"), (566, 312, "$0.00"),
                 (45, 329, "Interest Charge on Cash Advances"), (566, 329, "$0.00"),
                 (45, 346, "Interest Charge on Other Balances"), (566, 346, "$0.00"),
                 (45, 366, "Total Interest for This Period"), (566, 366, "$0.00"), (270, 393, "Totals Year-to-Date"),
                 (45, 412, "Total Fees charged"), (556, 412, "$135.00"), (45, 429, "Total Interest charged"), (566, 429, "$0.00")]
        stream = b"BT /F1 8 Tf " + b" ".join(b"1 0 0 1 %.2f %.2f Tm (%s) Tj" % (x, 792 - yy, t.encode("latin1"))
                                             for x, yy, t in words) + b" ET"
        doc = self.folder/"continued-card.pdf"
        doc.write_bytes(stream_pdf(stream))
        out = json.loads(subprocess.check_output([DRIVER, "--out=resolved", f"--lexicon={self.pack}", doc]))
        rows = []
        def text(n):
            return n.get("text") if "text" in n else " ".join(text(c) for c in n.get("children", []))
        def walk(n):
            if n.get("kind") == "table":
                for g in n.get("children", []):
                    rows.extend([text(c) for c in r.get("children", [])] for r in g.get("children", []))
            else:
                for c in n.get("children", []): walk(c)
        walk(out["document"]["body"])
        self.assertIn(["Nov 11", "Nov 12", "EXAMPLE MOBILE EXAMPLE.COM GA", "$9.25"], rows)
        self.assertIn(["Nov 12", "Nov 13", "EXAMPLE FEES 555-555-0100 SC", "$130.00"], rows)

    def test_a_ledger_description_centred_on_its_date_line_is_whole(self):
        # D1289: a savings statement centres a record's date and amounts on its lines: a description's first line above
        # the dated one, its last under it. The gap inside a record is smaller than the gap between records.
        words = [(59, 60, "Oct 1 - Oct 31, 2031"), (59, 198, "DATE"), (102, 198, "DESCRIPTION"), (342, 198, "CATEGORY"),
                 (422, 198, "AMOUNT"), (524, 198, "BALANCE"), (59, 217, "Oct 1"), (102, 217, "Opening Balance"),
                 (520, 217, "$1,000.00")]
        y, balance = 238, 1000_00
        for d in range(6):
            change = (-1 if d % 2 else 1) * (2500 + 100 * d)
            balance += change
            sign = "-" if change < 0 else "+"
            kind = "Debit" if change < 0 else "Credit"
            money = "%s $%d.%02d" % (sign, abs(change) // 100, abs(change) % 100)
            total = "$%d,%03d.%02d" % (balance // 100000, balance // 100 % 1000, balance % 100)
            if d == 2:
                words += [(102, y - 4, "Preauthorized Deposit from ACME BANK"),
                          (59, y, "Oct %d" % (d + 2)), (355, y, kind), (409, y, money), (518, y, total),
                          (102, y + 4, "XXXXXXXX1234")]
                y += 24
            elif d == 4:
                # The reversal: a line above and one below its own, the gap to the record before it wider.
                words += [(102, y, "Preauthorized Deposit from ACME BANK"),
                          (59, y + 8, "Oct %d" % (d + 2)), (102, y + 8, "XXXXXXXX1234 Reversal"), (355, y + 8, kind),
                          (409, y + 8, money), (518, y + 8, total), (110, y + 16, "Effective: 10/04/2031")]
                y += 36
            else:
                words += [(59, y, "Oct %d" % (d + 2)), (102, y, "Example payee %d" % d), (355, y, kind), (409, y, money),
                          (518, y, total)]
                y += 20
        stream = b"BT /F1 9 Tf " + b" ".join(b"1 0 0 1 %.2f %.2f Tm (%s) Tj" % (x, 792 - yy, t.encode("latin1"))
                                             for x, yy, t in words) + b" ET"
        doc = self.folder/"centred-ledger.pdf"
        doc.write_bytes(stream_pdf(stream))
        out = json.loads(subprocess.check_output([DRIVER, "--out=resolved", f"--lexicon={self.pack}", doc]))
        records = []
        def walk(n):
            records.extend(n.get("metadata", []))
            for c in n.get("children", []): walk(c)
        walk(out["document"]["body"])
        descriptions = [m["value"] for m in records if m.get("kind") == "cell" and m.get("key") == "description"]
        self.assertIn("Preauthorized Deposit from ACME BANK XXXXXXXX1234", descriptions)
        self.assertNotIn("XXXXXXXX1234", descriptions)
        self.assertIn("Preauthorized Deposit from ACME BANK XXXXXXXX1234 Reversal Effective: 10/04/2031",
                      descriptions)
        self.assertIn("Example payee 3", descriptions)
        self.assertIn("Example payee 5", descriptions)

    def test_lines_between_two_rules_are_one_row(self):
        # D1274: a card statement ruled under every transaction prints a foreign charge's amount, currency and
        # rate under its description, between the same two rules. They are lines of the description cell.
        doc = self.ruled_statement("ruled.pdf")
        model = json.loads(subprocess.check_output([DRIVER, "--out=json", doc]))
        tables, rows = [], []
        def walk(n, into):
            if n.get("kind") == "table": tables.append(n); into = True
            if into and n.get("kind") == "row": rows.append(n)
            for c in n.get("children", []): walk(c, into)
        walk(model["body"], False)
        self.assertEqual(len(tables), 1)
        self.assertEqual(len(rows), 11)
        self.assertEqual(json.dumps(tables[0]).count("Exchange Rate"), 4)

    def test_a_card_statement_table_is_its_transactions(self):
        # D1275: dates without a year, a description and one amount column, and no running balance. Unsigned
        # amounts are spent and the payment is marked: the amount column's default sign is -1.
        doc = self.ruled_statement("card.pdf", [(45.12, 70, "Previous Balance"), (300, 70, "$1,000.00"),
                                                (45.12, 84, "New Balance"), (300, 84, "$1,066.49"),
                                                (45.12, 98, "Payment Due Date"), (300, 98, "Jan 12, 2027")], payment=True)
        out = json.loads(subprocess.check_output([DRIVER, "--out=resolved", f"--lexicon={self.pack}", doc]))
        self.assertIn("transactions", [f["key"] for f in out["index"]["facets"]])
        records = []
        def walk(n):
            records.extend(n.get("metadata", []))
            for c in n.get("children", []): walk(c)
        walk(out["document"]["body"])
        cells = [m for m in records if m.get("kind") == "cell"]
        self.assertEqual(sum(m["key"] == "amount" for m in cells), 10)
        self.assertEqual({m["monthDay"] for m in cells if m["key"] == "date"} >= {"11-03", "11-12"}, True)
        # D1276: the year comes from the due date; a November row on a January statement is the year before.
        self.assertIn("2026-11-03", {m.get("iso") for m in cells if m["key"] == "date"})
        # D1279: a foreign charge's amount, currency and rate are their own cells, not part of the description.
        self.assertEqual({m.get("value") for m in cells if m["key"] == "original_currency"}, {"MXN"})
        self.assertEqual(sum(m["key"] == "exchange_rate" for m in cells), 4)
        self.assertFalse([m for m in cells if m["key"] == "description" and "MXN" in m["value"]])
        # D1281: a currency seen only in the conversion lines is not the document's.
        self.assertFalse([r for r in out["index"]["context"]["rows"]
                          if r.get("currency") == "MXN" and r.get("currencySource") == "document"])
        amount, = [m for m in records if m.get("kind") == "column" and m.get("key") == "amount"]
        self.assertEqual((amount["defaultSign"], amount["check"]), (-1, "card_convention"))

    def test_grouped_amount_spans_and_attached_tax_rate(self):
        row, = self.interpret(["Closing Balance 2 363,55"])["rows"]
        self.assertEqual((row["role"], row["amount"]), ("closing_balance", "2363.55"))
        self.assertEqual(row["valueEnd"] - row["valueWord"], 2)
        for text in ["Total 2    363,55", "Total 2 363", "Total 2 12.99"]:
            with self.subTest(text=text):
                row, = self.interpret([text])["rows"]
                self.assertEqual(row["valueEnd"] - row["valueWord"], 1)
        row, = self.interpret(["Tax(7%) 1.27"])["rows"]
        self.assertEqual((row["role"], row["label"], row["amount"]), ("tax", "Tax(7%)", "1.27"))
        self.assertFalse(self.interpret(["Total(7%) 1.27"])["rows"])

    def test_payable_and_tax_rates(self):
        for lines, amount in [(["ALV 25,5 % 25,50"], "25,50"), (["MVA 25 % 120,00"], "120,00")]:
            result = self.interpret(lines)
            self.assertEqual([(r["role"], r["value"]) for r in result["rows"]], [("tax", amount)])
            self.assertIn("%", result["rows"][0]["label"])
        self.assertFalse(self.interpret(["Tax 25 %"])["rows"])
        result = self.interpret(["Total 30.24", "Amount Due 30.25", "Cash 40.00", "Change 9.75"])
        best = max(result["rows"], key=lambda r: r["score"])
        self.assertEqual((best["role"], best["value"], best["check"]), ("amount_due", "30.25", "cash-change"))
        result = self.interpret(["Total 30.24", "Amount Due 30.25", "Cash 40.00", "Change 9.76"])
        self.assertEqual(max(result["rows"], key=lambda r: r["score"])["value"], "30.24")

    def test_fallback_preserves_fields_and_paragraphs(self):
        lines = ["Invoice", "Please keep the signed copy for your records.",
                 "Project owner: Jane Doe", "Ticket 562", "Total: pending", "Tax 7.00"]
        plain = self.interpret(lines, mode="semantic", packs=[])
        enriched = self.interpret(lines, guess="en-US", mode="semantic")
        self.assertEqual(plain["model"], enriched["model"])
        self.assertIn("signed copy", json.dumps(enriched["model"]))
        fields = plain["interpretation"]["fields"]
        self.assertEqual(fields, enriched["interpretation"]["fields"])
        pairs = {(f["label"], f["value"]) for f in fields}
        self.assertIn(("Project owner:", "Jane Doe"), pairs)
        self.assertIn(("Ticket", "562"), pairs)
        self.assertIn(("Total:", "pending"), pairs)
        self.assertEqual([r["role"] for r in enriched["interpretation"]["rows"]], ["tax"])
        self.assertFalse(plain["interpretation"]["rows"])

    def test_saturated_dictionary_keeps_unknown_and_unrelated_fields(self):
        pack = self.folder/"saturated.lex"
        pack.write_text("".join(f"010{chr(97+i//26)}{chr(97+i%26)}--\tSum\n" for i in range(257))
                        + "030en--\tTax\n")
        result = self.interpret(["Sum 12.00", "Tax 2.00"], packs=[pack])
        self.assertTrue(result["limited"])
        self.assertEqual([r["role"] for r in result["rows"]], ["tax"])
        self.assertEqual([f["value"] for f in result["fields"]], ["12.00", "2.00"])

    def test_wrong_genre_does_not_hide_columns(self):
        # A misleading receipt label in an application shard votes for receipt.
        # Three aligned statement headings supply independent local evidence.
        pack = self.folder/"mixed.lex"
        pack.write_text("041en--\tOpening balance\n122en--\tBalance\n"
                        "132en--\tCredit\n142en--\tDebit\n")
        path = ROOT/"test/corpus/synth/pdf/bank-statement.pdf"
        data = subprocess.check_output([DRIVER, "--out=annotations", f"--lexicon={pack}", path])
        result = json.loads(data)
        self.assertEqual(result["family"], "financial")
        self.assertIsNone(result["genre"])
        self.assertEqual(result["rows"][0]["role"], "cash")
        self.assertEqual(sum(r["role"] == "balance" for r in result["rows"]), 110)

    def test_resolved(self):
        folder = ROOT/"test/corpus/synth/pdf"

        def resolve(doc, mode="resolved"):
            data = subprocess.check_output([DRIVER, f"--out={mode}", f"--lexicon={self.pack}", doc])
            return data.decode() if mode.endswith("html") else json.loads(data)

        def records(result):
            nodes = {}
            def walk(node):
                nodes[node["id"]] = node
                for child in node.get("children", []):
                    walk(child)
            walk(result["document"]["body"])
            for j, f in enumerate(result["index"]["facets"]):
                owner = nodes[f["node"]]
                self.assertEqual(owner["metadata"][f["metadata"]]["key"], f["key"])
                self.assertLess(f.get("parent", -1), j)
                yield f, owner

        receipt = folder/"receipt-europe.pdf"
        table, = [n for f, n in records(resolve(receipt)) if f["key"] == "line_items"]
        self.assertEqual({m["key"]: m["physicalColumn"] for m in table["metadata"]
                          if m["kind"] == "column"},
                         dict(description=0, quantity=1, unit_price=2, line_total=3))
        mono, = [n for f, n in records(resolve(folder/"receipt-mono.pdf")) if f["key"] == "line_items"]
        self.assertEqual(mono["columns"], 4)
        first, second = mono["children"][0]["children"][:2]
        self.assertEqual([n["text"] for n in first["children"]], ["Bread", "1 x", "3.00", "3.00"])
        self.assertEqual([n["text"] for n in second["children"]], ["Soup", "2 ×", "4.00", "8.00"])
        html = resolve(receipt, "resolved-html")
        self.assertIn(">2 ×</td>", html)
        self.assertIn('colspan="3"', html)
        bad = self.folder/"bad.pdf"
        bad.write_bytes(receipt.read_bytes().replace(b"(8.00)", b"(9.00)"))
        self.assertEqual(resolve(bad)["document"]["body"]["children"][1]["columns"], 2)
        self.assertIn("9.00", resolve(bad, "resolved-html"))

        facets = list(records(resolve(folder/"bank-statement.pdf")))
        accounts = [j for j, (f, n) in enumerate(facets) if f["key"] == "account" and n["id"] > 0]
        self.assertEqual(len(accounts), 1)
        tables = [f for f, n in facets if f["key"] == "transactions" and n["kind"] == "table"]
        self.assertGreater(len(tables), 1)
        self.assertTrue(all(f["parent"] == accounts[0] for f in tables))

    def test_short_keys_require_ocr_evidence_and_consistent_language(self):
        # Deliberately use a plausible suffix even on negative examples, so a
        # value-shape filter alone cannot pass these tests.
        english = ["SSN: 000-00-0000", "Last name: Example"]
        def ids(label, guess=None, context=()):
            result = self.interpret([*context, label+": TEST000000HXXZZZ00"], guess)
            return [(r["fieldKey"], r["edits"]) for r in result["rows"] if r["label"].startswith(label)]
        for label in ("CORP", "CURPX", "CXRP"):
            self.assertEqual(ids(label, "es-MX"), [])
        self.assertEqual(ids("CVRP", "es-MX"), [("curp", 1)])
        self.assertEqual(ids("CVRP", "es-MX", english), [])
        self.assertEqual(ids("CURP", "en-US", english), [("curp", 0)])
        self.assertEqual(ids("1BAN", "fi-FI"), [("account_number", 1)])
        self.assertEqual(ids("IBON"), [])
        self.assertEqual(ids("M1CR", "en-IN"), [("micr_code", 1)])
        self.assertEqual(ids("IBANX"), [])
        # The same policy covers a consumer shard. A real alternate spelling
        # can always be registered as an exact key.
        shard = self.folder/"custom.lex"
        shard.write_text("150en--\tAIBN\n")
        for label, expected in (("A1BN", 1), ("AUBN", 0)):
            self.assertEqual(len(self.interpret([label+": AB1234"], packs=[shard])["rows"]), expected)

    def test_context_checks_before_field_selection(self):
        rows = self.interpret(["Interest Cafe 313.02", "Apr May", "CORP 200.00",
                               "Interest Rate: 3.40%", "CURP: TEST000000HXXZZZ00"])["rows"]
        self.assertEqual([r["value"] for r in rows if r["fieldKey"] == "curp"], ["TEST000000HXXZZZ00"])
        self.assertEqual([r.get("percent") for r in rows if r["fieldKey"] == "interest_rate"], ["3.40"])

    def test_definition_and_repeated_page_bindings(self):
        def resolve(name):
            doc = ROOT/"test/corpus/synth/pdf"/(name+".pdf")
            return json.loads(subprocess.check_output([DRIVER, "--out=resolved", f"--lexicon={self.pack}", doc]))

        payment = resolve("deflist-payment")
        section = payment["document"]["body"]["children"][0]
        terms = next(n["children"] for n in section["children"] if n["kind"] == "deflist")
        definitions = {n["id"] for n in terms if n["kind"] == "definition"}
        self.assertEqual({f["node"] for f in payment["index"]["facets"]}, definitions)
        receipt = resolve("receipt-long")
        doc = receipt["document"]
        tables = [n for n in doc["body"]["children"] if n["kind"] == "table"]
        self.assertEqual([len(t["children"][0]["children"]) for t in tables], [18, 18, 18])
        self.assertEqual([t["at"][0][0] for t in tables], [1, 2, 3])
        self.assertTrue(all(t["columns"] == 4 for t in tables))
        subtotal = next(n for n in doc["body"]["children"] if n.get("text") == "Subtotal 107.00")
        label, amount = subtotal["inlines"]
        self.assertEqual((label["text"].strip(), amount["text"]), ("Subtotal", "107.00"))
        self.assertEqual([n["at"][0][0] for n in (label, amount)], [3, 3])
        self.assertLess(label["at"][0][3], amount["at"][0][1])
        facets = receipt["index"]["facets"]
        self.assertEqual([f["node"] for f in facets if f["key"] == "line_items"], [t["id"] for t in tables])
        headers = {n["id"]: n for n in doc["furniture"]}
        org = [f for f in facets if f["key"] == "organization"]
        self.assertEqual(len(org), 3)
        for f in org:
            self.assertEqual(headers[f["node"]]["metadata"][f["metadata"]]["value"], "Market Kitchen")

    def test_multipart_value_and_generic_table(self):
        def resolve(name):
            doc = ROOT/"test/corpus/synth/pdf"/(name+".pdf")
            result = json.loads(subprocess.check_output([DRIVER, "--out=resolved", f"--lexicon={self.pack}", doc]))
            nodes = {}
            def walk(n):
                nodes[n["id"]] = n
                for child in n.get("children", []):
                    walk(child)
            walk(result["document"]["body"])
            return nodes, result["index"]["facets"]

        nodes, facets = resolve("invoice")
        address, = [f for f in facets if f["key"] == "address"]
        owner = address["node"]
        field = nodes[owner]["metadata"][address["metadata"]]
        self.assertEqual(field["binding"], "multipart")
        start = field["valueWord"]
        lines = []
        for _ in range(3):
            lines.append(nodes[owner]["text"])
            part, = [m for m in nodes[owner]["metadata"] if m["kind"] == "value_part"]
            self.assertEqual(part["fieldId"], field["fieldId"])
            self.assertEqual(part["sensitivity"], field["sensitivity"])
            self.assertEqual(part["valueWord"], start)
            start = part["valueEnd"]
            owner = part.get("nextNode")
        self.assertIsNone(owner)
        self.assertEqual(start, field["valueEnd"])
        self.assertEqual(" ".join(lines), field["value"])

        nodes, facets = resolve("table-multipage-thead")
        self.assertFalse(any(f["key"] in ("service_charge", "line_items") for f in facets))
        table, = [nodes[f["node"]] for f in facets if f["key"] == "table"]
        cols = [m for m in table["metadata"] if m["kind"] == "column"]
        self.assertEqual([m["physicalColumn"] for m in cols], list(range(5)))
        self.assertEqual([nodes[m["headerNode"]]["text"] for m in cols],
                         ["Ref", "Item", "Category", "Qty", "Amount"])

    def test_table_geometry(self):
        def render(name, *args):
            path = ROOT/"test/corpus/synth/pdf"/(name + ".pdf")
            return subprocess.check_output([DRIVER, *args, path], text=True)
        options = ["--out=html", "--html=geometry"]
        solid = render("table-simple-ruled", *options)
        self.assertEqual(solid.count('data-emon-border-top="0.75pt solid rgb(0,0,0)"'), 35)
        self.assertEqual(render("table-simple-ruled", "--out=json").count('"borderTop"'), 35)
        self.assertIn('pt dashed', render("table-dashed", *options))
        self.assertNotIn("data-emon-border-", render("table-whitespace", *options))
        self.assertNotIn("data-emon-border-", render("table-simple-ruled", "--out=html"))
        self.assertIn("data-emon-col-box=", render("columns-two", *options))

    def test_section_ownership(self):
        doc = self.interpret(["Receipt", "Tea 2.00", "Subtotal 2.00", "Soup 4.00",
                              "Subtotal 4.00", "Total 6.00"], "en-US")
        self.assertNotIn("lineItems", doc)
        tables = [t for section in doc["sections"] for t in section["tables"]]
        self.assertEqual([t["annotations"]["role"] for t in tables], ["line_items"] * 2)
        self.assertEqual([t["rows"][0]["cells"][0]["value"] for t in tables], ["Tea", "Soup"])
        for table in tables:
            self.assertEqual(len(table["rows"]), 1)
            column = next(c for c in table["columns"] if c["key"] == "line_total")
            self.assertEqual(column["annotations"]["currency"], "USD")
            self.assertNotIn("defaultSign", column["annotations"])

    def test_stacked_amount(self):
        result = self.interpret(["Minimum payment due", "45.00"])
        self.assertEqual([(r["role"], r["value"]) for r in result["rows"]], [("minimum_due", "45.00")])
        result = self.interpret(["Minimum payment due", "Account", "45.00"])
        self.assertFalse(any(r["role"] == "minimum_due" for r in result["rows"]))

    def test_captioned_summary(self):
        def extract(*parts):
            stream = " ".join(f"BT /F1 {h} Tf {x+40} {650-y-h} Td ({txt}) Tj ET"
                              for x, y, h, txt in parts).encode()
            path = self.folder/"summary.pdf"
            path.write_bytes(stream_pdf(stream))
            result = json.loads(subprocess.check_output(
                [DRIVER, "--out=annotations", f"--lexicon={self.pack}", path]))
            return {r["role"]: r["value"] for r in result["rows"] if r["selected"]}

        label = (0, 19, 10, "Minimum payment due")
        self.assertEqual(extract((0, 0, 16, "$72.00"), label), {"minimum_due": "$72.00"})
        self.assertEqual(extract((0, 0, 16, "72.00"), label), {})
        self.assertEqual(extract((0, 0, 12, "$72.00"), (51, 0, 12, label[-1])), {"minimum_due": "$72.00"})
        self.assertEqual(extract((0, 0, 12, "$45.00"), (60, 0, 12, "Total"),
                                 (108, 0, 12, "$55.00")), {"total": "$55.00"})
        self.assertEqual(extract((0, 0, 16, "$72.00"), (0, 22, 10, label[-1]),
                                 (0, 33, 16, "$31.00")), {"minimum_due": "$31.00"})
        self.assertEqual(extract((0, 0, 12, label[-1]), (0, 18, 12, "$45.00"),
                                 (55, 18, 12, "$78.00")), {})
        self.assertEqual(extract((0, 0, 10, "Subtotal"), (140, 0, 10, "Tax"),
                                 (250, 0, 10, "Amount due"), (0, 22, 12, "$72.00"),
                                 (140, 22, 12, "$3.00"), (250, 22, 12, "$75.00")),
                         {"subtotal": "$72.00", "tax": "$3.00", "amount_due": "$75.00"})

        resolved = json.loads(subprocess.check_output(
            [DRIVER, "--out=resolved", f"--lexicon={self.pack}", self.folder/"summary.pdf"]))
        nodes = {node["id"]: node for node in resolved["document"]["body"]["children"]}
        tax, = [f for f in resolved["index"]["facets"] if f["key"] == "tax"]
        source = nodes[tax["node"]]
        metadata = source["metadata"][tax["metadata"]]
        self.assertEqual(source["text"], "$3.00")
        self.assertEqual(nodes[metadata["labelNode"]]["text"], "Tax")
        self.assertEqual(metadata["amount"], "3.00")

    def test_printed_fields_require_repeated_empty_rules(self):
        def extract(labels, filled=(), rule_start=104, segmented=False):
            rows = []
            for i, label in enumerate(labels):
                y = 700 - 45*i
                rows.append(f"BT /F1 12 Tf 40 {y} Td ({label}) Tj ET")
                rows.append(f"0.6 w {rule_start} {y-1} m 340 {y-1} l S")
                if segmented:
                    rows.append(f"0.6 w 40 {y-1} m {rule_start} {y-1} l S")
                if i in filled:
                    rows.append(f"BT /F1 12 Tf 130 {y} Td (Seattle) Tj ET")
            path = self.folder/"printed.pdf"
            path.write_bytes(stream_pdf("\n".join(rows).encode()))
            body = json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))["body"]
            if filled:
                self.assertIn("Seattle", json.dumps(body))

            def fields(node):
                if node["kind"] == "field":
                    yield node
                for child in node.get("children", []) + node.get("inlines", []):
                    yield from fields(child)
            return list(fields(body))

        labels = ["Full name:", "Phone:", "Office:", "City:"]
        blanks = extract(labels, filled=(2,))
        self.assertEqual([f["name"] for f in blanks], ["Full name", "Phone", "City"])
        for field in blanks:
            self.assertEqual(field["src"], ["infer"])
            self.assertEqual(field["type"], "text")
            self.assertNotIn("value", field)
            page, left, top, right, bottom = field["at"][0]
            self.assertEqual((page, left, right), (1, 104, 340))
            self.assertLess(top, bottom)
        html = subprocess.check_output(
            [DRIVER, "--ocr=0", "--out=html", self.folder/"printed.pdf"], text=True)
        self.assertEqual(html.count("border-bottom:1px solid;width:236pt"), 3)
        self.assertNotIn("<input", html)
        self.assertEqual([f["name"] for f in extract(["Name :", "Phone :"])],
                         ["Name", "Phone"])
        self.assertFalse(extract(labels[:1]))
        self.assertFalse(extract(labels[:2], filled=(1,)))
        self.assertFalse(extract(labels, rule_start=200))
        self.assertFalse(extract(labels, segmented=True))
        self.assertFalse(extract(["Notes", "Instructions"]))

    def test_outlined_sidebar_needs_a_closed_frame(self):
        def convert(frame, labels=None):
            lines = [frame]
            for i in range(10):
                lines.append(f"BT /F1 11 Tf 40 {742-17*i} Td "
                             "(The article discusses the history of the modern city.) Tj ET")
            labels = labels or ["Key points", "Early sources are scarce.",
                                "Later accounts disagree.", "The debate continues."]
            for i, txt in enumerate(labels):
                lines.append(f"BT /F1 11 Tf 375 {695-18*i} Td ({txt}) Tj ET")
            path = self.folder/"box.pdf"
            path.write_bytes(stream_pdf("\n".join(lines).encode()))
            return json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))

        frame = "1 w 360 600 200 120 re S"
        doc = convert(frame)
        self.assertEqual([c["role"] for c in doc["pages"][0]["layout"]], ["body", "sidebar"])
        body, aside = doc["body"]["children"]
        self.assertEqual(aside["kind"], "note")
        self.assertNotIn("Key points", body["text"])
        self.assertIn("Key points", json.dumps(aside))
        for edges in ["", "360 600 m 360 720 l 560 720 l 560 600 l S",
                      frame + " 360 660 m 560 660 l S"]:
            self.assertNotIn("sidebar", [c["role"] for c in convert(edges)["pages"][0]["layout"]])

        # A grid cell can be drawn with four filled strips instead of a stroked frame.
        grid = convert("360 600 200 1 re f 360 720 200 1 re f "
                       "360 600 1 120 re f 560 600 1 120 re f")
        self.assertNotIn("sidebar", [c["role"] for c in grid["pages"][0]["layout"]])
        chart = convert(frame, ["North", "South", "East", "West"])
        self.assertNotIn("sidebar", [c["role"] for c in chart["pages"][0]["layout"]])

    def test_underline_tracks_text_edges(self):
        path = self.folder/"underlined.pdf"
        def convert(end, y):
            lines = (f"BT /F1 12 Tf 40 700 Td (Read this text today.) Tj ET "
                     f"0.6 w 72 {y} m {end} {y} l S")
            path.write_bytes(stream_pdf(lines.encode()))
            return json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))["body"]["children"][0]

        paragraph = convert(112, 698.6)
        self.assertEqual(paragraph["text"], "Read this text today.")
        before, marked, after = paragraph["inlines"]
        self.assertEqual((before["text"], after["text"]), ("Read ", " today."))
        self.assertEqual(marked["style"], ["underline"])
        self.assertEqual(marked["children"][0]["text"], "this text")
        html = subprocess.check_output([DRIVER, "--ocr=0", "--out=html", path])
        self.assertIn(b"Read <u>this text</u> today.", html)

        # A longer rule, a separator and a stroke through the text are different.
        for end, y in [(220, 698.6), (112, 690), (112, 704)]:
            self.assertNotIn("inlines", convert(end, y))

    def test_wrapped_header_under_column_group(self):
        def headers(pitch):
            lines = []
            labels = [["Period", "", "Sales", "", ""],
                      ["", "", "", "Local/", "Two or"],
                      ["", "", "", "Domestic", "more"],
                      ["Year", "Units", "Cost", "sales", "orders"]]
            for i, row in enumerate(labels):
                for j, word in enumerate(row):
                    if word:
                        lines.append(f"BT /F2 10 Tf {40+100*j} {740-pitch*i} Td ({word}) Tj ET")
            for i in range(14):
                for j in range(5):
                    txt = str(2000+i) if not j else f"{j+i},333"
                    lines.append(f"BT /F1 10 Tf {40+100*j} {724-pitch*3-14*i} Td ({txt}) Tj ET")
            path = self.folder/"headers.pdf"
            path.write_bytes(stream_pdf("\n".join(lines).encode(), bold=True))
            table, = json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))["body"]["children"]
            head, body = table["children"]
            self.assertEqual(len(body["children"]), 14)
            return [r["children"] for r in head["children"]]

        group, labels = headers(11)
        self.assertEqual((group[-1]["text"], group[-1]["colspan"]), ("Sales", 3))
        self.assertEqual([c["text"] for c in labels],
                         ["Year", "Units", "Cost", "Local/ Domestic sales", "Two or more orders"])

        # A group can span across its children without covering them vertically.
        group, *tiers = headers(17)
        self.assertEqual(len(tiers), 3)
        self.assertEqual(group[-1]["colspan"], 3)
        self.assertNotIn("rowspan", group[-1])
        self.assertEqual(group[0]["rowspan"], 3)

    def test_separated_heading_before_numeric_rows(self):
        def convert(gap):
            lines = []
            y = 740
            for i in range(14):
                if i in (1, 8):
                    if i == 8:
                        y -= gap - 12
                    title = "Observed" if i == 1 else "Estimated"
                    lines.append(f"BT /F2 10 Tf 45 {y} Td ({title}) Tj ET")
                else:
                    for col, label in enumerate(["Year", "Total", "East", "West", "North"]):
                        txt = label if not i else str(2000+i) if not col else f"{i+col},420"
                        lines.append(f"BT /F1 10 Tf {45+100*col} {y} Td ({txt}) Tj ET")
                y -= 12
            path = self.folder/"series.pdf"
            path.write_bytes(stream_pdf("\n".join(lines).encode(), bold=True))
            table, = json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))["body"]["children"]
            return [r["children"] for g in table["children"] for r in g["children"]]

        rows = convert(22)
        self.assertEqual(len(rows), 14)
        heading, = rows[8]
        self.assertEqual((heading["text"], heading["colspan"]), ("Estimated", 5))
        self.assertEqual([c["text"] for c in rows[9]], ["2009", "10,420", "11,420", "12,420", "13,420"])

        # Tight spacing still allows a two-line label.
        self.assertIn("Estimated 2009", [row[0]["text"] for row in convert(12)])

    def test_numbered_steps_before_prose_do_not_form_a_table(self):
        lines = ["1 w 40 700 m 520 700 l S 40 530 m 520 530 l S"]
        steps = ["Print an invoice for each client", "Select the required paper size in the application.",
                 "Check your printer settings and choose a printer."]
        for i, txt in enumerate(steps):
            y = 680-20*i
            lines.append(f"BT /F1 11 Tf 45 {y} Td ({i+1}.) Tj ET BT /F1 11 Tf 75 {y} Td ({txt}) Tj ET")
        for i, txt in enumerate(["You may also choose to print this information using the default document settings.",
                                 "The following instructions apply to every supported printer in the office building.",
                                 "Please read the first part of each section for more information before printing."]):
            lines.append(f"BT /F1 11 Tf 45 {580-17*i} Td ({txt}) Tj ET")
        path = self.folder/"steps.pdf"
        path.write_bytes(stream_pdf("\n".join(lines).encode()))
        body = json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))["body"]
        self.assertNotIn('"kind": "table"', json.dumps(body))
        for step in steps:
            self.assertIn(step, json.dumps(body))

    def test_single_numeric_row_below_ruled_labels(self):
        path = self.folder / "summary.pdf"
        for values, expected in [(("12.50", "13.50", "14.50", "15.50"), True),
                                 (("One", "Two", "Three", "Four"), False),
                                 (("2022", "2023", "2024", "2025"), False)]:
            lines = [f"1 w 40 {y} m 460 {y} l S" for y in (700, 675, 650)]
            for n, row in enumerate([("Red", "Blue", "Green", "Black"), values]):
                for col, text in enumerate(row):
                    lines.append(f"BT /F1 11 Tf {65+100*col} {684-24*n} Td ({text}) Tj ET")
            path.write_bytes(stream_pdf("\n".join(lines).encode()))
            html = subprocess.check_output([DRIVER, "--ocr=0", "--out=html", path]).decode()
            self.assertEqual("<table" in html, expected)
            if expected:
                self.assertEqual(html.count("<tr>"), 2)
            for value in values:
                self.assertEqual(html.count(value), 1)

    def test_partial_rules_do_not_cut_payment_lines(self):
        months = ("March", "April", "May", "June", "July")
        for edge in (160, 250, 280):
            lines = [f"1 w 40 {y} m {edge} {y} l S" for y in (700, 580)]
            for n, month in enumerate(months):
                y = 684 - 20 * n
                lines.append(f"BT /F1 11 Tf 50 {y} Td ({chr(65+n)}.) Tj ET")
                lines.append(f"BT /F1 11 Tf 90 {y} Td (Payment of five thousand dollars is due before {month} 1, 2026.) Tj ET")
            path = self.folder / "payment.pdf"
            path.write_bytes(stream_pdf("\n".join(lines).encode()))
            html = subprocess.check_output([DRIVER, "--ocr=0", "--out=html", path]).decode()
            self.assertNotIn("<table", html)
            self.assertEqual(html.count("Payment of five thousand dollars"), len(months))
            for month in months:
                self.assertEqual(html.count(f"{month} 1, 2026"), 1)

    def test_partial_table_ends_before_detached_prose(self):
        prose = ["Sales increased in all regions during the second quarter and the summer months.",
                 "The figures shown above include all purchases made in stores and online."]

        def convert(gap, rules=(700, 675, 530)):
            lines = [f"1 w 40 {y} m 520 {y} l S" for y in rules]
            rows = [("Product", "Units", "Cost"), ("Pears", "6", "1.50"), ("Apples", "5", "2.50"),
                    ("Carrots", "3", "1.20"), ("Berries", "4", "3.50")]
            for n, row in enumerate(rows):
                for col, txt in enumerate(row):
                    lines.append(f"BT /F1 11 Tf {45+170*col} {684-20*n} Td ({txt}) Tj ET")
            for n, txt in enumerate(prose):
                lines.append(f"BT /F1 11 Tf 45 {604-gap-17*n} Td ({txt}) Tj ET")
            path = self.folder/"partial.pdf"
            path.write_bytes(stream_pdf("\n".join(lines).encode()))
            return json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))["body"]["children"]

        table, *paragraphs = convert(32)
        self.assertEqual((table["profile"], table["columns"]), ("partial", 3))
        self.assertEqual(sum(len(g["children"]) for g in table["children"]), 5)
        self.assertEqual(" ".join(p["text"] for p in paragraphs), " ".join(prose))
        self.assertLessEqual(table["at"][0][4], paragraphs[0]["at"][0][2])

        # Without a break the same text may be part of the table.
        continuous, = convert(20)
        self.assertEqual(sum(len(g["children"]) for g in continuous["children"]), 7)

        # If all aligned rows lie above the top rule, trimming the entire
        # body would leave the header binder with no row to compare against.
        blocks = convert(32, rules=(595, 530))
        self.assertIn(prose[-1], json.dumps(blocks))

    def test_ruled_table_caption_and_note(self):
        def convert(title, tail):
            lines = ["1 w 40 520 480 160 re S"]
            lines += [f"40 {y} m 520 {y} l S" for y in (550, 580, 610, 640)]
            lines += [f"{x} 550 m {x} 640 l S" for x in (200, 360)]
            for y, row in [(660, [title]), (620, ["Product", "Quantity", "Cost"]),
                           (590, ["Apple", "1", "4.00"]), (560, ["Berry", "2", "5.00"]), (530, [tail])]:
                for col, txt in enumerate(row):
                    lines.append(f"BT /F1 11 Tf {50+160*col} {y} Td ({txt}) Tj ET")
            path = self.folder/"grid.pdf"
            path.write_bytes(stream_pdf("\n".join(lines).encode()))
            return json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))["body"]["children"]

        note = "Note: All amounts in this report include taxes and local fees."
        table, paragraph = convert("Exhibit B.4 Costs per household", note)
        caption, *groups = table["children"]
        self.assertEqual((caption["kind"], caption["label"], caption["text"]),
                         ("caption", "Exhibit B.4", "Costs per household"))
        self.assertEqual(sum(len(g["children"]) for g in groups), 3)
        self.assertEqual((paragraph["kind"], paragraph["text"]), ("paragraph", note))
        self.assertLessEqual(caption["at"][0][4], table["at"][0][2])
        self.assertLessEqual(table["at"][0][4], paragraph["at"][0][2])

        # An ordinary merged heading and a data row with a colon stay in the grid.
        original, = convert("Membership options for families", note)
        self.assertEqual(sum(len(g["children"]) for g in original["children"]), 5)
        data = "Policy: All amounts in this report include taxes and local fees."
        titled, = convert("Table 2 Costs per household", data)
        self.assertEqual(titled["children"][-1]["children"][-1]["children"][0]["text"], data)

    def test_orphan_label(self):
        doc = self.interpret(["Minimum payment due"])
        self.assertEqual(doc["labels"][0]["role"], "minimum_due")
        self.assertFalse(doc["rows"])

    def test_watermark_layers(self):
        def layered(name=b"Watermark", bg=True, form=False, front=True):
            content = b"BT /F1 12 Tf 40 680 Td (Invoice 123) Tj ET\nBT /F1 12 Tf 40 620 Td (Total: 42.00) Tj ET\n"
            mark = b"q 1 g 25 610 180 40 re f Q BT /F1 12 Tf 40 655 Td (Account Number: BAD12345) Tj ET\n"
            paint = b"/Fm Do\n" if form else b"/OC /Layer BDC\n"+mark+b"EMC\n"
            stream = content+paint if front else paint+content
            return make_pdf([
                b"<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [6 0 R] /D << /Order [6 0 R] /ON [6 0 R] >> >> >>",
                b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
                b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << /Font << /F1 4 0 R >> "
                b"/Properties << /Layer 6 0 R >> /XObject << /Fm 7 0 R >> >> /Contents 5 0 R >>",
                b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
                b"<< /Length %d >>\nstream\n"%len(stream)+stream+b"endstream",
                b"<< /Type /OCG /Name ("+name+b") "+(b"/Usage << /PageElement << /Subtype /BG >> >>" if bg else b"")+b" >>",
                b"<< /Type /XObject /Subtype /Form /BBox [0 0 600 800] /OC 6 0 R /Resources << /Font << /F1 4 0 R >> >> "
                b"/Length %d >>\nstream\n"%len(mark)+mark+b"endstream"]).replace(b"%PDF-1.4",b"%PDF-1.7")

        path = self.folder/"layer.pdf"

        def read(mode):
            return json.loads(subprocess.check_output([DRIVER, "--out="+mode, "--ocr=0", f"--lexicon={self.pack}", path]))

        for doc in (layered(), layered(form=True, front=False), layered(b"\xfe\xff"+"WATERMARK".encode("utf-16-be"))):
            path.write_bytes(doc)
            self.assertIn("BAD12345", str(read("reading")))
            result = read("resolved")
            self.assertNotIn("BAD12345", str(result["document"]["body"]))
            self.assertTrue(any(r["reason"] == "watermark" for r in result["document"]["dropped"]))
            self.assertIn("42.00", str(result["document"]["body"]))
            self.assertNotIn("account_number", [f["key"] for f in result["index"]["facets"]])
            self.assertNotIn("BAD12345", str(read("annotations")))
        for doc in (layered(bg=False), layered(name=b"Invoices")):
            path.write_bytes(doc)
            result = read("resolved")
            self.assertIn("BAD12345", str(result["document"]["body"]))
            self.assertIn("account_number", [f["key"] for f in result["index"]["facets"]])

    def test_repeated_diagonal_watermark(self):
        def diagonal():
            stream = b"".join(f"BT /F1 10 Tf 40 {720-i*18} Td (Content line {i}) Tj ET\n".encode() for i in range(24))
            for y in (340, 480):
                stream += f"BT /F1 27 Tf 0.866 0.5 -0.5 0.866 40 {y} Tm (Account Number: BAD12345 for review only) Tj ET\n".encode()
            return make_pdf([b"<< /Type /Catalog /Pages 2 0 R >>",
                             b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
                             b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] "
                             b"/Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>",
                             b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
                             b"<< /Length %d >>\nstream\n"%len(stream)+stream+b"endstream"])

        path = self.folder/"diagonal.pdf"
        path.write_bytes(diagonal())
        result = json.loads(subprocess.check_output([DRIVER, "--out=resolved", f"--lexicon={self.pack}", path]))
        self.assertEqual(str(result["document"]["body"]).count("Content line"), 24)
        self.assertNotIn("BAD12345", str(result["document"]["body"]))
        self.assertEqual([r["reason"] for r in result["document"]["dropped"]], ["watermark"] * 2)
        self.assertNotIn("account_number", [f["key"] for f in result["index"]["facets"]])

    def test_sparse_first_movement_stays_in_body(self):
        rows = [["No.", "Description", "Amount", "Balance"], ["1", "Rejected", "", "150.00"]]
        rows.extend([str(i+2), "Entry", "10.00", f"{160+i*10}.00"] for i in range(7))
        stream = "".join(f"BT /F1 10 Tf {45+j*110} {721-i*20} Td ({text}) Tj ET\n"
                         for i, row in enumerate(rows) for j, text in enumerate(row) if text)
        path = self.folder/"sparse.pdf"
        path.write_bytes(stream_pdf(stream.encode()))
        doc = json.loads(subprocess.check_output([DRIVER, "--ocr=0", path]))
        table, = doc["body"]["children"]
        head, body = table["children"]
        self.assertEqual((head["role"], len(head["children"])), ("head", 1))
        self.assertEqual((body["role"], len(body["children"])), ("body", 8))
        self.assertEqual(body["children"][0]["children"][-1]["text"], "150.00")

    def test_separate_rupee_balance_column(self):
        stream = (b"BT /F1 10 Tf 40 740 Td (Account Number: AA778899) Tj ET\n"
                  b"BT /F1 10 Tf 40 720 Td (Opening Balance) Tj ET\n"
                  b"BT /F1 10 Tf 220 720 Td (Rs. 1,234.50) Tj ET\n"
                  b"BT /F1 10 Tf 40 700 Td (Closing Balance) Tj ET\n"
                  b"BT /F1 10 Tf 220 700 Td (Rs. 1,500.00) Tj ET\n")
        path = self.folder/"balances.pdf"
        path.write_bytes(stream_pdf(stream))
        result = json.loads(subprocess.check_output(
            [DRIVER, "--out=annotations", f"--lexicon={self.pack}", path]))
        self.assertEqual(result["genre"], "statement")
        balances = {r["role"]: r.get("amount") for r in result["rows"] if r["role"].endswith("_balance")}
        self.assertEqual(balances, {"opening_balance": "1234.50", "closing_balance": "1500.00"})

    def test_running_balance_supplies_column_roles(self):
        # No dictionary entries for the invented tokens or the amount headings.
        rows = [["Entry", "Kind", "Change", "Running"],
                ["Tea", "OUT", "10.00", "240.00"], ["Bread", "IN", "20.00", "260.00"],
                ["Soup", "OUT", "1.00", "259.00"], ["Eggs", "OUT", "2.00", "257.00"],
                ["Soda", "IN", "15.00", "272.00"], ["Pie", "IN", "1.00", "273.00"]]
        stream = b"BT /F1 10 Tf 40 740 Td (Account Number: AA778899) Tj ET\n" \
                 b"BT /F1 10 Tf 40 720 Td (Opening Balance: 250.00) Tj ET\n"
        for i, row in enumerate(rows):
            for j, text in enumerate(row):
                stream += f"BT /F1 10 Tf {40+j*100} {675-i*16} Td ({text}) Tj ET\n".encode()
        doc = self.folder/"statement.pdf"

        def resolve(data):
            doc.write_bytes(make_pdf([b"<< /Type /Catalog /Pages 2 0 R >>",
                b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
                b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] "
                b"/Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>",
                b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
                b"<< /Length %d >>\nstream\n" % len(data)+data+b"\nendstream"]))
            return json.loads(subprocess.check_output([DRIVER, "--out=resolved", f"--lexicon={self.pack}", doc]))

        result = resolve(stream)
        self.assertEqual(result["index"]["context"]["genre"], "statement")
        table, = [n for n in result["document"]["body"]["children"] if n["kind"] == "table"]
        meta = {m["key"]: m for m in table["metadata"]}
        self.assertEqual(meta["transactions"]["balanceMatches"], 5)
        self.assertEqual(meta["amount"]["physicalColumn"], 2)
        self.assertEqual(meta["balance"]["physicalColumn"], 3)
        self.assertEqual(meta["direction"]["positiveToken"], "IN")
        self.assertEqual(meta["direction"]["negativeToken"], "OUT")
        noisy = resolve(stream.replace(b"(240.00)", b"(240.00 -)"))
        restored, = [n for n in noisy["document"]["body"]["children"] if n["kind"] == "table"]
        body = next(g for g in restored["children"] if g["role"] == "body")
        balance = next(c for c in body["children"][0]["children"] if c.get("text") == "240.00 -")
        self.assertEqual(balance["metadata"][0]["amount"], "240.00")
        self.assertEqual(balance["metadata"][0]["alternativeAmount"], "-240.00")
        self.assertEqual(balance["metadata"][0]["check"], "running_balance")

        def detached_dash(x, y, movement="3.00"):
            # A ruled table can capture an unrelated mark inside a physical cell.
            extra = "".join(f"BT /F1 10 Tf {40+j*100} 563 Td ({v}) Tj ET\n"
                            for j, v in enumerate(["Apple", "OUT", movement, "1273.00"]))
            extra += f"BT /F1 10 Tf {x} {y} Td (-) Tj ET\n"
            extra += "".join(f"30 {y} m 430 {y} l S\n" for y in range(688, 559, -16))
            extra += "".join(f"{x} 688 m {x} 560 l S\n" for x in range(30, 431, 100))
            result = resolve(stream + extra.encode())
            table, = [n for n in result["document"]["body"]["children"] if n["kind"] == "table"]
            cell = table["children"][-1]["children"][-1]["children"][-1]
            self.assertEqual(cell["text"], "1273.00 -")
            meta = cell["metadata"][0]
            if "dashWord" in meta:
                sources = {s["word"] for s in result["index"]["sources"]}
                self.assertTrue({meta["dashWord"], meta["valueWord"]} <= sources)
            return meta

        corrected = detached_dash(350, 559)
        self.assertEqual(corrected["check"], "off_baseline_dash")
        self.assertEqual(corrected["amount"], "1273.00")
        self.assertEqual(corrected["alternativeAmount"], "-1273.00")
        self.assertEqual(detached_dash(390, 563)["amount"], "-1273.00")
        self.assertEqual(detached_dash(350, 559, "1546.00")["amount"], "-1273.00")

        def last_status(label, amount="", balance="273.00"):
            extra = "".join(f"BT /F1 10 Tf {40+j*100} 563 Td ({v}) Tj ET\n"
                            for j, v in enumerate([label, "OUT", amount, balance]) if v)
            result = resolve(stream + extra.encode())
            table, = [n for n in result["document"]["body"]["children"] if n["kind"] == "table"]
            row = next(g for g in table["children"] if g["role"] == "body")["children"][-1]
            self.assertEqual(row["children"][0]["text"], label)
            if not amount:
                self.assertFalse(row["children"][2].get("text"))
                self.assertFalse(any("amount" in m for m in row["children"][2].get("metadata", [])))
            return next((m for m in row.get("metadata", []) if m["kind"] == "transaction_status"), None)

        failed = last_status("FAILED-ABC")
        self.assertEqual(failed["key"], "failed")
        self.assertEqual(failed["netChange"], "0.00")
        self.assertEqual(failed["valueEnd"], failed["valueWord"] + 1)
        self.assertNotIn("netChange", last_status("FAILED", balance="272.00"))
        self.assertEqual(last_status("FALLIDA")["key"], "failed")
        self.assertIsNone(last_status("FAILED", amount="1.00"))
        self.assertIsNone(last_status("FA1LED"))
        self.assertIsNone(last_status("UNFAILED"))
        self.pack.write_text(compose(["everything"], []) + "862en--\taborted\n")
        self.assertEqual(last_status("ABORTED")["key"], "failed")
        bad = resolve(stream.replace(b"260.00", b"450.00").replace(b"257.00", b"780.00"))
        self.assertNotIn("transactions", {f["key"] for f in bad["index"]["facets"]})
        self.assertIn("table", {f["key"] for f in bad["index"]["facets"]})

    def test_statement_headers(self):
        from decimal import Decimal
        path = ROOT/"test/corpus/synth/pdf/bank-statement.pdf"
        data = subprocess.check_output([DRIVER, "--out=annotations", f"--lexicon={self.pack}", path])
        model = json.loads(data)
        self.assertEqual(model["genre"], "statement")
        rows = [r for r in model["rows"] if r["selected"]]
        accounts = [r for r in rows if r["fieldKey"] == "account_number"]
        self.assertEqual(len(accounts), 1)
        self.assertEqual(accounts[0]["sensitivity"], "sensitive")
        self.assertEqual([s["page"] for s in model["sections"]], [1, 2, 3])
        by_id = {r["fieldId"]: r for r in rows}
        tables = [s["tables"][0] for s in model["sections"]]
        self.assertEqual(sum(len(t["rows"]) for t in tables), 110)
        for table in tables:
            self.assertEqual(table["annotations"]["role"], "transactions")
            cols = {c["key"]: c["annotations"] for c in table["columns"]}
            self.assertEqual(cols["debit"]["defaultSign"], -1)
            self.assertEqual(cols["credit"]["defaultSign"], 1)
            self.assertNotIn("defaultSign", cols["balance"])
            for row in table["rows"]:
                for cell in row["cells"]:
                    self.assertEqual(by_id[cell["fieldId"]]["value"], cell["value"])
        rows = [r for r in rows if r["role"] in ("credit", "debit", "balance", "opening_balance")]
        self.assertEqual(len(rows), 1 + 2*110)
        amount = lambda row: Decimal(row["value"].replace(",", ""))
        balance = amount(rows[0])
        for move, after in zip(rows[1::2], rows[2::2]):
            self.assertIn(move["role"], {"debit", "credit"})
            self.assertEqual(after["role"], "balance")
            balance += amount(move) * (1 if move["role"] == "credit" else -1)
            self.assertEqual(balance, amount(after))

    def test_observations(self):
        lines = ["Total 40 , 000"]
        words = self.interpret(lines, mode="reading", packs=[])["words"]
        self.assertEqual([w["text"] for w in words], lines[0].split())
        result = self.interpret(lines, mode="semantic")
        self.assertEqual(result["model"], self.interpret(lines, mode="reconstructed"))
        row = result["interpretation"]["rows"][0]
        self.assertEqual((row["valueWord"], row["valueEnd"], row["value"]), (1, 4, "40,000"))


if __name__ == "__main__":
    unittest.main()
