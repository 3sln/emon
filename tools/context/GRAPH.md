# Kin interpretation candidate

This candidate runs in the interpretation layer. The original SDK branch at
`fa13a8a2` remains available for comparison. The Python graph spike and its
offline exact solver are archived at `37b31000`. The runtime has no Python
or model-loading dependency.

## What changed

The shared `emon.hypothesis` module chooses among ordered groups of candidates.
Each candidate has an opaque payload, integer utility, optional contribution
to a target, and zero or more half-open resource ranges. Candidates sharing
a resource cannot be chosen together within the same solve. The search keeps
16 prefixes per layer and reconstructs choices from back pointers. Stable
ties retain proposal order. A negative target disables the terminal bonus.
The selector never creates an observation to complete an equation.

Ordinary semantic fields use a mandatory single layer per overlapping
location. This preserves the existing field-specific scoring, provenance
and alternatives. Receipts exercise the multi-layer path. They offer alternate
OCR observations and wrapped descriptions, combine compatible evidence at
matching prices, score alignment, support and quantity times rate, and use a
soft subtotal bonus when the whole section fits. Individual rows can be skipped.
The receipt pass uses deterministic integer rules. The experimental ridge
coefficients depended on features of an offline multi-replay pipeline and
were not transferred. No second SDK invocation per OCR run is required.

Priced subordinate rows use indentation, markers, proximity and free-price
evidence. Unpriced children require a marker, an indented count or a continuation
of a marked option. Children retain separate source spans. This is one level
of hierarchy. The existing receipt audit consumes every child field once
and uses its parent as group owner. It does not verify the order of siblings
or distinguish equivalent parent and child fields at identical locations.

## Comparison

We used CORD-v2 validation to develop the Kin candidate, then evaluated
the frozen implementation on CORD-v2 test. The same 100 test images and
cached word observations were replayed through both native binaries per
engine. These images were used for earlier experiments. They are separate
from this development split but are not fresh, blind external data.

| Engine and build | Complete groups / 251 | Item fields / 884 | Extra item fields | All fields / 1,295 | All extras | Clean receipts / 100 |
|---|---:|---:|---:|---:|---:|---:|
| Vision original | 103 | 588 | 155 | 852 | 217 | 12 |
| Vision candidate | 105 | 596 | 172 | 860 | 234 | 12 |
| PP-OCR original | 104 | 619 | 165 | 911 | 223 | 16 |
| PP-OCR candidate | 109 | 643 | 164 | 935 | 222 | 18 |

Complete-group counts improved/regressed on 4/2 Vision receipts and 7/2
PP-OCR receipts. A clean document has every target field and group with
zero unmatched predictions. No exemptions. The two views are paired.
Vision item precision falls from 79.1% to 77.6%. PP-OCR rises from 79.0%
to 79.7%. Keep this candidate separate while assessing the precision loss.
The Python spike reached 111 and 110 groups on this split. It is a useful
comparison for future ranking work. The current Kin implementation does
not reproduce all those gains.

On the 141 SROIE holdout receipts the candidate recovered one additional
normalized total per engine (Vision 117/140 and PP-OCR 114/140). Other
per-reference outcomes were identical. SROIE has no item annotations.
Aggregate results on 180 digital statements across two layouts tied the
previous branch. The statement scorer still reports missing branch phone and
code, and only 90 of 180 interest rates match after normalization. These
checks do not establish accuracy on unseen document types.

## Document and layout comparison

The candidate emits generic section-owned tables. The receipt audit projects
only tables annotated `line_items` into scoring groups. Statement columns
retain the heading word and the change in running balance where supported.
A separate exact lookup can retain a label without a linked amount. For
stacked fields we require an unclaimed value of the right type below the key
and reject intervening words in the column. The new vocabulary includes
opening and closing balances, minimum payments, amounts paid, salary
components, debit and credit totals, and current charges. Coverage varies
by language.

The diverse-documents-v1 comparison uses the shipped main recognizer at
`6b861396` with its weights, the corpus extended queries and configured
cutoffs. The other two runners use the dictionary built from their own
checkout. The 83 development documents informed vocabulary and matching
changes. The 28 holdout Models have distinct SHA-256 hashes from development.
This checks separation by document, without establishing independence by
issuer or template. The frozen Models preserve line boxes, so the replay
estimates word positions uniformly within each line. Neither ground-truth
fields nor the corpus locale are passed into the Kin runners. The main
recognizer receives locale-specific queries.

Across the 11 shared targets a label match requires a reference node,
normalized printed label and correct role. One amount-due observation can
support both payable and balance-due roles. The label count includes exact
standalone spans. An unmatched prediction is a unique node, normalized
label and role absent from the annotations. References are incomplete,
so these are review counts. Value matches also require a linked printed
value equal after NFKC normalization, case folding and removal of whitespace
and currency symbols. Main supplies labels only.

| Holdout | Labels / 117 | Printed values / 111 | Unmatched |
|---|---:|---:|---:|
| Main | 51 | unavailable | 47 |
| Context recovery | 30 | 20 | 7 |
| Candidate | 66 | 38 | 17 |

The candidate recovered 29 invoice labels vs 20 on main and 16 on context
recovery. Bank statement labels still trail main (8 vs 10), as do receipt
labels (2 vs 3). It also produces more unmatched labels than context recovery.
This sample is too small for broad claims about individual document kinds.
On development the totals were 235 labels and 119 values for the candidate,
160 labels for main and 86 labels and 60 values for context recovery.

Across 110 synthetic PDFs, all three JSON Models agreed byte-for-byte after
parsing, removing only the four new cell edge properties and reserializing.
The candidate preserved 7,797 edge observations, counting each cell side
separately. The border pass has a four-million rule comparison budget per
document. It can leave later edges absent on dense artwork. It accepts
covered edges and sequences of matching dashes. A pair of parallel strokes
without a reliable cell boundary can remain unresolved. These measurements
check preservation, not the visual accuracy of a browser rendering.

With each checkout's native binary under its cache directory, and the
candidate runner and dictionary under `.cache`, reproduce with

```sh
node tools/context/compare-layout.mjs "$MAIN/.cache" "$OTHER/.cache"
node tools/context/compare-documents.mjs "$DATA" "$MAIN" "$OTHER/.cache" holdout
```

## Resource limits and measured cost

Receipt search starts a new chunk after 128 proposals and finishes the
current location first (at most 32 proposals per location). A chunk has at
most 128 layers. The back-pointer arena is at most 8,196 live 32-bit cells.
The graph has at most 159 records of at most 16 cells. Together these use
under 42 KiB of logical cells, excluding allocator capacity, word storage,
proposals, other scratch buffers and returned output. Resource conflicts are
local to a chunk. Long sections disable subtotal reconciliation. Interpreter inputs,
output and the dictionary still cost memory proportional to their size.

The optional WebAssembly build was 5,424,638 bytes. Local headless Chrome
matched native JSON for 600 calls (three passes over both engines).
With the everything dictionary median time was 2.1 ms, p95 2.9 ms,
from normalized words to parsed annotations. The WebAssembly memory buffer
grew from 19,595,264 to 20,250,624 bytes during the first sweep and stayed
there. A synthetic 2,048-item receipt returned every row in 50–52 ms,
including projection of the table cells for the receipt audit. Linear
memory plateaued at 25,952,256 bytes over three repetitions. These are
buffer capacities including the existing stack reservation. Chrome reported
784,376 bytes of retained JS heap initially, 800,092 after 600 replays and
868,436 after stress, sampled after explicit collection. No peak heap claim
is implied. Timings exclude recognition, image decoding and module initialization.

## Reproduce

Follow [SDK setup](SDK.md) for the native runner, dictionary and native
caches. Set DATA to the financial corpus and CACHE to the existing cache.
Use the same cached words and each worktree’s everything dictionary. Run this
branch's scorer with each runner via `--runner`. Python is only needed for
the repository's existing corpus audit.

```sh
bb emit
sh tools/context/check-modules.sh
target=.cache/emon-rs/target/release
rustc --edition=2021 -O tools/context/receipt_runner.rs -L "dependency=$target/deps" \
  --extern "emon=$target/libemon.rlib" -o .cache/runner-bin
for engine in vision ppocr; do
  python3.12 tools/context/receipt_cases.py "$DATA" "$CACHE/native" "$engine" "$CACHE/all.lex" test \
    --runner .cache/runner-bin --csv ".cache/$engine-test.csv"
  python3.12 tools/context/receipt_report.py ".cache/$engine-test.csv" --csv ".cache/$engine-report.csv"
done
wasm=$(EMON_WASM_INTERPRET=1 kin/scripts/emon-wasm-build)
node tools/context/browser-interpret.mjs "$wasm" "$CACHE/all.lex" "$CACHE/native"
```

For Chrome install the JS development dependencies in host/js and set
CHROME to the local executable. The harness intercepts page requests locally.

## Document and Index experiment

