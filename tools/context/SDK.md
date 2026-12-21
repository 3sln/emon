# Evidence for the layered SDK

The [public API examples](../../docs/interpretation.md) use a deterministic dictionary.
The earlier [source split](HELDOUT.md), [context experiments](VECTORS.md) and
[lookup experiments](SPEED.md) explain why. None of the learned weights or
automatically mined entries are bundled. The current pack is manually authored.
The ranker uses a sparse set of context features and edit distance. It cannot
generalize to an unrelated synonym without a dictionary entry.

## Receipt fields and line items

These are paired replays of cached native OCR observations. The runner reconstructs
and interprets words without the full Model prior. This measures extraction on
fixed observations. It does not measure the camera pipeline. No reference boxes,
values or filenames enter interpretation.

We froze the first comparison at `2936a5b7` on
141 distinct SROIE train images after the test and reserve exclusions in
`native_receipts.py`. This exhausts the local pool. Neither merchant
disjointness nor OCR provider training data is known. Later experiments used
the other 508 SROIE receipts and both CORD splits for development. The table
compares `08c254e2` with `ef3be300` on the reserved 141. The earlier aggregate
results had already been seen. Treat this as a regression check.

| SROIE holdout | Vision before → after | PP-OCR before → after |
| --- | ---: | ---: |
| Strict total, 131 usable | 101 → 107 | 101 → 104 |
| Strict wrong / skipped | 17 / 13 → 11 / 13 | 17 / 13 → 14 / 13 |
| Normalized total, 140 usable | 111 → 116 | 110 → 113 |
| Merchant, 141 | 86 → 86 | 95 → 95 |
| Address, 141 | 66 → 68 | 61 → 64 |
| Date, 141 | 115 → 120 | 110 → 114 |
| All four including normalized total, 141 | 42 → 44 | 39 → 40 |

The strict scorer requires a two-decimal reference. The per-field audit allows
additional currency and separator formats. One reference has no total.
Header text compares case-folded NFC letters and digits. Dates compare printed
text, without guessing an ambiguous ordering. SROIE has no item ground truth.

Both CORD splits have informed development. Among 186 strict total references,
Vision improved from 140 to 141 correct and PP-OCR from 157 to 158.
Wrong selections stayed at 18 and 11 respectively. The separate
audit below includes empty and unsupported references in its counts. A match
requires the normalized value and its center inside the labeled region. Each
prediction can satisfy one occurrence. A complete group requires all mapped
menu fields on the same predicted item, including annotated sub-items.
Extra predictions may also reflect incomplete annotations. The scorer preserves
fractions and recognizes decimal commas or points, unit suffixes and star
leaders. Six explicitly labeled rounding values come from miscellaneous
categories. The other 20 miscellaneous and VAT flag annotations fall outside
this mapping. Eight mapped targets were empty and nine could not be parsed.
All remain visible in the report.

| CORD field | References | Vision matches / extras | PP-OCR matches / extras |
| --- | ---: | ---: | ---: |
| `total` | 194 | 146 / 21 | 164 / 13 |
| `subtotal` | 133 | 98 / 12 | 100 / 12 |
| `rounding` | 6 | 3 / 1 | 4 / 1 |
| `tax` | 92 | 59 / 15 | 59 / 23 |
| `discount` | 13 | 6 / 4 | 6 / 4 |
| `service_charge` | 25 | 17 / 11 | 16 / 11 |
| `cash` | 133 | 94 / 20 | 113 / 14 |
| `change` | 120 | 76 / 12 | 92 / 12 |
| `card_payment` | 32 | 16 / 3 | 16 / 6 |
| `electronic_payment` | 6 | 2 / 1 | 2 / 0 |
| `item_count` | 65 | 27 / 10 | 23 / 16 |
| `description` | 558 | 327 / 131 | 342 / 147 |
| `line_total` | 500 | 409 / 49 | 437 / 52 |
| `quantity` | 479 | 287 / 57 | 302 / 48 |
| `unit_price` | 117 | 75 / 11 | 89 / 12 |
| `item_code` | 15 | 6 / 4 | 7 / 5 |
| `item_discount` | 14 | 1 / 1 | 1 / 1 |
| `item_subtotal` | 6 | 0 / 0 | 3 / 0 |
| `item_group` | 472 | 198 | 201 |

Following the closest OCR line and looking above price columns improved
recovery of sloping and wrapped names. From `08c254e2` to `ef3be300` complete
groups rose from 173 to 198 on Vision and 182 to 201 on PP-OCR. Across all
mapped fields, extra predictions increased from 351 to 363 on Vision and
fell from 401 to 377 on PP-OCR. Vision added ten unmatched quantities.
PP-OCR lost one item discount. A fused label and value share one source box,
so even a correctly split value can fail the localization check.

Across 200 CORD receipts, Vision matched all mapped fields and groups
without extras on 22 receipts and PP-OCR on 29. An additional one and two
respectively had all targets with extras to review. These results leave
177 and 169 receipts with missing or incorrect targets. The complete audit
covers 849 distinct receipts per engine including 649 SROIE images.

#### Experiments left out of the default

- Always favoring a longer description from another run gained three
  complete PP-OCR groups and lost three Vision groups. Requiring better
  confidence still lost one Vision group. Requiring a shared initial
  character also failed to eliminate the regression.
- Broadening the loose alignment search to more settlement labels gave
  no additional CORD matches. Accepting three-digit leading counts more
  widely lost valid unit prices.
