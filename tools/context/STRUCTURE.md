# Does interpretation change the reconstructed document?

## Statement feedback audit · D1122

**Zero of 214 statement cases changed the reconstructed body** at
`544fc16c`. After removing node metadata, the complete JSON body was
deep-equal to the pre-interpretation body in every case, including text,
regions, headers, row groups, spans and order. These 1,234 pages came
from the same audit as D1121. The sample is heavily weighted toward two
digital layouts.

| Cases | Documents | Statement genre | Physical grids | Transaction grids |
| --- | ---: | ---: | ---: | ---: |
| Digital Agami | 200 | 200 | 400 | 200 |
| Scanned Agami | 2 | 0 | 9 | 9 |
| Bank benchmark | 5 | 2 | 21 | 3 |
| Fictional Arq | 2 | 0 | 5 | 0 |
| Deck statements | 4 | 2 | 4 | 0 |
| Synthetic bank statement | 1 | 1 | 1 | 3 |

For all 212 digital cases the ordered HTML tags for sections, headings,
paragraphs, tables, row groups, rows and cells (including span and scope
attributes) agreed across `html`, `semantic-html` and `resolved-html`.
Inline markup can still change. The synthetic statement adds parsed
`time` elements. The scan comparison used the DOM only.

Some earlier work influences the initial layout. For example,
[`tb-trim-end`](../../kin/table.kin) retains plausible continuations of
the last row. In [`si-process`](../../kin/semantic.kin), the structural
refinement consumes purchase candidates before `si-ledgers` builds
transaction descriptors. The Rust resolver then recognizes existing
grids and adds ledger metadata. The D1121 improvement lets the arithmetic
look past isolated description rows. It leaves them visible as separate
rows. A recognized ledger can therefore still be a fragmented table.

The Type 2 scan has 188 physical body rows across four grids, 99 rows
with financial cell annotations and 88 isolated interior text rows
(first cell blank, one nonempty cell, final two blank). To check likely
ownership, align complete amount and balance pairs to the digital
reference in order. Normalize text with NFKC, lowercase and keep only
letters and digits. Search each fragment of six or more characters as
a substring of every reference description. **51** fragments uniquely
matched the following transaction, **19** the preceding one and **2**
another transaction. **16** matched multiple descriptions. These are
diagnostic matches on one scan. A blanket upward join would be unsafe.

Next test both neighbors using page geometry, column positions and
transaction boundaries. Require independent evidence before moving
text. Preserve the original fragment and its source when ownership is
ambiguous. Score description ownership and actual HTML rows separately
from arithmetic and metadata coverage.

## D1121 follow-up · December 21, 2026

The baseline below remains frozen at `16ca75d9`. At `544fc16c` the same
935 cases used the same dictionary, driver modes and scoring rules.
Ten receipt outputs and four statement outputs changed. Every previous
intact description and amount pair stayed intact, with 24 additional
pairs across CORD and pinned replays. Selected field values, word
ranges, interpretation context and the multiset of body tokens were
preserved. Six receipts changed reading order.

| Receipt check | D1120 | D1121 |
| --- | ---: | ---: |
| CORD predictions matching printed name and price | 325 | 325 |
| Of those, distinct cells in the same DOM row | 170 | 184 |
| Also isolated amount, expected name and unique row | 150 | 166 |
| Strict CORD main rows (all predictions) | 74 | 78 |
| Pinned replay pairs in distinct cells | 180 | 187 |
| Strict replay main rows | 90 | 91 |

The extra 16 clean pairs consist of 14 recovered paragraph pairs and
two items previously sharing a row. Test 41 now renders the repeated
waters and two following products in a second table. Test 6 gets two
rows with their own prices. Test 70 still has headings and intervening
modifiers. The stricter main-row gains are smaller because a printed
quantity often stays beside its description. Two semantic tables now
span multiple physical grids where rows were formerly outside any grid.
A gratuity caption in a replay exposed a false grouping during development.
The final rule excludes recognized summary captions from paragraph runs.

The Rust resolver now uses Kin's running-balance evidence on unclassified
grids when the dictionary includes balances. It requires at least five
verified transitions with both directions represented, or eight if one
direction is missing. A continuation with only an interior text
cell and at least two trailing blanks can be ignored for scoring. Other
irregular rows interrupt the sequence. Rendering retains all those rows.

| Statement cases | New transaction grids | Complete amount and balance pairs | Direction checks |
| --- | ---: | ---: | ---: |
| Two bank benchmark PDFs | 3 | 36 | 33 checkable balance transitions |
| Agami scanned Type 1 | 5 | 149/161 | 138 |
| Agami scanned Type 2 | 4 | 98/162 | 0 |