Run `node tools/context/check-resolution.mjs .cache/all.lex` after building
the Rust driver and composing the everything dictionary. Across 110 synthetic
PDFs all 220 facets resolved to a record with the same key. Of these, 197
bound to content nodes and 23 used explicit root fallback. All 110 document
objects passed schema validation. Removing metadata and comparing with
`--out=reconstructed` showed four structural changes, in receipt-card,
receipt-europe, receipt-modifiers and receipt-proportional. All retained
their printed tokens in order. These fixtures share an item layout. The
arithmetic counterexample in test_sdk.py retains two columns.

Chrome and Rust produced equal resolved JSON for receipt-europe and
bank-statement. After the separate 600 OCR replays and repeated 2,048-row
stress case, Wasm capacity stayed at 25,952,256 bytes through both PDFs.
This measures warm capacity, not peak memory for arbitrary PDFs. The synthetic
checks measure link integrity and layout changes. They do not establish an
improvement in held-out field accuracy. In particular a transaction description
can still trigger an unrelated field hypothesis such as interest_rate.

### Follow-up on binding and reconstruction

On the same synthetic suite the next pass bound 183 of 183 facets, including
46 generic physical tables. The earlier 220 included four spurious rates,
63 charge hypotheses (typically a Services category with quantity and price),
two organization guesses, one address and 13 receipt-style groups triggered
by those charges. The physical tables remain available even without a
semantic role. The declared schema and all facet and node links validated.
This is a link check, not a field accuracy score.

Ordinary reconstruction matched both baselines on 109 PDFs after ignoring
cell edges. On receipt-long the comparison checks two deliberate page
splits against the original inline runs and geometry. Resolution now changes
six layouts, including recovery of three 18-row tables from paragraphs
and repair of an empty column that cut through printed prices in receipt-mono.
Chrome and Rust matched on six PDFs including both the multipart invoice
address and the repeated receipt headers. Wasm capacity stayed at 25,952,256
bytes after stress. The 600 separate normalized OCR replays had a 2.1 ms
median and 2.8 ms p95 in this run.

CORD test retained Vision's 860 matched fields and 234 extras. PP-OCR moved
from 935 to 936 with 220 extras instead of 222. Complete group and clean
document counts held steady. The diverse holdout stayed at 66 labels,
38 values and 17 unmatched. On the 180 statement holdout, field scores
held steady while CURP predictions fell from 209 to zero. Run
`python3.12 tools/context/statement_fields.py "$DATA" .cache/all.lex --diagnose`
for literal reference coverage. The phone number appeared in zero readings,
the code in 52 and the rate in 90. A number occurring somewhere does not
establish its role. No references were removed from scoring.

### Indented receipt counts (cd5c532b)

Replay the same captures with `receipt_cases.py` and run `receipt_report.py`
over the resulting CSVs. Each affected role counts once per document, even
when a missed reference and an extra prediction occur together.

| CORD split and engine | Correct fields before → after | Complete groups | Extras | Clean / 100 |
|---|---:|---:|---:|---:|
| Validation PP-OCR | 878 → 901 | 105 → 106 | 155 → 156 | 16 → 16 |
| Validation Vision | 857 → 857 | 108 → 108 | 139 → 139 | 13 → 13 |
| Test PP-OCR | 936 → 936 | 109 → 109 | 220 → 220 | 18 → 18 |
| Test Vision | 860 → 860 | 105 → 105 | 234 → 234 | 12 → 12 |

The gain is confined to development examples. SROIE holdout had unchanged
four-field matches on 44/141 Vision and 40/141 PP-OCR documents.

### Receipt address boundaries (603da7c1)

Replayed cached SROIE observations through the Rust runner, changing one
component at a time. Use `reserve` for development and `holdout` for
regression. Score each engine separately on the same images. One reserve
address reference is empty and remains in the denominator.

| Version | Vision addresses / 150 | PP-OCR addresses / 150 |
|---|---:|---:|
| Before | 73 | 73 |
| Exact marker lookup within a joined word | 74 | 82 |
| Also follow adjacent boxes along sloping OCR lines | 76 | 83 |
| Also add locale and URL markers | 81 | 85 |

The combined change also recovered one merchant name per engine on
development. On holdout, Vision kept 68/141 addresses and PP-OCR improved
from 64 to 65/141. No other holdout field changed from correct to incorrect
or vice versa. These samples do not establish accuracy across new merchants.

### Rounded tender (44d1b131)

The three-amount check recovered one reserve total per engine. On holdout
the PP-OCR total count moved from 114 to 115/141 while Vision stayed at
117/141. The combined address and payment changes improved four-field
SROIE matches from 40 to 41/141 on PP-OCR and kept Vision at 44/141.
The two engines see the same images. Do not add their scores. CORD
validation and test CSVs and both Agami ledger reports remained identical.

### Independent settlement checks (efa20a91)

The SROIE audit in `receipt_cases.py` reports a separate comparison between
the chosen total's printed `value` and its normalized `amount`. It uses the
same row for both and leaves the CSV and clean-document score unchanged.
For example, a printed “7” fails the existing decimal-format check while the
SDK amount “7.00” matches. On the 141 reused holdout images, Vision matched
117 printed totals and 118 decimal amounts. PP-OCR matched 115 and 116.
Each engine had one unscorable reference.

Isolating a disputed subtotal from the cash check recovered one Vision
development total. The competing readings 114.90 and 174.90 were both
observed. Cash 200.00 less change 25.10 verified the latter. Neither
engine changed its holdout results.

With `--secondary-engine` on the same cached images, both engine orders
matched 120 printed holdout totals and 122 decimal amounts. PP-OCR first
gave 45 complete SROIE receipts, Vision first gave 46. On CORD test,
PP-OCR first improved complete groups from 109 to 123 but extra predictions
rose from 220 to 256 and clean receipts fell from 18 to 17. Leave paired
recognition optional. Replay measures interpretation only, excluding the
cost of capturing two OCR readings.

### Receipt amount source boundaries (b80923f2)

A trial sharing the strongest corroboration across OCR runs that read the
same amount made no single-engine gains and lost a paired development total
in both orders. Dropped it. A separate letter column before the currency
had been included in the amount source. Correcting this boundary instead
recovered two PP-OCR development totals and one holdout total. The typed
amount already matched in each case.

| SROIE holdout, 141 receipts | Printed total | SDK decimal | All four fields |
|---|---:|---:|---:|
| Vision | 117 | 118 | 44 |
| PP-OCR | 116 | 116 | 42 |
| Vision first, paired | 121 | 122 | 46 |
| PP-OCR first, paired | 121 | 122 | 46 |

The four-field metric uses the existing printed-value comparison. Paired
readings cost another OCR capture. Neither audit establishes accuracy on
unseen merchants or measures item completeness on SROIE.

### Displaced total labels and corroborated OCR decimals (5454f8ea, b0be7d1b)

Replayed the same cached words before and after both changes. Counts are
per engine. SROIE `blind` is a previously used split. It and `holdout`
are regression sets, with no guarantee of unseen merchants.

| SROIE split | Engine | Missing totals | Printed matches | Decimal matches | Complete receipts |
|---|---|---:|---:|---:|---:|
| dev (238) | Vision | 15 → 11 | 203 → 206 | 205 → 209 | 87 → 88 |
| dev (238) | PP-OCR | 14 → 12 | 207 → 208 | 207 → 209 | 99 → 99 |
| blind (120) | Vision | 11 → 9 | 102 → 103 | 102 → 104 | 41 → 41 |
| blind (120) | PP-OCR | 9 → 8 | 109 → 109 | 109 → 110 | 48 → 48 |
| holdout (141) | Vision | 13 → 11 | 117 → 119 | 118 → 120 | 44 → 45 |
| holdout (141) | PP-OCR | 14 → 13 | 116 → 116 | 116 → 116 | 42 → 42 |

On PP-OCR holdout the newly bound grand total equals the subtotal less
the coupon. The reference matches the subtotal, so it remains a miss.
The dash rule alone improved decimal matches by one on each engine's dev
and blind splits. CORD test gained one PP-OCR total without changing clean
receipts. Neither Agami ledger report changed.

### Settled subtotals and currency columns (fd7cec5f)

Using the same cached OCR, the SROIE development split gained one
Vision total and two PP-OCR totals. Both engines now miss ten bindings.
PP-OCR gained a correct merchant and address when the additional evidence
enabled receipt recognition. On the reused 141-image holdout, Vision
printed matches rose from 119 to 120 and decimal matches from 120 to 121.
PP-OCR stayed at 116 for both. Complete four-field receipts stayed at
45 and 42 respectively. No other split changed its scored fields. An
additional comparison of selected row roles, values and decoded amounts
found no removals across all twelve replays. SROIE lacks references for
cash and change, so the added payment fields remain unscored. Both Agami
reports stayed identical.

### Item names and count columns (5f543a12, cf36b943)