- Replaying both OCR engines on the same images increased complete groups
  to 225 with PP-OCR first and 221 with Vision first. Extra predictions
  rose to 442 and 447. Only 28 and 22 documents matched without extras.
  Keeping separate results avoids the additional OCR cost and makes it
  possible to inspect disagreement. To reproduce this experiment, add
  `--secondary-engine vision` to a PP-OCR audit or
  `--secondary-engine ppocr` to a Vision audit. Use captures from the same
  raster and coordinate system. Run IDs are kept distinct.

The eight generated PDF layouts exercise 69 priced rows including a long
receipt, leader dots, modifiers and multiple columns. The regression checks
also cover discounts, tax, tips, merchant, date and total. Real images remain
much harder. Unpriced modifiers, mixed reading order, missing digits and
merged words still break groups. Neither CORD nor SROIE provides every
requested field. Missing annotations cannot establish a success or justify
exempting a case.

After building the runner and populating the cache as below, run this audit.

```sh
for engine in vision ppocr; do
  python3.12 tools/context/receipt_cases.py "$DATA" .cache/native "$engine" .cache/all.lex \
    dev blind reserve holdout test validation --csv ".cache/fields-$engine.csv"
done
python3.12 tools/context/receipt_report.py .cache/fields-vision.csv .cache/fields-ppocr.csv \
  --csv .cache/documents.csv
```

Join the reports by engine and SHA-256 of the source image. The field report
records each mapped reference and group. The summary distinguishes matched
targets, extra predictions requiring review, open cases and images without
targets. Empty or unsupported references stay open. An observed word or span
suggests reviewing parsing and selection first. An unresolved reference needs
comparison with the image. Neither is an automatic exemption. A matched row
covers only the mapped references. SROIE checks the highest-ranked candidate
per role and cannot score extra items. CORD tracks extras for mapped roles
after choosing one total. The reports omit raw OCR and reference values.

## Compound receipt labels and settlement checks

The comparison uses the same native OCR observations with the replay runner
and full vocabulary at `0d722265` and `7da138c7`. The scorer at the latter
revision runs both. The new reserve takes the first 150 unique SHA-256
digests in ascending order from the SROIE train directory after excluding
every image digest in the test directory. We did not fit rules on this
reserve. Prior use by the OCR providers and merchant overlap are unknown.
Eleven images lacked scorable references. The old blind sample informed
these changes and now counts as development data.

| Sample | Engine | Scored | Earlier correct / wrong / skipped | Revised correct / wrong / skipped | Normalized correct before → after |
| --- | --- | ---: | ---: | ---: | ---: |
| Fresh reserve | Vision | 139 | 100 / 24 / 15 | 101 / 24 / 14 | 102 → 103 |
| Fresh reserve | PP-OCR | 139 | 112 / 15 / 12 | 113 / 16 / 10 | 112 → 113 |
| Earlier blind sample | Vision | 107 | 74 / 17 / 16 | 79 / 14 / 14 | 80 → 85 |
| Earlier blind sample | PP-OCR | 107 | 80 / 13 / 14 | 87 / 10 / 10 | 83 → 90 |
| CORD test | Vision | 91 | 60 / 7 / 24 | 61 / 7 / 23 | — |
| CORD test | PP-OCR | 91 | 68 / 5 / 18 | 68 / 5 / 18 | — |

The secondary SROIE scorer also accepts a leading dollar sign and a decimal
comma with exactly two fractional digits. It reads printed values independently
of SDK normalization. The primary metric and CORD location test are unchanged.
On the reserve, Vision corrected one wrong answer and made one new wrong
choice. PP-OCR recovered a missed answer and a wrong answer, lost one correct
answer and made one wrong choice where it previously abstained. A net gain
of one per engine is too small to establish a reliable improvement.

After normalization the remaining Vision / PP-OCR misses split into
6 / 4 with a correct lower-ranked total, 22 / 17 with a matching generic
field, 5 / 2 with a matching OCR word only and 3 / 3 without a matching
single word. A coincident amount can appear elsewhere. These counts cannot
establish which words were the actual total or whether OCR was at fault.

## Earlier native receipt evaluation at `0d722265`

Use the top-scoring selected total or amount due for a known single receipt.
Keep the earliest on a tie. The table compares the earlier implementation
at `3fd24c9d` with its optional Malaysian English shard against that revision’s
`EVERYTHING` composition. Both use exactly the same captured OCR observations
and the same scorer. The runner uses the generated layout and semantic passes
without a reconstructed document prior. It never receives reference fields.
A wrong choice includes any selected value the scorer cannot parse.

| Collection | OCR | Scored | Earlier correct / wrong / skipped | Later correct / wrong / skipped |
| --- | --- | ---: | ---: | ---: |
| SROIE reserved, unique | Apple Vision | 107 | 60 / 15 / 32 | 74 / 17 / 16 |
| SROIE reserved, unique | PP-OCR | 107 | 68 / 10 / 29 | 80 / 13 / 14 |
| CORD test | Apple Vision | 91 | 56 / 7 / 28 | 60 / 7 / 24 |
| CORD test | PP-OCR | 91 | 64 / 6 / 21 | 68 / 5 / 18 |
| CORD validation | Apple Vision | 95 | 68 / 9 / 18 | 70 / 9 / 16 |
| CORD validation | PP-OCR | 95 | 80 / 4 / 11 | 81 / 4 / 10 |

SROIE uses the strict two-decimal scorer below. Zero-based sorted indices
[60,120), [180,200) and [260,301) were reserved from the 361 files for this
round of rule development. No identical image crossed the split by SHA-256.
The 121 reserved files include one duplicate. Keeping it adds one abstention
for Vision and one wrong choice for PP-OCR in both versions. Thirteen distinct
images lack scorable totals. Earlier experiments reported SROIE aggregates
and merchants can repeat. CORD was used in prior experiments. Its test and
validation sets each contain 100 files. Scoring requires the amount and its
location. Treat these as within-source results, with no claim of performance
on unseen languages, new merchants or whole-document extraction.

