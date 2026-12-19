# How much context fits on device?

[Layered SDK replay results and profiling](SDK.md) cover the implementation and a consumer-supplied shard.

[Contextual dictionary sizes and vector retrieval experiments](VECTORS.md)
**Update** — See the [held-out evaluation](HELDOUT.md) for source transfer and independent receipt results. The original genre classifier failed the receipt routing check. Treat the CORD results below as development evidence.
Exploratory experiment on c5c16b28. **Try small classifiers as hints and explicit receipt
rules for recovery. Keep the embedding out of the default path for now.** None of the
variants here is ready to extract an unattended financial total. The experiment is Python
research tooling. It changes no Kin code, SDK behavior, packages or default OCR requests.

## Can small models recognize the context?

I trained on the 83 development documents in `label-training/diverse-documents-v1/frozen`
and evaluated on the 28 held-out documents. The source collection is largely generated
financial material, with related templates across splits. The only inputs to the document
models were text candidates from saved Emon conversions. All sizes are serialized bytes,
including labels, scales and header. Predictions use the decoded int8 weights. These figures
exclude the inference code, working memory, NumPy and OCR.

| Task | Classifier bytes | Correct | Majority class | Highest-margin half |
|---|---:|---:|---:|---:|
| Language part of locale | 32,851 | 27/28 | 9/28 | 14/14 |
| Financial document type | 37,042 | 21/28 | 9/28 | 13/14 |

Both use signed hashed character 2–4 grams, square-root counts, unit normalization and
ridge regression. A margin ranks examples here. It is not a probability or a deployable
cutoff. The document model recognized 9/9 invoices and 6/7 bank statements, but called
both purchase orders invoices, both payslips bank statements and the single receipt a
quote. Weighting the first three candidates more heavily dropped accuracy to 19/28.
With invoices excluded from training, their median margin was still 0.26 against 0.31
across all original predictions. A confident misroute is plausible.

This tests language, not region, script, numeric convention or mixed-language detection.
No nonfinancial controls were in the document benchmark. The receipt experiment below
assumes a receipt was already identified. **Do not chain the two blindly.**

### What do embeddings buy?

I isolated the role decision by giving each method the printed label from each annotated
field. The target is the first listed role. The deletion challenge removes the middle
normalized character. The unseen column includes 59 fields whose normalized surface never
occurred in training. The final column allows only roles observed in the predicted genre.

| Method | Bytes | Printed /151 | Unseen /59 | Deletion /151 | Printed with genre /151 |
|---|---:|---:|---:|---:|---:|
| Nearest normalized edit distance | 8,420 | 106 | 20 | 102 | 107 |
| Ridge | 70,248 | 110 | 21 | 103 | 109 |
| 12-dimensional embedding | 25,561 | 65 | 10 | 51 | 92 |
| 32-dimensional embedding | 67,361 | 85 | 10 | 79 | 101 |
| Ridge + 0.25 × 12-dimensional cosine | 95,809 | 109 | 20 | 104 | 108 |

The embedding learns a projection by decomposing normalized role means over the same
subword features and compares projected phrases to learned role prototypes by cosine.
This is a small supervised similarity model, distinct from the shipped financial model.
It has no external multilingual pretraining. The results give no reason to spend the
additional bytes on this approach. They do not rule out a distilled multilingual encoder.
Neither the classifier nor the dictionary transfers reliably to new wording. Hard genre
filtering fixed one ridge prediction and broke two. Use a soft prior with an unknown option.

## Can context repair real OCR?

I ran Tesseract twice on each of 200 CORD v2 images, using English single-block and
sparse modes. The 100 validation images supply the receipt lexicon and training labels.
The 100 test images supply the evaluation. Nine test documents lacked a scorable
`total.total_price` under the whole-rupiah parser. The other 91 count even when OCR
returned nothing useful. A hit requires the exact numeric value and the center of the
amount token (last token for a join) inside the annotated amount box. This avoids credit
for an equal subtotal or cash amount elsewhere. The metric ignores separator spelling
and does not verify the full label span. No gold regions go to OCR or inference.

| Test policy | Correct | Wrong | Abstained |
|---|---:|---:|---:|
| Both passes, geometric rows, exact label | 22 | 4 | 65 |
| Single block only, geometric rows, fuzzy label | 21 | 5 | 65 |
| Both passes, geometric rows, fuzzy label | 29 | 6 | 56 |
| Preserve block lines, ignore trailing nondigit noise, join split thousands | 32 | 3 | 56 |
| Also arbitrate with arithmetic | 33 | 2 | 56 |
| Also retry a predicted value crop when missing | 34 | 2 | 55 |