Compared the same cached observations before and after both changes.
Each CORD split contains 100 receipts. Validation informed the rules.
The test split is a reused regression set. Groups require all annotated
components under one owner. Clean receipts also require no extra predictions.

| Split | Engine | Matched fields | Extra predictions | Complete groups | Clean receipts |
|---|---|---:|---:|---:|---:|
| Validation | Vision | 857 → 866 | 139 → 130 | 108 → 112 / 221 | 13 → 17 |
| Validation | PP-OCR | 901 → 912 | 156 → 145 | 106 → 112 / 221 | 16 → 18 |
| Test | Vision | 860 → 863 | 234 → 233 | 105 → 106 / 251 | 12 → 12 |
| Test | PP-OCR | 937 → 940 | 220 → 217 | 109 → 111 / 251 | 18 → 18 |

No previously correct reference or group became incorrect. SROIE field
scores remained unchanged. Its item descriptions did change, including
parenthesized suffixes and currency prefixes on development receipts.
SROIE provides no item ground truth. Both Agami reports stayed identical.

### Interrupted descriptions (9c11c1f3)

On the same PP-OCR validation words, complete groups rose from 112 to
114 of 221. On the reused test split, four names gained a continuation
on two receipts. Three now match their references. One still has an OCR
error in the first span. Complete PP-OCR groups rose from 111 to 114 of
251. Clean receipts stayed at 18/100. Vision stayed at 106/251 groups
and 12/100 clean receipts. No previously correct reference regressed in
the twelve receipt replays. SROIE purchase values and both Agami reports
were unchanged. These gains are concentrated in very few layouts.

### Long receipt modifier lists (1e1dec10)

The two affected CORD validation receipts each had ten modifiers. PP-OCR
previously recovered eight and zero respectively. It now returns both
lists, gaining 12 correct names and 11 quantities. One quantity was still
unreadable. Vision gained two names and two quantities. Remaining OCR
errors prevented either receipt from passing in full. Test group counts
held at 114/251 for PP-OCR and 106/251 for Vision. No test purchase
values changed. The synthetic mixed-price test checks that a separately
priced modifier keeps its amount and subsequent siblings under the same
purchase. A new purchase at the original indentation stays independent.

### Receipt summaries mistaken for purchases (becb64ed)

Compared cached CORD observations across 100 receipts per split and
engine. A clean receipt has all references and groups correct with no
extra predictions. The test split is a reused regression set.

| Split | Engine | Matched fields | Extra predictions | Clean receipts |
|---|---|---:|---:|---:|
| Validation | Vision | 870 → 876 | 130 → 124 | 17 → 17 |
| Validation | PP-OCR | 937 → 939 | 143 → 139 | 18 → 19 |
| Test | Vision | 863 → 863 | 233 → 232 | 12 → 12 |
| Test | PP-OCR | 943 → 944 | 214 → 212 | 18 → 18 |

Each engine dropped one extra test purchase. The corresponding subtotal
was correct for PP-OCR and incorrect for Vision. One missing Vision
subtotal became a wrong value. No previously correct field or group
regressed across the twelve receipt replays. SROIE scores and purchase
values held, as did both Agami reports. A broader displaced subtotal
phrase experiment added two more unmatched Vision test fields and was
excluded.

### Purchase quantity columns and arithmetic (77d3ec6b)

The selector looks for a leading or trailing digit column supported by
two distinct price baselines in the section. It samples at most 64
proposals against 128 and searches within 64 words either side of the
row anchor. This adds no per-document index. A missing count may take
an actual word from the same run. Replacing existing counts gave more
complete groups but lost a correct reference. Filling only gaps still
lost one when two passes assigned a short digit to overlapping price
boxes. Requiring the price centre inside the digit's vertical extent
removed that regression. The test split informed this fix and is a
regression set. Each row below covers 100 CORD images.

| Split | OCR | Correct fields | Complete groups | Unmatched fields | Clean | Separate correct hints |
|---|---|---:|---:|---:|---:|---:|
| Validation | Vision | 876 → 877 | 112 → 113 | 124 → 124 | 17 → 18 | 4 |
| Validation | PP-OCR | 939 → 942 | 114 → 116 | 139 → 137 | 19 → 20 | 6 |
| Test | Vision | 863 → 866 | 106 → 107 | 232 → 232 | 12 → 12 | 4 |
| Test | PP-OCR | 944 → 948 | 114 → 114 | 212 → 212 | 18 → 18 | 3 |

Run the usual receipt_cases.py audit. Its separate inferred quantity
tally links the price centre to a single menu.price group and allows
one match to menu.cnt per group. No wrong or unlinked hints appeared
in these runs. The two engines share documents. This small sample
cannot establish precision elsewhere. The printed CSV is unchanged in
definition. All previously correct references and groups survived
the twelve replays. SROIE development gained two unscored counts
on Vision and one on PP-OCR. SROIE labelled metrics and both Agami
reports held.

Two offline probes were rejected. A majority of at least two separate
OCR passes at the same overlapping price for a different whole name
gained two and lost one correct Vision validation name and lost two
on PP-OCR. Digit-only Tesseract crops using one or more count anchors
returned two correct and three wrong Vision test counts. PP-OCR had
seven correct, one wrong and two unmatched. Neither probe ships.

Two alternating native release runner benchmarks used 200 cached CORD
validation inputs per invocation, seven timed pairs each after warmup.
Median wall times were 0.406 → 0.407 and 0.395 → 0.394 ms per document.
Peak RSS varied from 4.2 to 5.0 MiB with the ordering reversed between
trials. The runner grew by 64 bytes. This includes parsing and JSON
output and excludes OCR. Browser memory remains unmeasured.

### Clipped names (7c637949)

On CORD validation we checked which missing parent names could be
assembled from whole OCR tokens inside their reference boxes. Allowing
arbitrary ordering and reuse gives an optimistic upper bound. Vision
had 39 possible within one pass, one requiring multiple passes and
21 missing tokens. PP-OCR had 33, two and 11 respectively. These
reference boxes were used only for diagnosis.

Replacing a low-confidence edge word with a higher-confidence aligned
one lost four correct Vision names on validation. Instead, let another
run corroborate an adjacent pair, retaining the original contiguous
span. Search at most 512 words in each direction, only for possible
extensions. A trailing count can support a single-letter prefix.
Extending through a dotted currency abbreviation lost three validation
names per engine. Apply the same price-prefix exclusion as the row
parser. Each split contains 100 CORD images reused for regression.

| Split | OCR | Correct fields | Complete groups | Unmatched fields | Clean |
|---|---|---:|---:|---:|---:|
| Validation | Vision | 877 → 877 | 113 → 114 | 124 → 124 | 18 → 18 |
| Validation | PP-OCR | 942 → 945 | 116 → 117 | 137 → 134 | 20 → 20 |
| Test | Vision | 866 → 869 | 107 → 107 | 232 → 229 | 12 → 12 |
| Test | PP-OCR | 948 → 949 | 114 → 114 | 212 → 211 | 18 → 18 |

No correct reference or group was lost across 12 replays. SROIE lacks
item labels. It changed 19 Vision and nine PP-OCR descriptions across
the four splits. Nordic purchase values and both Agami reports held.
Two alternating runner trials following the preceding protocol gave
0.404 → 0.402 and 0.397 → 0.396 ms per document, with peak RSS between
3.8 and 5.0 MiB. No browser profiling was performed.

A separate offline probe merged adjacent observations of the same
name at the same location when the lower left price times the printed
count equalled the upper right price. Three Vision validation merges
lost two correct product codes. One PP-OCR merge lost a correct
quantity. No test rows qualified. This probe is excluded.

### Stacked prices across passes (53afe4cd)

The earlier merge probe dropped detail-line product codes and took
a count away from its correct row. The revised selector checks each
description word and position across runs within one section. It keeps
the lower price as the rate only with a printed count and exact
arithmetic. A bounded search within 512 words on either side of a
joined amount requires an aligned code and a lossless split. It
rejects competing counts. The recovered quantity and rate still
reference actual OCR words.

| CORD split | OCR | Correct fields | Complete groups | Unmatched fields | Clean |
|---|---|---:|---:|---:|---:|
| Validation | Vision | 877 → 879 | 114 → 115 | 124 → 117 | 18 → 18 |
| Validation | PP-OCR | 945 → 949 | 117 → 119 | 134 → 128 | 20 → 21 |
| Test | Vision | 869 → 869 | 107 → 107 | 229 → 229 | 12 → 12 |
| Test | PP-OCR | 949 → 949 | 114 → 114 | 211 → 211 | 18 → 18 |

Each split contains 100 images replayed on both engines. Gains came
from two validation receipts across the engines. The test split had
no changed purchases. SROIE reserve Vision moved two prices from
duplicate rows to unit cells on one receipt without item labels.
No correct reference or group was lost across the twelve replays.
Nordic purchase values and both Agami reports held.