The change increased coverage and introduced additional wrong choices on
SROIE. Even with an arithmetic check, Vision had 4 wrong out of 41 answers
and PP-OCR had 3 wrong out of 43. In a separate ablation after evaluation,
removing the 18 regional label records reduced correct picks to 49 with
Vision and 55 with PP-OCR. We included the already evaluated records in
`en_my::receipt::SHARD` so the complete composition matches the tested one.
The reserved split has now informed a packaging decision.

On CORD test one wrong Vision total had a correct alternative in the same
group. On the reserved SROIE split neither engine had a correct runner-up
for a wrong top field. An application can use the alternatives to override
a choice. It should also inspect other fields, the reading and the original
image. A lone candidate or a large score margin does not guarantee accuracy.

For a small locale smoke test, both engines returned the printed totals on
five generated Danish, Finnish and Norwegian receipts and amounts due on two
invoices. Both initially read a standalone percentage as a tax amount on the
invoices. After the rate fix they returned 25,50 and 120,00. The generated
statement yielded no semantic rows, and the return had no selected refund
amount. These fixtures informed development.

At `ff9edb86`, before PDF tracing and identity labels, the live SDK matched
the replay rows for 114 of 120 reserved SROIE images per engine. On the
107 scorable images Vision had 74 correct, 17 wrong and 16 skipped. PP-OCR
had 79 correct, 14 wrong and 14 skipped. The PP-OCR run emitted Tesseract
ObjectCache leak warnings at process exit. The harness starts separate
processes and cannot establish whether a long-running application grows
in memory. Investigate this before relying on sustained native workloads.

### Reproduce

Use Python 3.12 with NumPy, the local financial corpus at `DATA`, and an
arm64 Mac with Apple Vision and the pinned native PP-OCR reference adapter
and models configured. The PP-OCR run uses the explicit `ppocr-alone` policy.
This is separate from the default Tesseract pipeline. Use a fresh cache per
engine configuration. The images and OCR caches stay local.

```sh
sh tools/context/check-modules.sh
EMON_RS_VISION=1 kin/scripts/emon-rs-build
EMON_RS_PPOCR=1 kin/scripts/emon-rs-build
target=.cache/emon-rs/target/release
rustc --edition=2021 -O tools/context/receipt_runner.rs -L "dependency=$target/deps" \
  --extern "emon=$target/libemon.rlib" -o .cache/runner-bin
python3 tools/compose_lexicon.py --pack everything -o .cache/all.lex
for engine in vision ppocr; do
  python3.12 tools/context/native_receipts.py "$DATA" .cache/native "$engine" holdout reserve dev blind test validation nordic
  for sample in holdout reserve blind test validation nordic; do
    python3.12 tools/context/evaluate_native.py "$DATA" .cache/native "$engine" "$sample" .cache/all.lex --unique
  done
done
```

Add `--live` to run the full SDK as well. It reads the original images again,
reconstructs each document and compares the rows with the cached replay.
For the earlier control compile the runner against the crate assembled at
`3fd24c9d`, then supply its built-ins and its `en-MY.tsv` compiled as a shard.
The Nordic command prints candidates for manual review.

## Earlier Tesseract replay at `3fd24c9d`

The following measurements and commands refer to that revision, before the
regional terms moved into the built-ins.

Record Tesseract English with line detail on the reference driver. Reuse the
exact transcript for every comparison. No gold values or boxes are available
during interpretation. Score the highest-ranked selected total or amount due.
An abstention means there was no selected candidate. CORD requires the correct
integer amount and a box center inside a ground-truth total. SROIE uses the
existing strict two-decimal amount scorer and has no localization check. The
denominator excludes receipts without a scorable reference. A malformed OCR
value on a scored receipt counts as wrong.

| Collection and sorted slice | Files | Scored | Top correct | Top wrong | Abstained | Any selected correct |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| CORD test, development | 100 | 91 | 31 | 6 | 54 | 32 |
| SROIE first 60, development | 60 | 55 | 15 | 11 | 29 | 15 |
| SROIE last 60, development | 60 | 60 | 26 | 13 | 21 | 26 |
| SROIE [120,180), verification | 60 | 59 | 8 | 12 | 39 | 8 |

The verification documents were withheld from this rule development. Earlier
model experiments reported aggregate SROIE results. This is a document split
within a known source. Sorted slices can share merchant templates and differ
sharply in difficulty. These numbers do not establish generalization to new
merchants, languages or OCR engines. There is no trained classifier in this
path. The final verification result is too weak for unattended total extraction.

* On CORD, the initial implementation produced 28 correct and 9 wrong top
  choices. The fragment and value-shape pass brought that to 31 and 6. It
  joins observations such as `40`, `,`, `000` and retains the original range.
* The last SROIE slice initially gave 19 correct and 20 wrong. Seven documents
  had a correct lower-ranked total. Accounting for printed zero change and
  giving a smaller bonus for a matching cash amount recovered those seven.
  This slice became development data. The verification slice had no top
  choices with either cash corroboration or a successful equation.
* The existing Model compared equal as parsed JSON on all 340 distinct replays.
  The improvements are in the physical links and semantic overlay.
* In the repository's three-page synthetic bank statement, the first pass
  found only the opening balance. A column pass initially recognized 40
  transactions before mistaking a description for a header. Maintaining
  the header while the table continues links 110 movements and their 110
  balances. The SDK test independently checks every signed balance transition
  with decimal arithmetic. This fixture is a regression test.