All complete scan pairs match in source order against the corresponding
digital JSON references. The amount comparison uses magnitude and the
balance comparison preserves sign. Eight partial rows are excluded.
These are development examples. No direction is inferred from a
missing or ambiguous marker. The scans still lack a document-level
statement genre. Five other Arq and benchmark PDFs remain unclassified.
The digital Agami holdout (180 documents) scored identically before
and after the change.

Run `node tools/context/check-scan-ledgers.mjs "$out"` against the scan
outputs named `livebank_<first 16 SHA-256 hex digits>.resolved.json`.
It checks coverage, order, amounts, balances and any assigned directions.

---

D1120 · December 21, 2026 · Native Rust driver with Kin at `16ca75d9`

**Correct receipt interpretation frequently fails to reach the visible table.**
On 200 CORD receipts, 325 recognized description and price pairs matched
the labels. Only 170 reached distinct cells in the same row. Only 150
also had the expected text with an isolated amount and no other
interpreted item sharing the row. The stricter losses affected 103 of
158 receipts with at least one match. This is a reconstruction problem
even when the semantic answer is already available.

## Coverage and integrity

935 paired runs yielded **735 cases with body text over 2,029 pages**.
Exclude the 200 blank scan controls from all success rates. Case counts
include alternative engines and captures. All 5,878 facet targets resolved
to the expected metadata key, all explicit node references checked
(source, next part, label, header) existed and no checked main cell
contradicted its declared physical column. No pair changed normalized
body text. Pointers can resolve perfectly even when the visual grouping
is wrong. The audit compares node kinds, roles, column counts, spans and
ordered children. It does not score font, borders, geometric fidelity or
arbitrary prose against a human reconstruction.

## What gets fed back

- The Rust driver's `reconstructed` path stops at layout. `resolved` adds
  interpretation and binding. In [Kin](../../kin/semantic.kin), `si-process`
  binds words to nodes. In mode 1, when binding is within limits,
  `si-refine` can regroup repeated plain paragraph pairs or repartition
  simple product grids. A structural change triggers another bind.
  `si-product` expects the description before the price in sibling order.
- [Recovery](../../kin/recovery.kin) can attach a semantic table to the
  document root when its cells have no single grid. The row IDs still
  describe the logical grouping. HTML renders the document tree, so a
  root annotation alone cannot create a visible row.
- The [Rust host](../../host/rust/src/engine.rs) also runs
  `structural_tables` over unclaimed grids. It can annotate an existing
  statement ledger through `si-grid-ledger`. These tables appear in node
  metadata and facets even when `index.context.sections` is empty.
  The audit walks both the body and furniture and checks the section
  records against their cell metadata. It also counts grid-derived ledgers.

Only six pairs changed body structure. All six are synthetic receipt
controls (card, Europe, long, modifiers, mono and proportional).
The long receipt went from no table to three grids with 54 strict rows.
None of the CORD or issue replay cases changed shape. This comparison
measures the **additional** effect of resolution. Both paths share the
earlier layout logic. An unchanged tree can already be correct.

## Difficult receipts

CORD uses Apple Vision with OCR level 4. Each top-level menu annotation
with both name and price can match once. Names ignore case, punctuation
and whitespace after NFKC normalization. Prices compare the digit
sequence and minus sign, ignoring punctuation. This can conflate decimal
and grouping conventions. It tests printed pairs, excluding modifiers,
and does not establish overall precision or full line correctness.
These are reused evaluation splits, with 200 distinct PNG hashes.

| Split | Eligible labels | Matched by interpretation | Distinct cells in one row | Also text and unique row |
| --- | ---: | ---: | ---: | ---: |
| Test | 246 | 155 | 84 | 68 |
| Validation | 220 | 170 | 86 | 82 |
| Total | 466 | 325 | 170 | 150 |

For the last column the normalized name must occur in its node, the
price node must have exactly the expected digits and sign, and only one
semantic main row may claim that physical row. A printed quantity in
the amount cell can fail this test. Of the 155 pairs failing the
distinct-cell check, 107 had content outside cells, 40 had at least
one root-bound value and eight spanned rows. Of the 170 passing it,
14 failed the text check and another six shared their row.

| Case set | Cases with semantic tables / cases | Tables rooted / total | Distinct description and price | Strict main rows | Complete tables |
| --- | ---: | ---: | ---: | ---: | ---: |
| CORD | 197/200 | 142/200 | 224/477 | 74/477 | 20/200 |
| Pinned OCR replays | 105/135 | 113/143 | 180/466 | 90/466 | 14/143 |
| Replay IDs containing split or overlap | 21/24 | 23/33 | 37/87 | 20/87 | 5/33 |

The last row is a subset. Replays include different scans and engines
for the same source. These rows count **all predictions**, including
possible false positives. A strict main row has a distinct physical
cell per predicted value in a single unshared row, with no backward
step relative to preceding co-located rows in that semantic table.
A complete table also needs a common table owner for every main row.
These are demanding structural checks. Quantity and description in
one cell can be a faithful visual reconstruction. On CORD 118 of 199
co-located rows combined at least two values, and 40 of 50 modifiers
lacked a common grid with the first parent value. Only 165 of 640
semantic columns had an explicit physical position. Of 713 selected
field annotations, 83 were unbound. Eleven of 702 labelled fields
had label and value on different physical rows, which merits review
for wrapped labels. Normal paragraphs need no table.