The two alternating native release runner trials described above
gave 0.397 → 0.396 and 0.395 → 0.394 ms per document. Peak RSS ranged
from 3.8 to 4.8 MiB. The runner grew by 17,248 bytes. Browser costs
remain unmeasured.

### Tilted receipt rows (c2281687)

On sloping tables two adjacent prices can both pick the same physical
word. A leading count and a name sloping toward the first price establish
the column offset. Follow it one row at a time, looking within 512 words
on each side of the count. A replacement supplies its own count and
contiguous name. If this displaces another row, keep a backup of three
word offsets per affected row in the existing scratch buffer. Restore
the sequence if it ends without a replacement. A truncated synthetic
receipt caught the partial-shift failure.

| CORD split | OCR | Correct fields | Complete groups | Unmatched fields | Clean |
|---|---|---:|---:|---:|---:|
| Validation | Vision | 879 → 881 | 115 → 120 | 117 → 115 | 18 → 18 |
| Validation | PP-OCR | 949 → 953 | 119 → 128 | 128 → 124 | 21 → 21 |
| Test | Vision | 869 → 869 | 107 → 107 | 229 → 229 | 12 → 12 |
| Test | PP-OCR | 949 → 951 | 114 → 116 | 211 → 209 | 18 → 18 |

Each split replays 100 images on both engines. Four Vision and six
PP-OCR validation groups previously had all their correct fields split
across rows. Reuniting those fields accounts for most of the group
gain. PP-OCR test recovered one split group and one incomplete group
on a single receipt. These are regression measurements on revisited
splits. No previously correct field or group regressed in twelve
replays. SROIE and Nordic purchase values and both Agami reports held.

Two alternating native runner trials measured 0.403 → 0.400 and
0.402 → 0.403 ms per document. Peak RSS was 4.3–4.6 MiB and the
runner grew by 128 bytes. These cached-input trials exclude OCR
and browser runtime.

### Three-digit printed counts (4f432c87)

On the full 100-image validation replay Vision correct fields rose
from 881 to 883, complete groups from 120 to 122 and clean receipts
from 18 to 19. Unmatched predictions fell from 115 to 112. PP-OCR
correct fields rose from 953 to 954 and unmatched predictions fell
from 124 to 122. Its 128 complete groups and 21 clean receipts held.
Both test replays were unchanged. These gains came from two validation
receipts. The 12 replays lost no correct field or group. Nordic
purchase values and Agami reports held. The cached release runner
measured 0.394 → 0.396 ms per document and 3.80 → 3.92 MiB peak RSS.

### Visual overlap and quantity template probe

Run the strict audit with `--distinct-scans` for CORD. The default
still replays the original 100 images in each split for regression
comparisons. The optional filter compares same-size 64×64 grayscale
thumbnails and verifies close pairs at full resolution with ImageMagick.
It removes later images if at most 0.5% of pixels differ, preferring
validation to test even when only test was requested. This catches
near-identical scans, with no guarantee of merchant or layout separation.

Two validation pairs differed in 14,304 of 10,036,224 pixels and
20,131 of 9,437,184 pixels. Another test image differed from a validation
image in 29,544 of 9,437,184 pixels. The distinct samples contain 98 and
99 images respectively. Every retained record agreed with the original
audit at f57294b5.

```sh
python3.12 tools/context/receipt_cases.py "$DATA" "$CACHE/native" vision "$CACHE/all.lex" validation test \
  --runner .cache/runner-bin --distinct-scans --csv .cache/cord-distinct.csv
python3.12 tools/context/quantity_probe.py "$DATA" "$CACHE/native" .cache/runner-bin "$CACHE/all.lex"
```

The offline probe uses NumPy and ImageMagick. It assumes native CORD
captures at 300 dpi. For missing counts it samples isolated ink near
the leading column and matches a normalized 20×20 mask to a printed
single digit from the same table. The guarded variant checks for
occupied locations and requires the price to align with both ends of
the name. It scores temporary cells with the original one-to-one
audit. No reference data reaches the matcher or the SDK.

| Split | OCR | Guarded proposals | Correct counts | Added complete groups | Receipts with predictions |
|---|---|---:|---:|---:|---:|
| Validation | Vision | 7 | 7 | 6 | 4 |
| Validation | PP-OCR | 6 | 6 | 5 | 4 |
| Test | Vision | 2 | 2 | 2 | 1 |
| Test | PP-OCR | 0 | 0 | 0 | 0 |

Without the guards, three Vision test counts went to split groups
and PP-OCR added one unmatched count and one split group. We used
those failures to design the guards. Treat these numbers as regression
evidence. No clean receipt was gained. All naturally recovered digits
were ones. Hiding originally correct single digits one at a time also
exposed a wrong Vision prediction in each split. The matcher remains
an experiment. It would need independent evaluation and a bounded
page-local pixel path before shipping.

### Printed item counts in receipt footers

Keep the printed number and its source word for both `3 Items` and
`Items :3`. A bare number next to a total also needs a recognized
total row and a matching sum of aligned purchase quantities. The
first split-label implementation let a tilted summary price create
a spurious purchase named `ITEMS`. Exclude a single count heading
from product names. The SDK test reproduces the vertical displacement.

Cached CORD replay against c7db34c9, 100 scans per split. The unmatched
column includes extra predictions across all scored fields. Clean requires all
fields and groups correct and no extras.

| Split | OCR | Correct fields | Complete groups | Unmatched | Clean |
|---|---|---:|---:|---:|---:|
| Validation | Vision | 883 → 890 | 122 | 112 → 109 | 19 |
| Validation | PP-OCR | 954 → 963 | 128 | 122 → 119 | 21 → 23 |
| Test | Vision | 869 → 875 | 107 | 229 → 225 | 12 → 14 |
| Test | PP-OCR | 951 → 954 | 116 | 209 → 204 | 18 |

With `--distinct-scans` membership fixed across validation and test,
Vision matched 9 → 16 and 17 → 22 counts respectively. PP-OCR
matched 6 → 15 and 17 → 19. The two engines read the same 98
validation and 99 test scans. The references include both quantity
and product-type counts. These are regression results because the
splits have been revisited during development.

All previously correct references and item groups survived across
12 engine and split combinations. The other purchase removals on
SROIE were headed `Qty` and `Qty.`. SROIE does not score those rows.
Nordic field and purchase values and the Agami report for 20
development and 180 held-out statements were unchanged.

The native Rust runner took 0.399 → 0.404 ms per document on 200
cached validation inputs, median of seven alternating runs after
warmup. Peak RSS was 4.55 → 4.44 MiB. These measurements exclude
OCR and do not measure browser memory.

### Receipt count evidence

Against 558b8b2f, recognizing numeric prefixes such as `4.00xItems`
gave the following CORD results. Each split contains 100 scans.

| Split | OCR | Correct fields | Complete groups | Unmatched | Clean |
|---|---|---:|---:|---:|---:|
| Validation | Vision | 890 → 891 | 122 | 109 → 110 | 19 |
| Validation | PP-OCR | 963 → 964 | 128 | 119 → 120 | 23 → 24 |
| Test | Vision | 875 → 877 | 107 | 225 | 14 → 15 |
| Test | PP-OCR | 954 → 956 | 116 | 204 | 18 → 19 |

The six additional matches survived scan deduplication. Both
engines produced an unmatched validation count for the same scan.
The word box spans `5.00xITEMS` and its centre falls outside the
reference covering `5.00`. Keep the full source box and strict
scoring. No previously correct field or group was lost across
the 12 receipt replays. Nordic values and Agami reports were
unchanged. Median native processing on 200 cached inputs was
0.397 → 0.398 ms per document over seven runs. Peak RSS was
4.17 → 4.89 MiB. This excludes OCR and browser execution.

The audit prints count evidence by reference separately from the
field score. On the 197 distinct scans, six quantity-sum matches
aligned with quantity references and one row-count match with a
product-type reference. One additional quantity-sum check was
unmatched due to another fused word box. This is a small regression
sample. Check row count and quantity sum only when they differ.

An offline subtraction experiment used correctly located counts
and exactly one missing parent quantity. Across both engines,
only two of six positive remainders with a checkable quantity at
the price location were correct. Three more positive remainders
had no checkable reference and three were nonpositive. Even a
correct count can cover purchases missing from the table. Keep
this out of inferred quantities.

### Cash between total and change

Against 69f5df64, matching a displaced cash label to a printed
amount equal to total plus change recovered one PP-OCR test cash
field and improved the top-ranked validation total. Overlapping
amount boxes still hid three validation cash fields among total
alternatives. Separating ordered, distinctly labelled rows added
those three. The combined CORD results use 100 scans per split.