### How much survives an incorrect guess?

The SDK regression suite checks that removing the entire dictionary
preserves the same Model and generic field candidates on a partial invoice.
An incorrect receipt label on the bank statement leaves all 110 transaction
balances intact and the specific genre unresolved. A custom shard with 257
meanings for one key exceeds the hit budget. The raw field survives, the
interpretation reports the limit, and an unrelated tax field still resolves.
These are constructed fault tests, separate from the receipt accuracy study.

### Can an application shard help?

After freezing the baseline, a post-hoc audit of the 59 scored verification
receipts found 8 correct top choices, 5 with the matching number in another
field or alternative, 22 with a matching word elsewhere, 1 with consecutive
fragments and 23 with no strict match across up to three consecutive words.
A numeric match anywhere can be unrelated to the total. This diagnostic
measures availability of evidence, not extraction accuracy.

The sample application shard at that revision adds 18 Malaysian
English terms, including GST-inclusive and GST-exclusive totals. Its compiled
size is 449 bytes. It was separate from the built-ins at that revision. Once inspected,
the verification slice became development data for the shard. The transfer
slice was withheld from both vocabulary selection and rule development.
Both runs use the same recorded words and identical scoring.

| SROIE slice | Vocabulary | Correct | Wrong | Abstained |
| --- | --- | ---: | ---: | ---: |
| [120,180), shard development | Built-ins | 8 | 12 | 39 |
| [120,180), shard development | With shard | 21 | 15 | 23 |
| [200,260), transfer | Built-ins | 21 | 6 | 31 |
| [200,260), transfer | With shard | 26 | 8 | 24 |

On transfer, all five gains came without losing a previously correct result.
However, two additional wrong selections reduced precision among answered
receipts from 21/27 to 26/34. This supports explicit consumer selection.
The extra coverage is useful for review, with no evidence of improved precision.

Run from the repository root. Supply a reference Rust driver with Tesseract
support and local data. Keep recordings outside version control.

```sh
kin/scripts/emon-rs-build
python3 tools/compose_lexicon.py --pack everything -o .cache/all.lex
for sample in cord sroie reserve verification; do
  python3.12 tools/context/replay_sdk.py "$DATA" .cache/recordings .cache/all.lex \
    --reference "$REFERENCE" --tessdata "$TESSDATA" --sample "$sample"
done
python3 tools/compose_lexicon.py --shard lexicons/en-MY.tsv -o .cache/my.lex
python3.12 tools/context/coverage_sdk.py "$DATA" .cache/recordings
python3.12 tools/context/replay_sdk.py "$DATA" .cache/recordings .cache/all.lex \
  --sample verification --extra .cache/my.lex
python3.12 tools/context/replay_sdk.py "$DATA" .cache/recordings .cache/all.lex \
  --sample transfer --extra .cache/my.lex --reference "$REFERENCE" --tessdata "$TESSDATA"
(cd tools/context && python3.12 -m unittest)
```

Set `DATA` to the financial corpus root. Omit both recording flags for
subsequent runs. The first two SROIE slices named in the table correspond
to `sroie` and `reserve`. The script refuses to overwrite an existing recording.

## Field coverage

We surveyed the reference schema for 400 Agami statements, the 83 documents
in the diverse development benchmark and labels on IRS W-4, W-9 and 1040
forms. Only the digital statements below contribute to these scores. The
200 scanned statements remain unscored. Identity labels including SSN,
CURP, date of birth and Nordic IDs have synthetic regression tests. We have
no measured recall for those fields on real identity documents.

The first ten PDFs in filename order per digital layout were reserved for
development. The remaining 90 per layout were scored with OCR disabled.
The harness rejects duplicate file hashes across the 200 PDFs. It compares
the highest-scoring selected value to each nonempty reference after NFC,
case folding and collapsing whitespace. The two layouts were known during
development. These results do not measure generalization to a new template.

| Reference fields | Exact matches per field | Wrong | Missing |
| --- | ---: | ---: | ---: |
| Account number, account holder, customer ID, branch name, MICR, IFSC, currency, account type | 180 | 0 | 0 |
| Mailing address | 180 | 0 | 0 |
| Interest rate | 0 | 90 | 90 |
| Bank name, branch phone, branch code | 0 | 0 | 180 |

At `7da138c7`, rescoring the same 180 statements recovered 180/180 bank names
using heading inference. The earlier evaluation above informed development.
The nine fully matched fields stayed at 180/180 each. All 90 printed rates
matched numerically after percent parsing. Strict text equality stayed at zero.
The other 90 rates and all branch codes and branch phones remained missing.
Neither template had a branch-code label, and a separate text-layer check
found none of the expected phone numbers. We did not infer these identifiers
from coincidental digits.

The holder maps to `person_name` and the mailing address to `address`.
Label matching alone missed the addresses. The added rule looks for the
known name repeated above aligned mailing lines ending in a standalone
four to six digit postal code. It requires address vocabulary. Development
examples printed rates with percent and annual suffixes where the reference
used a numeric string. Missing entries may include metadata absent from the
visible page. The scorer logs counts only.

```sh
kin/scripts/emon-rs-build
python3 tools/compose_lexicon.py --pack everything -o .cache/all.lex
python3 tools/context/statement_fields.py "$DATA" .cache/all.lex
```

## Lookup and binary measurements

Local arm64 macOS release consumer. The generated Rust matcher was measured
on 4,153 candidate strings from 111 documents, one warmup, 30 measured passes,
including scalar conversion and normalization, with the index reused. Elapsed
times vary under concurrent builds. The index size counts occupied 32-bit cells
and excludes spare capacity, allocator overhead and scratch storage.