### Cases to use for the next change

1. CORD test 41 has ten matches. Three pairs align, five are adjacent
   price-first paragraphs, one crosses rows and one has an unbound
   amount. Resolved HTML has one six-row table and prints the two
   repeated water prices ahead of their names in separate paragraphs.
   CORD test 70 has five matches and no HTML table. Some item text
   becomes section headings.
2. CORD test 6 merges two items into one physical row with both
   amounts in the same cell. Test 14 does the same with soup and tea.
   Require independent evidence for the cut on both sides. Preserve
   quantities, modifiers and alternative readings.
3. Both lintvoice invoices place the two actual items correctly.
   Interpretation also claims the subtotal in a separate grid as a
   third product and splits a grouped amount into quantity and price.
   Keep these as negative controls against merging grids. The 67 ICDAR
   documents also produced 42 line-item predictions in 16 documents.
   Check document context before letting those predictions rewrite tables.

**First experiment.** In Kin, test repeated aligned paragraph runs,
including price-first order, before relaxing grid splits. Among the
325 matched pairs, 50 across 29 receipts are adjacent sibling paragraphs
on one page with the description to the left and at least half of the
shorter box vertically overlapping. Nineteen are price-first. Only
12 receipts have multiple such matched candidates. These counts give
an opportunity estimate, not a predicted gain. Require consistent
columns and source coverage, stop at summary or section boundaries,
and compare lost and gained pairs individually. Keep original text,
provenance and genuine duplicate items. Check HTML as well as JSON.

## Statements

All 200 digital Agami PDFs had a transaction grid. All 32,349
annotated rows aligned strictly and their count equals the body row
count of those grids. The grid itself supplied the annotations.
This measures internal agreement and says little about transaction
accuracy, omitted source lines or generalization to another template.

| Agami layout | Digital ledger rows | Grids after OCR on matching scan | Transaction grids after OCR |
| --- | ---: | ---: | ---: |
| Type 1 | 161 | 5 | 0 |
| Type 2 | 162 | 4 | 0 |

The scanned examples use the first SHA-256 in each scanned directory
and the digital counterpart with the same basename. Both scans have
six pages and neither received a statement genre. These are two
diagnostic examples. OCR on the other 198 scans remains unmeasured.
The fictional Arq pair and five bank benchmark PDFs had 26 physical
tables and zero transaction roles. Several carry explicit date and
amount or debit, credit and balance headers. Evaluate header-based
ledger candidates separately from running-balance validation. Check
the statement genre gate and split grids first. The current grid
check expects rectangular rows and compares balance movements.

## Repeating the audit

Use the Rust driver built by `kin/scripts/emon-rs-build` and the
`everything` lexicon. Write one pair per case to a private directory.
For example, from the repository root with a populated corpus:

```sh
out=$(mktemp -d)
driver=.cache/emon-rs/target/release/emon-rs
python3 tools/compose_lexicon.py --pack everything -o "$out/all.lex"
for mode in reconstructed resolved; do
  "$driver" --ocr=0 --out="$mode" --lexicon="$out/all.lex" \
    test/corpus/synth/pdf/receipt-long.pdf > "$out/long.$mode.json"
done
node tools/context/structure-audit.mjs "$out" corpus/financial/cord-v2
node --test tools/context/structure-audit.test.mjs
```

The script emits one JSON line per pair with counts and the case ID.
It fails on missing baselines or mismatched section and cell records.
Use non-sensitive IDs. Keep source files and driver output private.

- For CORD use `EMON_RS_VISION=1` at build time, the
  `.cache/emon-rs-vision` driver and `--ocr-engine=apple-vision --ocr=4`.
  Use IDs `cordtest_0` through `cordtest_99` and likewise
  `cordvalidation_0` through `cordvalidation_99` to activate label
  matching. Vision ran independently for each mode, so a difference
  could also reflect OCR variation.
- For pinned replays use `test/corpus/issue-replays.json` flags,
  inputs and transcript handling from `tools/ocr/issue_replays.py`,
  including PP-OCR policy aliases. Skip the single archive-only case.
- For PDFs take unique file hashes within each set, excluding Apple
  sidecars. Use level 0 for 107 synthetic PDFs (110 paths), 15 deck
  financial samples, two lintvoice invoices, 67 ICDAR 2013 PDFs, seven
  Arq and bank benchmark PDFs, and 400 Agami PDFs. The 200 scanned
  Agami level-0 outputs contain no text and are excluded from scored
  cases. Add the two live scans above at level 4.