| Split | OCR | Correct fields | Complete groups | Unmatched | Clean |
|---|---|---:|---:|---:|---:|
| Validation | Vision | 891 → 892 | 122 | 110 | 19 → 20 |
| Validation | PP-OCR | 964 → 967 | 128 | 120 → 119 | 24 → 25 |
| Test | Vision | 877 | 107 | 225 | 15 |
| Test | PP-OCR | 956 → 957 | 116 | 204 | 19 |

The four additional cash matches survived scan deduplication.
No correct reference or group was lost in the twelve receipt
replays. Purchase cell values stayed unchanged. SROIE gained
17 cash predictions across the two engines, outside its scored
fields. Nordic values and the 200 Agami statement reports were
unchanged. Treat the revisited splits as regression evidence.

The native Rust runner took 0.406 → 0.410 ms per cached receipt
over seven alternating runs on 200 validation inputs. Peak RSS
was 5.05 → 4.88 MiB. This excludes OCR and browser execution.

### Four digits next to a payment label

Compared with e2fedbbc, the first pass recovered five payment
matches by requiring a second printed price in the total column
equal to the nearby payable. Some OCR runs missed that price
and left the suffix as another payment. Grouping those readings
by the shared label across runs retained the suffix as an
alternative. The SDK tests also cover split tenders, competing
prices, disagreement, position and missing same-run evidence.

| CORD split | OCR | Correct fields | Complete groups | Unmatched | Clean |
|---|---|---:|---:|---:|---:|
| Validation | Vision | 892 → 894 | 122 | 110 → 108 | 20 |
| Validation | PP-OCR | 967 → 968 | 128 | 119 → 118 | 25 → 26 |
| Test | Vision | 877 → 878 | 107 | 225 → 224 | 15 |
| Test | PP-OCR | 957 → 958 | 116 | 204 → 203 | 19 → 20 |

Each split has 100 scans. Across the 197 distinct scans replayed
through both engines, combined card and wallet matches rose from
36 to 41 and unmatched payments fell from 10 to 5. This is a
small regression sample. No correct reference or purchase group
was lost across 12 replays. Purchase cell values, Nordic values
and the Agami reports for 200 statements stayed unchanged.

Median processing time for the native Rust runner was 0.404 →
0.401 ms per cached receipt over seven alternating runs on 200
validation inputs. Peak RSS was 5.05 → 4.13 MiB. This excludes
OCR and browser execution.

### Payment labels fused with four digits

Against 754a49c8, one PP-OCR validation scan had an exact wallet
prefix in one pass and a letter misread as a digit in others.
The exact pass also contained the repeated payment price below
the total. Use that evidence together. A zero change row does
not preclude a card or wallet payment. The zero-change variant
is covered by synthetic tests.

PP-OCR validation improved from 968 to 969 matched fields with
118 extras and 26 clean receipts unchanged. The match survived
scan deduplication. Neither test split gained a field. No prior
reference or group was lost across the 12 replays. Purchase
cell values, Nordic values and the Agami reports for 200
statements stayed unchanged. This is one regression case.

Median native processing time was 0.399 ms per receipt for both
builds on 200 cached validation inputs over seven alternating
runs. Peak RSS was 4.75 → 3.80 MiB. OCR and browser execution
are excluded.

### Purchase description misses with visible text

At 9e265966, group the remaining observed-word and observed-span
description misses on 197 distinct CORD scans after consuming
correct descriptions one to one. For predictions centred inside
the reference box, compare normalized strings. Otherwise check
whether a predicted line total is centred inside a reference
price box for the same group. This measures location only.
A price in the box can still be wrong or attached to another row.

| Evidence at the reference location | Vision | PP-OCR |
|---|---:|---:|
| Description contains extra text | 5 | 5 |
| Description is a shorter substring | 18 | 23 |
| Other description mismatch | 11 | 22 |
| No description, price present | 40 | 28 |
| Neither description nor price present | 49 | 25 |
| No description or usable reference price box | 3 | 3 |

### Short labels and physical ledgers

We tested two filters after indexed lookup. Restricting every key of length
four or less to visually similar substitutions hurt ordinary receipt words.
On CORD test, Vision went from 860 matched fields and 234 extras to 858 and
242. PP-OCR went from 936 and 220 to 936 and 226. Limiting that filter to
uppercase acronyms and short identity and account keys restored both prior
scores. Vision validation gained one match and lost four extras. The
diverse holdout retained 66 labels and 38 linked values. The same test sets
were revisited during iteration. These comparisons are regression evidence,
with no claim of fresh blind validation.

Run `node tools/context/check-ledgers.mjs "$DATA" .cache/all.lex dev` and
repeat with `holdout`. The 20 development and 180 held-out digital statements
are disjoint by SHA-256 but share two layouts. The audit compares absolute
movement and signed balance together, one-to-one within a document. Signed
matches also require the correct direction. It reads cell annotations first
and otherwise tries a strict printed decimal. Missing gold amounts remain
in the denominator. The original counts below ignore order. The additional `samePosition`
check requires the signed movement and balance at the reference index,
or a failed status with matching balance for failed zero or null movements.
`exactSequence` also requires equal row counts. Neither checks dates or
descriptions. After fcc2a3a4, 20/20 development and 175/180 reused holdout
documents matched in sequence (28,839/29,118 holdout positions). The five
incomplete shared-column statements had 11 missing predictions in total.

After 868b0995 the same 180 statements all matched financially, including
257 failed movements. The extended audit (5228145e) uses literal printed
headers to locate the posting and value dates and description for each
transaction. This measures reconstruction, independently of SDK date typing.
Ignoring description whitespace, development matched 3,228/3,231 rows and
17/20 statements. Holdout matched 29,092/29,118 rows and 156/180 statements.
All date pairs matched. The 26 holdout mismatches are printed ellipsized
prefixes, independently confirmed with `pdftotext -raw`. They remain misses.

| Held-out layout | References | Predicted rows | Amount and balance | Also direction | All pairs in document |
|---|---:|---:|---:|---:|---:|
| Separate debit and credit | 14,584 | 14,584 | 14,459 | 14,459 | 19 / 90 |
| Shared amount and direction | 14,534 | 14,523 | 14,397 | 14,397 | 25 / 90 |

Balance-based detection found at least one ledger on all 180 statements.
Printed values gave 22,955 paired matches. Arithmetic and normalization
raised this to 28,696. Checking detached signs against word boxes and
recognizing currency suffixes with a period raised this to 28,835.
Removing repeated watermark lines before grid assembly raised this to
28,856. All numeric matches also had the correct direction. Of 29,107
predicted rows, 251 had blank movement cells. Two facets fell back to root
metadata. Branch phones and branch codes remain missing as scalar fields.

The development PDFs had oversized diagonal lines of five or six words.
The earlier four-word limit missed them. The table builder also assigned
words to ruled cells independently of which lines survived. The shared
furniture pass now records excluded word indices for both grid assembly
and interpretation. It caps extra recurrence searches at two million line
comparisons. The separate raw reading preserves original word IDs.
A controlled OCR test covers repeated horizontal text crossing six body
lines. PDF tests cover marked content, a Form XObject, misleading layer
names, and long repeated diagonal text. Real scan recall remains unmeasured.

The separate failure audit counts a blank movement only when the SDK
marks the row failed and a failed reference has a matching signed balance
and null or zero movement. Each reference can count once. The two layouts
had 125/125 and 126/132 such matches, respectively. All 251 predictions
matched and 233 also had an unchanged preceding balance. These are
within-document matches by value, so duplicate balances can hide row
alignment errors. Combining pairs and failures gives 29,107/29,118 and
175/180 documents with complete bags. The strict numeric metric above
still counts missing amounts as misses. The same holdout has been used
for regression testing across iterations.

Chrome matched native JSON for six standard fixtures and fourteen synthetic
probes including failed transactions and overlapping marks. The 600 OCR
replays measured 2.2 ms median and 3.0 ms p95. The subsequent stress test
reached 25,952,256 bytes of Wasm capacity, unchanged through the PDF
probes. These synthetic browser checks do not measure full corpus throughput.

### Filtering watermark layers before OCR

The synthetic PDF in `test/render/watermark.pdf` draws a white rectangle
over the total and adds a false account number. The clean control blanks
the marked operators without moving the cross-reference table. A second
variant invokes a Form XObject carrying the same group. A third changes
the group name to `Inventory`, which must remain visible.

With pinned PDFium chromium/8076, native Rust and Chrome each produced
byte-identical RGB rasters to their own controls for the first two variants,
both with and without text. The browser test also compared the lossless
PNG supplied to the OCR callback. The ordinary group changed the pixels.
These checks establish rendering behavior on synthetic files. They do
not measure recognition accuracy on scans.

Run `node tools/context/check-watermark-render.mjs "$WASM" "$PDFIUM_WASM_LIB"`
with `CHROME` set and the SDK's Puppeteer dependency installed. The native
pixel test runs under `cfg(pdfium)` in the Rust engine suite. The default
suite also tests seven-byte range reads and a forced fallback to original
bytes on a parallel engine.

### Browser recognition and memory