| Composition | Senses | UTF-8 bytes | Index and keys | Median per document | p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Finnish receipts | 58 | 1,069 | 6,904 | 35 µs | 109 µs |
| Everything | 1,299 | 24,024 | 137,524 | 42 µs | 130 µs |

An independent exhaustive dynamic program checked the generated index on
every input for both compositions. The sets of matching records and edit
distances agreed on all 8,306 lookups.

The full interpretation pass including annotation serialization on the
966-word bank statement measured 2.078 ms median and 2.168 ms p95 over 100
warm runs during other builds. It excludes recognition, physical reconstruction
and final Model serialization. These are local observations, not device budgets.

The OCR-only consumer was 5,256,168 bytes. The Finnish consumer was
7,137,112 bytes and the full consumer was 7,170,152 bytes. Section alignment can conceal the difference
in vocabulary size. The check inspects symbols and actual record prefixes.
The selective build imported Finnish generic and receipt modules explicitly.
It omitted the tested identity, document, Swedish and statement records. The reading build
contained none of the tested prefixes or the three processing symbols.

```sh
sh tools/context/check-modules.sh
mkdir -p .cache/speed
(cd tools/context && python3.12 speed.py "$DATA" ../../.cache/speed)
target=.cache/emon-rs/target/release
rustc --edition=2021 -O tools/context/lookup_bench.rs -L "dependency=$target/deps" \
  --extern "emon=$target/libemon.rlib" -o .cache/lookup-bench
.cache/lookup-bench .cache/speed/spans.tsv
```

## Physical row experiment (D1050)

On macOS with Vision, ImageMagick and the cached Vision readings from
the receipt replay above, run the following from the repository root.

```sh
swiftc -O tools/context/physical_rows.swift -o .cache/physical-rows
python3.12 tools/context/physical_rows.py "$DATA" .cache/native \
  .cache/physical-rows .cache/runner-bin .cache/all.lex
```

The Swift process estimates the right edge of a price column from primary
OCR words. It measures ink bands inside unusually tall numeric boxes,
skips clear rows and requests up to eight local rereads. It uses the
same Spanish and English Vision settings as the earlier probe. The
Python audit scores three projections against the unmodified reading.

* `cached` looks for two complete prices in a single existing alternate pass.
* `split` substitutes two compatible reread prices for a merged observation.
* `region` also excludes numeric alternatives with over 65% of their area
  inside the merged observation from that replay. Equal amounts on
  different rows remain distinct.

The runner consumes temporary word streams. Projected word IDs and boxes
are unsuitable for source attribution. The probe leaves saved readings
untouched and prints aggregate results. A missing counter means zero.
`gain` and `loss` track transitions on individual references. `extra`
and `removed` count changes in unmatched CORD predictions by role
within each document. SROIE has no corresponding line or tender labels.
An unchanged reference score cannot rule out changes to unscored fields.
The targeted product-name crop experiment in D1050 was a separate
development check and is outside this benchmark.

### Kin comparison and selected cases (D1051)

Rebuild the runner before replaying. The live command also reports
`kin`, which appends auxiliary observations in a fresh run and
invokes the generated projection. `kin.different` counts annotation
outputs differing from the offline `region` projection. The SDK
additionally retains a source map and evidence for each split.

The local corpus contains a separate set of triggered CORD train
receipts. Replay their recorded inputs without Vision or network access.

```sh
python3.12 tools/context/physical_rows.py --recorded \
  "$DATA/cord-v2/physical-rows" .cache/runner-bin .cache/all.lex
```

The replay verifies image digests and checks output parity with the
reference projection before scoring. These scans were selected by the
physical pass firing. Keep them out of the ordinary benchmark. See
`SOURCE.json` in the case directory for attribution, upstream shard
hashes and zero-based source row numbers.

### Automatic Vision recovery (D1052)

With the same generated runner and dictionary, verify the saved image,
reading, probe and resolution hashes and replay the Kin projections.

```sh
python3.12 tools/context/physical_rows.py --verification \
  "$DATA/price-row-verification" .cache/runner-bin .cache/all.lex
```

The manifest references existing images under the financial corpus.
Keep the private scans, controls and selected development cases separate
from the 846-scan benchmark. Only benchmark and selected cases have
scored probes. A live split counts a document with saved price evidence.
The historical Swift experiment uses different margins. For a fresh
end-to-end check use a Vision-enabled reference driver with
`--ocr-engine=apple-vision --out=resolved --lexicon=.cache/all.lex`.
Compare the upper and lower observations in `index.priceRows` with the
scan. OS versions and pixel decoders can affect punctuation and boxes.

## Overlapping receipt photos

Run the fixed-word comparison with the same runner and dictionary used for
price-row verification. It splits by word center, keeps whole words and
back-projects prediction boxes for reference matching. Each overlapping
pair shares 14% of the original text height.

```sh
python3.12 tools/context/receipt_seams.py "$DATA" .cache/runner-bin .cache/all.lex
python3.12 tools/context/receipt_dom.py path/to/*.resolved
python3.12 tools/context/receipt_dom.py --vision "$VISION_DRIVER" --pack .cache/all.lex --jitter path/to/*.jpg
```

The DOM check walks visible body text in document order, including table
cells. It flags adjacent photos that share 20 consecutive alphanumeric
characters after case folding and removing separators. It ignores nodes
without a unique source page. Legitimate repeated content can trigger
this screen. Short, reordered or misread duplicates can escape it.
Use the gold-row scorer in tools/multishot for false merges and omissions.