The fuzzy cutoff is 0.70 on one minus normalized Levenshtein distance. On test, only 39/91
had a correct single parsed word at the right place in either full-page read. The line
candidate set contained 38/91, including joins, before role scoring. The two sets can
differ. The biggest remaining opportunity is better readings and amount parsing.

* **CORD test 10** has 47,000 and 17,000 at the same location. Cash 20,000 less change
  3,000 selects 17,000. Higher OCR confidence also gets this case. Selecting solely by
  confidence among accepted alternatives lost two correct validation answers and gained none.
* **Test 61** has 24, and 500 in two adjacent words. Preserving both references lets the
  receipt parser read 24,500 without changing either word.
* **Test 14** has a readable TOTAL label. A grayscale enlarged crop of the right side
  recovered 281,435. Only one additional test hit came from 20 candidate crop requests
  on scorable abstentions. A general retry policy is expensive for this yield.
* **Test 2**, related to issue 55, recovers 28,000 from TOTAL SAbeS. The item count is
  still missing and the change reading is bad. This is Tesseract on the corpus PNG,
  not a reproduction of the reported PP-OCR conversion.

Arithmetic compares cash less positive change and subtotal plus tax and service less
discount. Missing components are provisionally zero. Rounding, inclusive tax, split
payments, tips and missed lines make that unsafe as a source of truth. Service is not
automatically a tip. Only select a spatially corresponding observed alternative when
available equations agree. Never write the computed number into the reading.

Of 12 test totals with a check, eight agreed after arbitration and **four disagreed**.
In a stress test on all 32 initially correct answers, I changed the leading digit of
the primary value and kept the original as a challenger. Arithmetic restored 7/32.
This estimates coverage under injected damage. One real change is too little to
establish a unique benefit over confidence. The retry output can still contain
contradictory supporting fields. Treat the checks as diagnostics too.

### Same development error budget

I also chose each label threshold for maximum correct line-based extractions with at
most eight wrong on validation, before arithmetic or retries. Validation supplies the
lexicon itself, so this comparison is optimistic. The test error counts need not match.

| Receipt method | Bytes | Threshold | Validation right/wrong | Test right/wrong |
|---|---:|---:|---:|---:|
| Edit dictionary | 1,570 | 0.60 | 40/8 | 33/7 |
| Ridge | 9,340 | 0.433 | 41/8 | 32/5 |
| 6-dimensional embedding | 6,334 | 0.986 | 36/8 | 29/4 |

The line policy was developed after inspecting test errors, including 10 and 61.
Treat these numbers as development evidence. Before adoption, freeze the rules, use
new merchant groups, multiple engines and currencies, include ordinary forms and prose,
and compare precision at matched coverage. Track wrong confident outputs, changes that
damage good readings, section and role accuracy, device latency and memory. In particular
measure retrieval of missing values before increasing model capacity.

## Reproduce

Use a fresh cache for any change of image, engine, language pack or crop policy.
The scripts use local corpus paths and do not fetch data. The cache, JSON and HTML
contain receipt text. Keep them out of version control. Tested with Python 3.12,
NumPy 1.26.4, ImageMagick 7.1.1-33 and Tesseract 5.5.3 with eng.traineddata SHA-256
`7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2`.

```sh
# From the experimental worktree, with DATA pointing to the original corpus/financial.
cd tools/context
work=$(mktemp -d)
python3.12 -m unittest -v
python3.12 tiny.py "$DATA"
python3.12 read.py "$DATA" "$work/cache"
python3.12 receipt.py "$DATA" "$work/cache" "$work/base"
python3.12 retry.py "$DATA" "$work/cache"
python3.12 audit.py "$DATA" "$work/cache" "$work/retry"
```

The retry script precomputes possible requests on all pages for replay. The audit only
uses them on abstentions. Its request count is the simulated on-demand cost. The base
report counts right and wrong before arbitration, then reports gains and losses.
Inspect `test-cord_00010.json` and `.html` in the output folders for examples. JSON
retains both page readings, accepted alternatives, selected rows and arithmetic checks.
HTML is a convenience view of those rows. Neither output is a proposed wire format.

Data attribution: [CORD v2, NAVER CLOVA](https://huggingface.co/datasets/naver-clova-ix/cord-v2),
CC BY 4.0. Inputs were OCRed and selected crops enlarged and converted to grayscale.
See the local diverse-documents-v1 README for financial benchmark provenance.