The reader now stops after page processing. The interpretation module can
also consume that state directly. This retains PDF operator references and
avoids re-running OCR. Both release the input session before serializing.
The resolved document and index append to one output buffer. The
`output: 'utf8'` option transfers a copy of its bytes out of Wasm without
constructing a JavaScript tree. The installed-package test transfers the
buffer, checks detachment and compares the decoded result with object mode.

A live PDFium and Tesseract.js run exposed a common error in the native and
Wasm readers. Scan layout rows duplicated recorded observations and were
reported as PDF text. Excluding layout rows with the OCR source flag
reduced the plain scan from 1,464 words to 732 and the bank statement
from 2,886 to 1,924. The latter retains six runs over three pages. Actual
retries remain separate. The scan regression checks source kinds against
three recorded scans independently of host parity.

The Chrome test in `check-watermark-render.mjs` inserts 32 MiB of unused
space before the cross-reference table. A dedicated worker rendered the
resulting 33,555,668-byte File with 3,148 bytes of synchronous reads,
at most 512 bytes per read. Pixels matched the small control. In a
separate recognition pass over the same layout with an instrumented
source, the parser requested 66,772 bytes and two renders requested
6,296 combined. These are read counts on a deliberately sparse PDF.
A densely populated document can require every byte. The parser caches
fetched chunks, and rendering an async-only source requires a full
PDFium staging buffer. Neither measurement estimates peak process memory.

### First-pass PDF routing

Run `node tools/context/check-raster-plan.mjs` after building the JS
package (on Node 22–24 add `--experimental-wasm-exnref`). The probe
declines render requests and returns no OCR result. It measures routing,
excluding later passes dependent on successful answers.

| Synthetic set | Policy | Pages requesting renders | Render requests | Documents with OCR and no render |
|---|---|---:|---:|---:|
| Digital, 110 PDFs | always | 168/168 | 336 | 0 |
| Digital, 110 PDFs | auto | 7/168 | 14 | 0 |
| Scans, 71 PDFs | always or auto | 0/115 | 0 | 71 |

With `never`, neither set requested rendering or OCR. These results do
not establish accuracy or runtime savings on mixed-content PDFs.

## Captioned amounts and stacked fields after preview.14

Some invoices and statements put the amount in a left column or print a
larger amount directly above its caption. An exact, otherwise unbound
summary key can now use those layouts when the amount has explicit currency
evidence. An adjacent heading cannot supply an amount just because it is
on the right. The downward search visits at most 12 words, checks the
nearest row in the column, and abstains on competing values in that row.
The pass keeps the word range of the amount and links the caption to it.
It introduces no new model or document-sized scratch buffer.

The baseline here is the actual release at `e7e93a32`, rebuilt with its
own runner. It differs from the earlier candidate in this document.
Both arms used the same dictionary and frozen line boxes. No field labels
or locale hints were provided to the runners. Development used 83 documents.
The 28 held-out documents were scored after freezing the changes. They
were used in earlier evaluations, and templates can overlap across splits.

| Split | Correct printed values | Wrong links | Labels | Unmatched labels |
|---|---:|---:|---:|---:|
| Development, release | 136 / 329 | 31 | 238 / 351 | 84 |
| Development, revised | 183 / 329 | 18 | 244 / 351 | 84 |
| Holdout, release | 42 / 111 | 6 | 66 / 117 | 17 |
| Holdout, revised | 61 / 111 | 2 | 71 / 117 | 18 |

A wrong link means a reference with a matching label and at least one
linked value, none correct. Missing links are excluded from that count.
No correct reference was lost on either split. The largest holdout gains
were invoices (20 to 32) and utility bills (7 to 11). Two new incorrect
links on a development utility bill illustrate the risk when the reading
itself contains incorrect digits. These counts measure field links from
frozen readings. They do not measure OCR accuracy or table reconstruction.

To compare two Kin builds without the retired recognizer, supply a directory
per build containing its compiled `runner-bin` and `all.lex`. Compile
`tools/context/receipt_runner.rs` against each build's Rust library as in
`test_sdk.py`. The JSON key `context` denotes the baseline runner.

```sh
node tools/context/compare-documents.mjs "$DATA" - "$BASE" dev "$CANDIDATE"
node tools/context/compare-documents.mjs "$DATA" - "$BASE" holdout "$CANDIDATE"
```

## Digital table diagnostics

Run `bb -cp tools:tools/lib tools/context/table_shapes.clj` with the built
driver, ICDAR 2013 PDFs and imported gold available locally. With OCR off,
both table modes matched 132 of 151 reference tables across 66 PDFs and
predicted 154 tables. Of the matched pairs, 71 had the correct row count,
106 the correct column count and 65 both. The two modes produced identical
JSON on 65 PDFs. On us-003, scored mode improved TEDS from 0.741 to 0.760
while adjacency F1 fell from 0.897 to 0.889.

Two diagnostics keep the original matching fixed. Counting the reference
rows covered by cells and the rightmost occupied column would resolve 14
shape mismatches and introduce two. For example, us-027 includes an empty
leading row. Retain the original scores and review the import conventions
before changing the extractor.

Six matched tables have a long cell spanning the grid at its first or last
row. Treating such text as outside the grid would fix four exact shapes and
lose none in this sample. In us-014 the text includes exhibit titles and
reading notes. The 60-character cutoff is an exploratory diagnostic only.
A reconstruction pass would need to preserve those words, distinguish
captions and notes from genuine spanning data, and re-evaluate headers and
table bounds on independent documents. No runtime table policy changed.

### Numbered captions inside ruled tables

The follow-up pass checks ruled tables with at least four rows and three
columns before choosing headers. A full-width first row needs a recognized
caption keyword, a number and at least four words. Only then can a long,
explicitly marked final note return to paragraph reconstruction. Each
detached cell must match whole unclaimed lines. Ordinary spanning titles
and arbitrary colon-prefixed rows stay in the grid.

Against 92596854 on the same 66 ICDAR development PDFs, exact shapes rose
from 65 to 69 of 132 matched tables and correct row counts from 71 to 75.
Both routing modes retained 106 correct column counts, 154 predictions and
151 references. Across the six changed PDFs, nine additional captions
appeared and the multiset of body words including labels and numbers was
unchanged. Adjacency F1 rose from 0.9546 to 0.9627 on those six PDFs.
TEDS fell from 0.7156 to 0.7132. The decline was concentrated in us-014,
where both reference tables have only a body group and the new grids
identify a header row in each. Keep that discrepancy visible in scoring.

With OCR disabled, JSON remained byte-identical on 110 synthetic PDFs and
six government reports. These checks cover regressions. The positive
cases informed the design and still need independent replication.

For us-014 both reconstructed grids match the reference row by row,
including every cell string in order. The score difference here reflects
the grouping of the first row as a header.

### Paragraphs below partially ruled tables

In eu-004, a later horizontal rule extended two grids across source lines
and surrounding paragraphs. Before inferring columns, check for a run of
single-chunk lines of six or more words. At least two must cover two
thirds of the width. Require a separating rule or a gap of at least one
type size. The three preceding rows must each contain at least three
chunks and lie below the top rule. Counting only body rows prevents the
header binder from consuming the entire body. Allowing two chunks led
to a false positive on a numbered list in DocLayNet dln_00155.
Text outside the shortened grid stays available to paragraph reconstruction.

Compared with 43da20d6, both modes increased exact shapes from 69 to
71 of 132 matched tables across the 66 ICDAR development PDFs. Only
eu-004 changed. Its adjacency F1 rose from 0.9336 to 0.9462 and TEDS
from 0.7151 to 0.7277. Nine previously clipped words returned on page
9, verified against pdftotext. No body words were lost.

The OCR-disabled Rust driver returned byte-identical JSON on the other
2,342 PDFs tested across ICDAR, DocLayNet, Agami bank statements,
government reports and synthetic fixtures. This comparison checks for
unintended changes. Both observed improvements come from one document.

### Section headings before numeric rows

In us-017 and us-018, a short bold heading was folded into the year
below it. Confirm a section candidate when its baseline is more than
1.5 type sizes below the previous row and the surrounding rows each
have at least three chunks, fit the table and start with aligned numeric
keys. Tight spacing still admits a wrapped label. The decision uses no
language or year vocabulary.

Compared with aaceb9c6, eight tables now match the reference body cell
strings in order from the first section onward. Three still split
multi-line column headings across extra rows. Exact shapes increased
from 71 to 76 of 132 matched tables in both modes. The OCR-disabled Rust
comparison found identical JSON on the other 2,341 PDFs and unchanged
body word counts on both changed PDFs. The two reports share a layout,
so these are related development cases.

Across the two reports TEDS rose from 0.9097 to 0.9145 and adjacency F1
fell from 0.9674 to 0.9629. Emon gives the section label the same full
span as its sibling heading. ICDAR places each in column zero alone.
Removing only the Projected spans in a diagnostic copy yielded adjacency
F1 of 0.9729. Keep the consistent section representation and report the
original scores.