Image mode needs ImageMagick and the Rust Apple Vision driver. It takes
three overlapping crops covering 0–48%, 34–80% and 66–100% of image
height. Omit --jitter for clean crops. Jitter changes scale, angle,
brightness and contrast independently. These simulations share one
camera viewpoint. Collect independent captures to test perspective,
paper deformation and moving shadows.

## Continuous photo registration in Kin

This experiment runs outside normal conversion. Build the two offline
drivers against the Rust host after emitting Kin. ImageMagick decodes the
test files to grayscale. Kin creates the previews, estimates transforms,
checks overlap, maps points and renders strips.

```sh
r=.cache/emon-rs/target/release
for tool in registration continuity; do
  rustc --edition=2021 -O "tools/context/${tool}_runner.rs" \
    -L dependency="$r/deps" --extern emon="$r/libemon.rlib" -o ".cache/$tool"
done
.cache/registration controls "$DATA"/cord-v2/validation/*.png
.cache/registration triples first.jpg middle.jpg last.jpg
.cache/registration join joined.pgm first.jpg middle.jpg last.jpg > maps.json
```

Controls compare a top crop ending at 55% with a bottom crop starting
at 41%, then test abutting, reversed and unrelated inputs. Timings cover
registration only. Triples takes groups of three in capture order. Join
writes a PGM and prints source-to-composite maps in photo order. For a
map [a,b,dx,dy], source pixel (x,y) maps to (ax−by+dx,bx+ay+dy).
An uncertain join exits with status 2. Retain the original photos.

The Kin layout uses 24 centipoints per pixel and stores scale and rotation
in millionths. Use rg-position with inverse 1 to map a composite point
to a particular photo. Check the photo bounds before treating that point
as evidence. A point in an overlap may belong to multiple photos.

### Reconcile a registered table

The offline continuity runner reads one integer record per line. Begin with
the printed subtotal in minor units or −1 if unknown. Follow it with these
flat arrays, each prefixed by its integer count.

1. Joined rows contain [left, top, right, bottom, name ID, price]. The
   box covers the description in centipoints. Use one name interner for
   all inputs, reserving zero for absent descriptions.
2. Physical rows append a zero-based photo number. Keep primary rows
   in reading order within each photo. Append retries after all primary
   rows. Include at most one retry per distinct OCR run and source
   rectangle, retaining the primary description box. Use −1 for a
   description alone or −(price + 1) for a positive amount reread in
   the original amount box during that same run. A primary price of
   zero represents a free item.
3. Maps contain [a, b, dx, dy] for each photo in the Kin units above.
4. The optional name table starts with the number of IDs including zero.
   Entries 1 through count−1 point to length-prefixed sequences of
   normalized Unicode scalars with a single space between words. Names
   longer than 128 scalars are excluded from spelling comparisons.
5. Optional amount boxes follow the name table. Include one rectangle
   per joined row followed by one per physical row, retries included.
   Use four zeros for a missing box. Pass an empty name table to use
   only geometric matching.

Status 0 retains the composite. Status 2 selects the original conversion
as a unit. Ignore any remaining output for either status. Status 1
returns one joined offset per physical row and two physical offsets per
joined row for the name and price. Negative offsets indicate no link or
no replacement. Remaining pairs are [insert before joined offset, physical
offset]. Apply these in descending joined offset order after substitutions.
All offsets index integer cells in the input arrays. Preserve the original
observations and their box coordinates for every selection.

The runner does not modify the public SDK, resolved DOM or Index. The
measurements in the devlog score selected table cells independently of
layout quality.

### Experimental Rust resolution of overlapping captures

The Rust SDK can also run the picker while binding the resolved model.
Given a reading of a single stitched receipt, the original photos as one
ordered multi-page reading, and the registration transforms, call

```rust
let resolved = stitched.resolve_with_captures(&mut dictionary, photos, &maps, 2)?;
```

Pass two to eight `[i32; 4]` maps from Kin registration, omitting the
trailing canvas dimensions. The last argument selects the amount encoding
used for comparison. Use 2 for dot decimals with up to two fractional
digits, or 0 for whole amounts with optional groups of three separated
by periods or commas and an optional Rp prefix. Unsupported amounts
provide no numeric evidence. The caller supplies both readings including
any OCR retries. Ordinary resolution and automatic price rereads remain
separate.

Follow the Index's `line_items` facets to table metadata as usual. Group
cell metadata by `tableId` and `row` within that table. A selected photo
cell has `sourceSpace` set to `capture`. Its `valueWord` to `valueEnd`
and optional continuation span refer to word IDs in `index.captureSources`
with the original photo page, run and box. All ends are exclusive.
A replaced cell retains `compositeValue`, `compositeWord`, `compositeEnd`
and any `compositeContinuationWord` and `compositeContinuationEnd` in
the ordinary `index.sources` space. Newly recovered rows have unbound
cells on the root. Their evidence belongs to the photo, with no invented
stitched node or cross-table insertion. The visible text and HTML still
reflect the stitched layout. A whole-document fallback returns the
ordinary resolution of the original photos, including their page geometry.

### Automatic registration and OCR in Rust

