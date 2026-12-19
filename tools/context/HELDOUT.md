# Evaluation on held-out documents

The 83/28 split in the first experiment kept documents separate. All four sources
appeared in both partitions. Also, CORD validation supplied the training dictionary
and was reused for threshold selection. Inspection of CORD test errors informed
changes to reconstruction. Treat all those earlier receipt scores as development
results. This follow-up separates the source collections and freezes decisions before
scoring the new receipt collection.

## Source transfer for document and field models

Fit from scratch on **66 synthetic development documents only**. Exclude the other
24 documents from that generator. Evaluate all 21 documents from three different
sources. The harness rejects overlap in IDs, recorded input SHA-256, recorded Model
SHA-256, concatenated candidate text or source collection. Every page and field
of a document stays on its side. This is a retrospective source split. Seventeen
of these 21 documents were used to fit a previous version of the experiment. No
weights or dictionaries from that fit are reused here.

| Test source | Documents | Correct genre | Correct language | Correct field roles, ridge |
|---|---:|---:|---:|---:|
| Agami | 8 | 5 | 8 | 8/16 |
| Bankstatemently | 5 | 5 | 3 | 11/29 |
| Katanaml | 8 | 8 | 8 | 24/40 |
| All | 21 | 18 | 19 | 43/85 |

These documents are invoices and statements. Results say little about receipts or
nonfinancial forms. Language is the language subtag of the annotated locale.
Classification of printed field labels uses the first annotated role. This isolates
role recognition from OCR and value linking. Ten fields have roles absent from fit.

| Method | All 85 | 54 with unseen normalized wording |
|---|---:|---:|
| Edit distance | 36 | 14 |
| Ridge | 43 | 13 |
| 12-dimensional embedding | 36 | 15 |
| Full available rank (26) | 37 | 15 |
| Ridge + 0.25 × 12-dimensional cosine | 43 | 13 |

## Independent receipt test

Fit only on CORD validation labels. Use the two OCR passes, line rules, model sizes,
arithmetic and fixed cutoffs from the prior experiment. No crop retries. Replace the
whole-rupiah parser with a decimal amount parser accepting optional RM, comma groups
and exactly two fractional digits. This is a supplied locale convention. No SROIE
images, labels or predictions were used to train these models or select cutoffs.
This collection has been used elsewhere in the repository.

Process the complete SROIE 2019 test directory. Collapse 361 files to 358 unique
image hashes. Read gold only after predicting all documents. Exclude 21 images
without a single consistent parseable reference total. Score the remaining 337
by exact numeric total. An equal amount from another row can pass because this
test does not require a box. Do not compare directly with CORD's spatial metric.

| Policy | Correct | Wrong | Abstain | Precision when answered | Recall |
|---|---:|---:|---:|---:|---:|
| Exact label | 59 | 13 | 265 | 81.9% | 17.5% |
| Edit ≥ 0.70 | 74 | 18 | 245 | 80.4% | 22.0% |
| Ridge ≥ 0.40 | 114 | 87 | 136 | 56.7% | 33.8% |
| Embedding ≥ 0.85 | 179 | 85 | 73 | 67.8% | 53.1% |

The embedding deserves a candidate retrieval trial. It produces more correct totals
and many more errors than exact or fuzzy matching. Thresholds are on different
scales. These points do not establish a winner at matched precision. Do not retune
on this test or treat similarity as confidence.

## Can the original genre model route receipts?

**No.** The original 83-document fit included just three receipt examples.
Using raw words from the single-block OCR pass, only 1 of 358 unique SROIE
receipts was called a receipt. To check for an input mismatch, repeat with
the same Emon candidate driver hash as the original financial benchmark on
the 40 lowest unique SHA-256 hashes. All 40 had nonempty candidates. The model
called 28 bank statements and 12 invoices, recognizing **0/40 receipts**.
This measures receipt recall only. The driver emitted Tesseract cache warnings
on exit but returned success. The extraction table above supplies the receipt
context explicitly. Routing through this classifier would lose that benefit.
Keep generic extraction active and evaluate a better balanced training set on
new merchants before using genre to enable or suppress rules.

## Reproduce

Use the environment in [README](README.md). DATA is the original corpus/financial,
DRIVER the local emon-rs executable built with Tesseract and TESSDATA its pack path.
The driver SHA-256 was f87a66bff0ddb479982930a12ee41d96e8ec1cb32d8f8609402e36dd3c140a39.

```sh
cd tools/context
cache=$(mktemp -d)
python3.12 -m unittest
python3.12 read.py "$DATA" "$cache" sroie
python3.12 heldout.py "$DATA" "$cache"
python3.12 genre_check.py "$DATA" "$DRIVER" "$TESSDATA"
```

SROIE 2019, Huang et al., ICDAR 2019 Competition on Scanned Receipt OCR and
Information Extraction, via the [dataset mirror](https://huggingface.co/datasets/jsdnrs/ICDAR2019-SROIE).
All images, annotations and OCR caches remain local.

## Is the classifier worth more than a lookup table?

Run `python3.12 lookup.py "$DATA"`. Normalize with NFKC and case folding and keep
alphanumeric characters. For a key with multiple training roles, store the most
frequent, breaking ties by first occurrence. Compare exact lookup, nearest edit on
that same table and the original 2,048-bucket ridge classifier. Both approximate
methods must choose a role. This measures generalization on printed labels, with
no neighboring content. Unseen means the normalized key is absent from training.

| Split | Seen, all three | Unseen, ridge | Unseen, nearest edit | Unseen, exact lookup |
|---|---:|---:|---:|---:|
| Original 83/28 | 89/92 | 21/59 | 20/59 | 59 abstentions |
| Source-disjoint 66/21 | 30/31 | 13/54 | 14/54 | 54 abstentions |

On the second split nine unseen examples had roles missing from training. Even
among the other 45, ridge gets 13 right. Counting each distinct unseen key/role
pair once gives 6/26. Ridge and nearest edit share 12 correct answers. Ridge
alone gets one more, nearest edit alone two. The previous edit baseline operated
on all training entries. Resolving the six ambiguous keys before matching raises
its seen score from 22 to 30, explaining the earlier apparent ridge advantage.

| Training set | Keys | Compact UTF-8 JSON map | Ridge int8 | Gzip map / ridge |
|---|---:|---:|---:|---:|
| Original | 254 | 7,294 B | 70,248 B | 2,230 / 39,335 B |
| Synthetic only | 232 | 6,535 B | 53,710 B | 2,012 / 29,120 B |

These are stored payload sizes, excluding code and runtime allocations. The
classifier learns spelling patterns, but it has no way to compare the dates
in “Balance as of 01.05.2025” and “Balance as of 31.05.2025” with the statement
period. It calls both closing balances. Prefer direct lookup for known labels,
use fuzzy matches to suggest alternatives and require independent context to
resolve ambiguity. A classifier using those other features is a separate experiment.