### Wrapped column labels and overlapping spans

Resolve a group heading's width before checking the empty cells below
it. Otherwise a heading can grow down one column, then across several
columns already occupied by its children. For whitespace tables, join
tightly stacked fragments over a complete label row only when several
columns agree and the text suggests continuation. Keep numeric tiers,
tagged tables and ruled grids separate from this inference.

Against fd120230, 11 headers in six PDFs previously placed cells outside
the declared column count under HTML placement. All 11 now fit, including
six headers from three government reports. Three tables in us-017 now
also have two header levels instead of four. Across 66 ICDAR PDFs,
exact shapes rose from 76 to 79 of 132 matched tables in both modes.
Among the three changed ICDAR documents adjacency F1 rose from 0.9631
to 0.9660 and TEDS from 0.8751 to 0.8845. In us-035a alone TEDS fell
from 0.7044 to 0.6999. Its age group heading still needs better column
placement. Body word counts were unchanged in all six documents. The
other 2,337 PDFs returned byte-identical JSON with OCR disabled.

### Underline evidence

The inline pass uses the same fused horizontal strokes as tables.
A thin line just below the baseline has to match both ends of a run
of nearby words. Skip box edges, pagination artifacts, rotated lines
and lines already claimed by tables. Work is bounded per page and the
style bit is combined with existing link and font information.

Compared with 451984c7, the OCR-disabled Rust run across 2,343 PDFs
added 111 underline spans in 21 documents, including headings, example
labels and links. Concatenated block text was unchanged. These counts
measure output changes, not precision. The SDK fixture checks positive
and negative vector strokes. A separate live Tesseract check used six
identical lines with alternate occurrences of one word underlined.
Both the PDF and its 216 dpi PNG recovered the three marked words and
left the other three plain. The PNG evidence identified the strokes
as traced rules. This check does not cover skew or degraded scans.

### Signature widgets with OCR disabled

Signature widgets can require document fusion even with OCR level zero.
Keep the text feature rows, page records and geometry until annotation
parsing establishes whether fusion needs them. Previously, 19 of 1,200
PDF Association English PDFs reached font health scoring with an empty
feature arena and failed. With the fix all 19 completed at level zero,
emitted signature nodes and matched the previous level-two body output.
The other 1,181 PDFs, 199 CUAD contracts, 13 IRS forms and the original
2,343 PDFs produced byte-identical level-zero JSON relative to f8f5ee9e.
The SDK test covers both filled and empty signature widgets.

### Outlined sidebars

In addition to shaded regions, the column pass checks for complete frames
with a PDF box edge or a traced vertical stroke. It requires inset lines
of similar heights, a shared margin, and longer body lines on one side.
It skips this additional search above 400 rules per page. The existing
sidebar path produces a note in the document and an aside in HTML.

Checking the frame alone also selected charts and forms. After adding
the prose and geometry checks, three of 3,755 level-zero outputs changed
against a0d4f7ae. In PDF Association documents 2854487 and 3021368 an
outlined notice and a risk legend now appear as sidebars. In the synthetic
columns-uneven case the heading and text share a layout band while the
sidebar remains a note. All three retained the same body word counts.
These examples informed the checks. The live 216 dpi Tesseract smoke
test also recovered the same sidebar in a synthetic PDF and PNG.

### Raster emphasis probe

A 216 dpi rendering of five repeated eight-word sentences per face in
Helvetica, Times and Courier (regular, bold and slanted) returned no word
style flags in 360 OCR words. Within each family the median traced stroke
width was identical across those faces. This small probe leaves raster
weight and slant unresolved. The underline pass makes neither inference.

### Printed writing lines

A short prompt ending in a colon next to a thin horizontal rule can
break a paragraph before reconstruction. This keeps stacked prompts
separate. The field pass then checks the finished label region and the
words across the writing area, including words assigned to other blocks.
Two independent empty areas must occur on the same page. Gaps over
32 pt and up to 48 pt require the starts of the rules to align within
2 pt. Box edges and pagination artifacts are excluded.

The resulting inline field has a name taken from the prompt, type
`text`, source `infer`, and no value. Its region estimates the writing
area from the rule endpoints and label height. HTML draws the line
without creating a control. These estimates do not establish that a
region is free of handwriting or other marks that OCR missed. Documents
with native widgets use the existing widget path exclusively. The pass
caps rule and word comparisons at two million per document, so late
pages in dense files may retain only the prompt text.

The regression comparison against fe5f01a4 at OCR level 0 covered
3,755 PDFs. The new pass emitted 129 inferred fields across 27 PDFs.
One more file changed paragraph boundaries. The comparison found no
changes in body word counts by token, duplicate writing regions or
changed documents containing native fields. These are change counts.
The sample includes development examples and lacks blank-field ground
truth. A separate 216 dpi PNG and its source PDF both yielded the same
three blanks and retained a fourth, filled answer as text.

### Contact patterns without labels

Compared with bb04155e, using the full dictionary and OCR level 0,
250 PDF Association English web documents and 200 DocLayNet PDFs
with no locale hint gained 133 email occurrences and one international
phone occurrence in 44 documents. One email also appeared with a label
elsewhere in the same PDF, at a different source word.

In 199 CUAD contracts with an en-US hint, 44 documents gained 51
mailing addresses, 34 emails, four international phone numbers and
three names supported by matching mailboxes. Both comparisons retained
every prior contact role and value. These counts describe additional
candidates on previously used corpora without contact ground truth.
They cannot establish precision or recall. This experiment used a fixed hint.
Production callers should supply locale evidence for each document.

The SDK fixtures check a conflicting locale hint with and without a
printed country, source word indices, identity roles disabled, explicit
labels, a name that does not match its mailbox, and malformed contacts.

### Repeated names and nearby contact details

An exact label with a sufficiently high score can seed a document-wide
name lookup. The interpreter builds this once, using 256 bucket heads
and four integers per eligible observation in a reusable scratch arena.
It verifies every hash hit word by word. A repeat must occupy a separate
run of two to six adjacent words and must have no competing field. The
repeat keeps its own source words, and the annotations include the first
word index of the original observation. Inferred names never seed the
lookup. The chain traversal budget is one million comparisons.

Phone context uses the previous or next aligned line on the same page
and in the same reading run. An account or reference label can block a
phone candidate. A valid local length alone cannot produce a phone
without contact evidence. The calling-code and domestic length tables
use two integers per key. To reproduce the tables, run
`python3 tools/context/phone_lengths.py PhoneNumberMetadata.xml`
on the libphonenumber metadata snapshot whose SHA256 appears in
`kin/semantic.kin`. No runtime data download is needed.

Using cf79e573 as the baseline and the same 199 contracts and 450
general PDFs as above, phone occurrences went from 48 to 63 in contracts
and 32 to 35 in general PDFs. Twelve new occurrences used neighboring
contact evidence. Three contracts yielded a repeated person name. The
comparison also removed placeholders and split two combined phone values.
These are candidate counts without precision or recall ground truth.
With the full dictionary, en-IN hint and OCR disabled, 400 Agami
statements retained all 200 account-number occurrences and emitted zero
phone candidates in both builds. This checks preservation of the previous
results and leaves account recall and missed phones unmeasured.
The local release Rust driver grew from 7,988,672 to 8,004,416 bytes.

### Contact lines and geometry order

The label scan starts at unclaimed number-like runs and looks for an
exact phone prefix. It checks the entire numeric span, including a
possible extension, and stops before unrelated text such as a fax
label. This lets a contact line contain several independent fields.

The PDF geometry experiment sorts references to original horizontal
text lines by vertical midpoint on each page and clusters overlapping
rows. It considers two separated fragments with matching columns on a
nearby row. The Unicode direction of each fragment and the language
hint determine how to orient the pair. The view preserves the original
word ranges. The same layout can be interpreted with different
dictionaries without changing the original observations or links.

In an ablation over 1,049 documents, alignment alone added 2,012
generic links, including unrelated prose columns. Requiring two
distinct exact dictionary roles in the same group cut that to 32.
Parallel blank signature lines still produced false pairs, motivating
the check for competing prompts and placeholders.

Run `python3 tools/context/contact_coverage.py all.lex` from the
repository root with a full dictionary and Poppler installed. The
first 250 PDF Association English web documents in path-hash order
are the development set (`--dev`). The next 950 were held out from
the inline phone changes. The benchmark compares digit strings by
document against a regex applied to Poppler output. It counts each
reference once per document. The sample has been used for earlier
work, and this proxy cannot establish precision or full recall.