Rust `Engine::recognize(Input::images(photos)?, &options)?.resolve(&mut dictionary)?`
now checks for overlapping receipt captures automatically on live Apple
Vision and Tesseract at OCR effort 2 or above. See the [SDK guide](../../docs/interpretation.md#overlapping-receipt-photos).
The automatic path requires a priced table, protects existing totals and
rejects a shorter table with an unexplained new total.

For callers that already know they have one receipt and want to supply
the amount encoding explicitly, the lower-level entry point is

```rust
let photos = vec![Input::bytes(top), Input::bytes(bottom)];
let resolved = engine.resolve_photos(&photos, &options, Some("es-MX"), &mut dictionary, 2)?;
```

Use the same amount encoding as above. This path recognizes the original
photos first. It asks Kin to register every adjacent pair and recognizes
a composite only if the entire sequence aligns. A failed registration,
empty composite reading or unavailable composite OCR retains the original
conversion. Scan mode and OCR level zero skip registration. For captures
with fewer than 512 pixels across the first photo, repeated three-place
prices in a two-place currency and no usable total may trigger one more
OCR pass. The new basket must preserve at least the row count, reconcile
subtotal plus tax to total and sum to the subtotal or total.

For registration without interpretation, `engine.register_photos(&photos)`
returns an optional grayscale PNG and transforms adjusted for the source
DPI. This is an explicit operation on two to eight single-frame images.
The registration workspace caps a frame at 16 million pixels, retained
grayscale inputs at 32 million pixels combined, and the composite at
12 million pixels. These are pixel limits, not peak process memory.
Registration decodes the photos again, one at a time, and paints 32 rows
at a time. The assembled canvas and its encoded PNG still occupy memory.
The explicit method bypasses the automatic checks for a priced table
and retained totals. Both paths use Kin registration and reconciliation.
The ordinary conversion API, OCR-only outputs and replay skip this work.

### Joint name and price experiment (D1063)

This offline probe asks whether a merged two-row purchase region can
supply a coherent section to the Kin receipt runner. Use a local macOS
machine with Vision, Node, ImageMagick 7, the runner built above and a
composed dictionary. Each line of the input manifest is a JSON object
with `image` and `reading` paths. Supply trusted local single-frame
images and their matching unrotated Apple Vision reading JSON, with 24
centipoints per pixel. For a registered capture, use the canvas and its
own reading. Keep manifests and outputs outside source control.

```sh
clang -O2 -fobjc-arc tools/context/vision_crops.c host/vision/emon_vision.m \
  -framework Vision -framework Foundation -framework CoreGraphics \
  -framework ImageIO -o .cache/vision-crops
node tools/context/joint_rows.mjs .cache/vision-crops .cache/runner-bin \
  .cache/all.lex < .cache/manifest.jsonl
```

The default output counts inputs, proposed regions, crop reads and
arithmetic matches. Set `SHOW_LOCAL=1` to inspect sensitive OCR text,
zero-based input indices, crop bounds in pixels, retries and the actual
items and fields. Check the returned pairs separately. A balance alone
cannot verify a description or guarantee successful interpretation.

The selector checks the first pass for tall numeric groups, a nearby
merged name and an exact subtotal label. It reads seven crops and can
widen one if a single number lacks its decimal separator. Only two-place
amounts with at most one trailing letter qualify. The two prices must
sum to each of two printed summary amounts, and the second label must
read as a total. The runner receives just the four candidate rows using
crop rectangles, local line numbers and zero confidence. The probe
does not bind nodes, preserve full word provenance or change SDK output.

### Compare OCR strategies on labeled purchase rows (D1077)

Build the Vision bridge above and run the two splits separately.

```sh
node tools/context/purchase_crops.mjs .cache/vision-crops corpus/financial/cord-v2/validation
node tools/context/purchase_crops.mjs .cache/vision-crops corpus/financial/cord-v2/test
```

This local diagnostic uses CORD reference boxes to **locate and score**
the crops. It measures OCR with known geometry. It bypasses the SDK's
row detection, layout and amount parser. Both splits have been used in
earlier Emon development. Keep fresh examples for release decisions.

Group menu names and prices by group ID. Keep names to the left of
digit-only normalized prices with overlapping vertical spans. Include
scans with two to eight such pairs for which the padded 2× band and
the set of 2× strips each fit within 1 MiB of grayscale pixels. These
are separate experimental budgets. All strategies use the same Vision
settings (es-MX and en-US) on grayscale pixels.

- `page` reads the entire image once at original size.
- `band` doubles the combined item region by nearest neighbor.
- `strip` doubles each individual row the same way.
- `cells` reads the individual names and prices at native size.
- `agreed` takes nonempty matching band and strip readings per cell.
  `fill` restricts these changes to blank cells. `confirmed` also
  requires the native cell to agree with band and strip, allowing
  corrections of nonblank text. All three otherwise keep the page text.

Assign words by center and concatenate left to right. Compare uppercase
NFKC letters and numbers only. This ignores punctuation including
monetary separators. A pair requires both cells. Gains and losses are
relative to page pairs. `lostCells` counts any previously correct cell
that changed, even within an already incorrect pair. `complete` counts
documents with every eligible pair correct. No OCR text is logged.

### Automatic purchase review probe (D1078)

Use the same local prerequisites and rebuild the Vision bridge above.
Implement the planner and review policy in Kin. For a quick iteration,
build the generated Go target and run the offline adapter. It accepts
only a bridge path, a dictionary and image paths on standard input.
The scorer opens the CORD annotations after the adapter exits.

```sh
bb emit
kin/scripts/emon-go-build
(cd .cache/emon-go && go build -o ../purchase-review ../../tools/context/purchase_review.go)
for split in validation test physical-rows; do
  node tools/context/purchase_crops.mjs .cache/vision-crops \
    "$DATA/cord-v2/$split" --review .cache/purchase-review .cache/all.lex
done
```

The adapter uses the grayscale first pass, with 24 centipoints per
pixel. It runs layout and interpretation, then asks Kin for regions
from a single item table. Kin selects the longest aligned group of up
to eight main rows that fits a band request, preferring the earliest
group on a tie. It skips modifiers. A wrapped cell or ambiguous geometry
splits the group. A description ending with a colon and optional short
count stops review before that row. A lone row requires a quantity or
unit-price column value and gets a wider band than its row crop.

A differing cell can trigger a row crop. When both readings agree
against the page, Kin requests the individual cell at native resolution.
Bands and rows use 2× enlargement. Identical requests cannot corroborate
each other. All requests together cost at most
eight reads and 1 MiB of grayscale pixels per page. A proposal is an
alternative in the benchmark only. No SDK output is replaced.

All scans enter the review. The scorer considers the same horizontally
paired reference fields as D1077 without the document-level eligibility
filters. Require both boxes to overlap at least half of each respective
box area, with a unique row match in both directions. Report unmatched
changes separately. Primary and reviewed counts refer only to matched
pairs. Compare `matchedWithBand` to count matched rows that actually
received a band read. Earlier planners could propose oversized bands
that were never read.
Scoring ignores punctuation. Do not treat it as proof of monetary
accuracy. The adapter's raw output contains OCR text. Keep it local.

### Full document replay of joint crops (D1064)

Use the same trusted inputs as D1063. On Apple Silicon macOS, set
`JOINT_DIR` to a **new** private scratch directory. The first command
that writes there creates it. Replays contain private text and images'
absolute paths. The test requires the original reading to match a fresh
Vision run exactly and will reject stale OCR data. Supply the same
dictionary in both steps.

```sh
EMON_RS_VISION=1 kin/scripts/emon-rs-build
export JOINT_DIR="$PWD/.cache/joint-replay"
export JOINT_LEXICON="$PWD/.cache/all.lex"
node tools/context/joint_rows.mjs .cache/vision-crops .cache/runner-bin \
  "$JOINT_LEXICON" < .cache/manifest.jsonl
# Continue only if cases were found.
RUSTFLAGS="-A warnings $(cat .cache/vision/aarch64-apple-darwin/link.rustflags)" \
  cargo test --release --offline --manifest-path .cache/emon-rs-vision/Cargo.toml \
  --features __test_hooks,vision --lib joint_document_probe -- --ignored
node tools/context/check-joint-document.mjs
```

The ignored test calls `Reading::resolve_with_purchase_rows` and writes resolved JSON and HTML by manifest index. The
checker verifies each original word ID is either retained or recorded as
a displaced observation, checks crop and source coordinates, and looks
for both item pairs in HTML and all six values on the corresponding
document nodes. Inspect the rendered pages separately for layout errors.
The test reuses the price-row evidence container. Crops have unknown
confidence encoded as zero and their boxes cover the entire crop.
The original reading is required for retained word text. This replay
does not schedule new crops in the SDK, correct product codes or evaluate
the complete unregistered photo sequence.

### Shared receipt recovery decisions (D1067)

Use `kin/recoverytest.kin` as the small adapter-independent replay.
The same fixture supplies a grayscale page and OCR evidence to
`rc-plan`. The output is a height in centipoints and a sequence of
half-open pixel boxes. A zero height means no request. The bitmap
remains owned by the caller. Only an adapter with access to the live
image and OCR service can fulfill requests.

For live calls use `rc-live-plan` with the page and run tapes. It rejects
a missing or transformed primary run and a mismatch between the page
size and the bitmap at 24 centipoints per pixel. Rust with Apple Vision retains
the crops until resolution. Go, Java, C# and the interpretation Wasm build use `rc-page` during
resolution.
After committing the primary page it schedules one round of single-line
OCR requests in slots 120–127. Each view has its own pixel hash. Keep
the box and observation tapes until `rc-port-prices` runs during binding.
Wasm mode 3 enables these requests for live JS OCR. Mode 2 observes
raw pages. Switching to replay disables the extra round. Missing, failed or out-of-bounds responses discard
the auxiliary pass. The next round consumes only the crop responses.
Every selected crop word needs at least 900/1000 confidence on this
path. Pairing sees all words first so ambiguous readings stay ambiguous.
The separate Vision and explicit observation paths keep their previous
acceptance rules. Negative processing pass codes preserve the actual
source run for JSON while treating the price as part of the primary
reading for layout.

For each price observation append left, top, right, bottom in page
centipoints, confidence, line, scalar count and Unicode scalars to the
extra tape. Pass that tape to `rc-prices` with the next unused OCR run ID
and reference height. A zero result leaves the original reading and
JSON untouched. On success use the projected word tape with the extended
text arena. The function writes the complete `priceRows` object and returns
the projected word count. Source IDs below the original count refer to
the input reading. Higher IDs refer to appended observations in request
order, even when the upper and lower crops arrived in reverse order.

For a joint purchase proposal, append the observations in the order
in docs/interpretation.md to a working copy of the 19-cell reading.
Pass the original word count, subtotal label ID, page dimensions in
centipoints, Unicode letter counts per description, dictionary tapes,
and the original display words and lines to `rc-resolve`. Use empty
output tapes. The return value is the projected word count. Zero leaves
the display unchanged and the adapter must discard the staged observations.
On success, retain the source IDs and displaced IDs with the original
reading. Call `rc-purchase-evidence` on the staged reading before discarding
the original word positions.

`kin/continuity.kin` owns capture amount parsing, fractional digit
evidence, retry eligibility and width, and the balance checks for
accepting a new canvas. See `kin/continuitytest.kin` for selection cases.
The live SDK integration remains Rust-specific. Generating the same
functions for another target does not give that SDK an OCR adapter.