Against c412bcfa the combined phone and layout changes raised development
matches from 22/34 to 34/34 and held-out matches from 72/129 to 95/129.
The last development match came from the position pass. With inline
phone handling fixed in both builds, the final geometry pass added nine
generic links in one of the 1,049 comparison files and no other changes
to role, word range, selection or link count. That file gained an
organization and telephone and its street field kept all four words.
The 180 digital statement evaluation cases retained 180/180 correct
account numbers. No reference branch phone appeared as a contiguous
digit string. Transaction-level branch codes do not establish a
document-level branch code.

### Reading order for detached labels

A small baseline offset can put a value ahead of its label in the
document and HTML even when interpretation links the two correctly.
After column and table detection, the paragraph pass checks adjacent
pairs of digital text runs within one fragment. It looks for short
labels, a wide gap and repeated alignment. A trailing colon on both
labels allows an indent of up to one type size. A right-to-left run
on the right can lead a Latin name or number on the left.

This is a linear pass over the fragment's line references with constant
extra storage. It leaves the raw text, source indices and baseline sort
unchanged. It does not create fields or depend on an installed dictionary.
The SDK tests exercise three paint orders, mixed Arabic and Latin,
indented labels and neighboring lines with their own values.

Run `python3 tools/context/field_order.py` with the PDF Association
English corpus installed to check adjacency in document order. These
23 pairs from four development documents were selected during error
analysis. The pass raised matches from 1/23 on 8213fec7 to 23/23.
This checks an exact label followed by a value prefix. It does not
score role assignment, full value boundaries or held-out accuracy.

With OCR disabled, 30 of 3,755 sampled PDFs changed their document
JSON. The changed documents retained the same counts of non-space
characters in body text. This check allows changes in order and
paragraph boundaries and cannot establish that every change is correct.

### Wide gaps in forms

A vertical cut through a form can separate every prompt from its answer.
Before splitting any lines at a proposed cut, the column pass checks
for at least three pairs on matching baselines. Two pairs suffice
when both the prompts and the answers share their starting positions.
Most lines on the prompt side must end in a colon, with at least half
paired. The other side must have fewer
than one prompt per two pairs. This keeps independent checklists apart.
The pass checks the direction of the prompt, so Arabic on the right
can pair with Latin text on the left. It uses constant extra space and
one scan of the page's line references per candidate gap.

Run `python3 tools/context/field_order.py --cuad corpus/layout/cuad`
with Poppler installed. The 311 uppercase-extension contracts were
outside the earlier 3,755-file comparison. Poppler's layout output
supplies candidate rows with a colon and a wide space. The check looks
for each distinct label and value together in normalized body text.
It can count unrelated columns or a repeated occurrence elsewhere.
It cannot establish correct semantic roles or source links.

Against 45038f88, adjacency rose from 421 to 451 of 469 candidates in
124 contracts, with no lost matches. Two contracts inspected to design
the rule contributed 13 gains. Other contracts contributed 17. This
set has now been used for development. Remaining misses include
signatures, short notice blocks and competing prompts. Across the
combined 4,066 PDFs with OCR disabled, 20 changed their document JSON
and all 20 retained the same counts of non-space body characters.

### Short notices and signature blocks

Checking for forms before splitting protects the prose immediately
below short address blocks. A detached prompt can also use the next
intact field as evidence when the label and answer both align.
A signature rule sometimes creates a partial table whose left edge
cuts off a prompt. After trying to widen the grid, the table pass
rejects a candidate that would discard such a prompt on the same
source line. Paragraph reconstruction can then use the original words.

Against 923f630e the contract check rose from 451 to 462 of 469, with
seven gains from the column change and four from signature handling.
No previous match was lost. Among 4,066 PDFs, 15 changed and one
inferred table disappeared. That document recovered two lost “By:”
prompts. The other 14 kept their non-space body character counts.

The seven remaining mismatches include a detached ordinal suffix,
an isolated address, a court caption, three cross-column signature
pairs and a list marker represented as metadata. Keep the proxy
unchanged so results remain comparable. Inspect the source geometry
and structured output before treating a mismatch as missing text.

### Raised ordinals and isolated answers

Some PDFs draw a raised ordinal suffix well before or after the rest
of a line. Before line construction the PDF reader checks up to 256
words in each direction for a unique number that agrees with an
English suffix and fits its position, size and baseline. The original
glyphs remain in stream order. Paragraphs omit the space before a
matched suffix, and the receipt header pass accepts a validated ordinal
before a dictionary month. A separate layout rule allows a numeric
answer to sit slightly higher than a colon-terminated prompt when
there is clear space above and below the row.

Against 70b6d1a6 the contract check moved from 462 to 464 of 469
with no previous match lost. The detached date and delivery address
now match. The five remaining candidates are the court caption,
three cross-column signature pairs and the list marker. The sample
remains a development check. Across the 4,066 PDFs with OCR disabled,
14 document outputs changed. Comparing the 189,839 words in those
files as a multiset preserved page, text, box and operator references.
Word positions in the reading array can change.

### Written calendar dates

Run `python3 tools/context/written_dates.py corpus/layout/cuad` with
Poppler installed. Repeat with `--glob '*.pdf'` for the other group.
The proxy counts distinct English dates per PDF in pdftotext layout
output. It allows one to four horizontal spaces between tokens.
Unbounded whitespace joined a page number to a separate month and year
in a repeating header, yielding dozens of spurious dates. Restricting
the gap also excludes dates that wrap across lines. Emon can reconstruct
those, so additional dates need individual review. The proxy checks
calendar values independently with Python's date constructor. It cannot
establish which date is the invoice date or measure non-English accuracy.

The written parser uses a sorted table of month spellings and a bounded
look behind a likely day. It reuses numeric calendar validation and leaves
numeric order evidence separate. For a raised ordinal, the three adjacent
text runs must be contiguous in the text arena. This lets the parent carry
a single date offset without allocating a second copy of its text. More
complex styling, detached words and dates split across cells can still
prevent a match.

Against 128451b6 the 311 uppercase-extension contracts went from 0 to
822 of 833 proxy matches. All 340 previous temporal records survived.
On the other 199 contracts the final parser matched 513 of 524. There
were 51 and 35 additional dates respectively and no ISO disagreements
on recognized English strings within the proxy grammar. These are
development comparisons. The initial unrestricted-whitespace check on
the second group matched 544 of 558 before the proxy changed.

Of 4,066 digital PDFs, two reconstructed differently. Treating the
closing quote on a numeric token as punctuation removed a false section
in a numbered legislative transcript and kept a bold “April 9 Budget
101 reminder” lead-in together with the following sentence. The release
Rust executable grew by 18,032 bytes on the development machine.

A local timing check alternated the two Rust drivers over four passes
of 32 contracts below 500 KB, with OCR disabled and all shards loaded.
Median end-to-end annotation time was 69.8 ms before and 69.3 ms after.
This includes CLI startup and does not establish a speedup.

After preview.15, recognizing adjacent written dates separated by a
dash and walking past simple styled spans raised the counts to 828/833
and 516/524. The 510 contracts gained 15 temporal records, each with a
matching text slice at the emitted node and offset. No previous records
were lost. Repeated dates and dates absent from the reference account
for the difference between records and distinct reference matches.

### Horizontal rules cutting through paragraphs

An endorsement agreement lost five payment dates. The reading had the
words, but an inferred partial table between two underlines took whole
lines while retaining only the text to the left of its right edge.
After trying the wider grid, reject a partial candidate that still cuts
through consecutive words on two distinct lines. The next upright word
must be on the same line and at most half an em away. Ruled grids and
explicitly tagged tables use separate paths.

In the 4,066-PDF digital check, HTML changed for 89 documents. Comparing
lowercase word triples from individual reading lines against the HTML
text (including list markers, with multiplicity capped by the reading)
gave 793 gains and 19 losses. This is a development proxy. It also counts
reordered equations and caption numbers, and a duplicated sentence can
mask missing text elsewhere in a document. The largest remaining losses
were in mathematical text. The English written-date comparison rose from
516 to 521 of 524 in the lowercase-extension group, with the other group
unchanged at 828 of 833.

### Styled date sources and short numeric tables

Run `python3 tools/context/written_dates.py corpus/layout/cuad --glob '*.[pP][dD][fF]' --sources`.
On the 510 development contracts, 1,352 of 1,357 reference dates matched
with 88 additional dates and no ISO disagreements within the proxy grammar.
All 3,559 temporal records resolved to their text in the exported model.
The proxy still misses two dates recovered via a space before a comma or
the phrase “day of”. A shared-month range, a table with a date split
across three cells, and a paragraph split inside a date remain unresolved.

Two apparent caption losses in the earlier triple comparison were
caption labels moved into metadata. One of those examples also had a
real loss of structure. A heading row and one row of numeric observations
fell below the partial table minimum. Accept this shape as a fallback
with three or more lanes and at least three formatted numbers. Scoring
it like a longer grid displaced rows of a water usage report, so longer
grids take precedence. Across the 4,066 digital fixtures the final HTML
comparison changed one document, recovering two captioned tables with
the same word counts. The mathematical reading-order issues remain open.
