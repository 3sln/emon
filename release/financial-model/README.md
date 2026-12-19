# Financial label embedding

> **Discontinued.** This page is historical. See the [Rust interpretation preview](../../docs/interpretation.md) for the current approach.

The optional financial marks add-ons bundle this 19-dimensional projection.
It uses 77,824 signed weight bytes, 4,096 feature buckets and the existing
`emon-label-embedding/1` format and query cutoffs.

## Fixed-point profile

For `emon-label-embedding/1`, use the largest absolute weight scale as the
common divisor for every scale and bias. A uniform positive factor preserves
cosine before quantization.

- Each normalized scale must be at least `2^-12` (inclusive). This gives the
  Q16 projection headroom below an axis at unit scale. The shipped f19g scales
  have a largest-to-smallest ratio of about 5.2.
- Optional bias defaults to zero. The absolute value of each normalized bias
  must be at most `(2^31 - 1) / 2^24` (inclusive), a symmetric bound of
  127.999999940395355224609375. f19g has no bias.
- Convert normalized scales and biases to signed Q24 with round-to-nearest,
  breaking ties away from zero. A bias with magnitude below half a Q24 step
  rounds to zero. The projection uses Q16 intermediate coordinates and emits
  Q30 unit vectors. An all-zero projection has no unit vector.

A loader rejects values outside these bounds and identifies the offending
manifest field and zero-based axis.

## Provenance

The model (`…-quantized-anchors-ocr-noise-v1`, weights SHA-256 `4debb368…`) is a
warm-start retrain of the previous release (base weights `550f331a…`, from the
corpus study `financial/label-training/financial-sale-time-v1`). The retrain keeps
every earlier training label at its old embedding with a preservation term. It
also preserves about 4,500 unlabeled receipt lines and CJK anchor combinations,
and the guard texts below. On top of that it adds these constraints:

- Seeded OCR-noise variants of English payable, balance and confuser labels, each
  kept near its clean label (noise seed 4242). The generator differs from the one
  used for evaluation.
- Abbreviations (TTL, GRD TTL, TOT, AMT DUE, BAL, BAL DUE, PREV BAL, BAL FWD, SUBTTL, …),
  qualifier and prefix compositions (TOTAL INCL GST, TOTAL (RM), P.O. Total,
  Invoice/Quote/Order Total, Total Amount Due, …), and labels mined from the CORD
  validation and SROIE training splits.
- Hard negatives: tip, total paid, total savings, total items, tax-included captions,
  change, cash tendered and day words.
- Separate previous/opening and new/closing balance sub-roles, in English and
  several other languages.
- Guards: bare "Due", "Due:" and "Due Date" are held at their previous embeddings, and
  the buckets of 營業額合計 are restored from the base after int8 quantization. The
  earlier guard texts are kept as well.

Every string in the held-out label evaluation and in the diverse-documents dev split
was blocked from the new training rows. The study is archived in the corpus as
`financial/label-training/ocr-noise-v1`. It holds the bb builders, the NumPy fit, the
training and eval sets, and `reproduce.sh`, which rebuilds these weights byte for
byte. `manifest.json` pins its inputs by SHA-256.

## Measured results (against the previous release)

- Frozen replays (Blind20, Old39, OCRdev, FI2, FI Evelia): no exact match lost. Old39
  known-wrong totals 10 → 8.
- Diverse documents, dev split, English queries:
  - total 39 found / 4 wrong → 40 / 5; absent-total false marks 5/27 → 6/27
  - new balance 18 / 10 wrong → 18 / 2
  - previous balance 20 / 13 wrong → 20 / 4
  - document date 10 → 12
- Held-out label evaluation, payable-total recall at the .80 cutoff:
  - CORD/SROIE test labels with real OCR noise: 67 / 33% → 73 / 60%
  - synthetic OCR noise: 15% → 54%
  - unseen abbreviations: 53% → 93%
- CJK/German/Chinese caption probes: unchanged (20 correct, 0 false).

Known trade-offs:

- A bare "Due" scores .83 against "Amount Due" (previously .78). That is still above
  the .80 default cutoff.
- Localized-query absent-total false marks rose from 2/13 to 4/13.
- Clean hard-negative false positives for total queries rose from 0 to 3.2%.
- Diverse total wrong marks rose from 4 to 5.
- The bias toward balance sub-roles lowers recall for a few clean balance captions.
- The deck's financial crawl finds 44 of 56 fields, down from 46. Loppusaldo (.89 → .80)
  and 期末余额 (.86 → .81) fall below the demo's own .85 `Closing balance` cutoff. Both
  still pass the default .80 cutoff.

## Usage

The package tags candidate text against the application's include and exclude
terms. Marks can overlap. Use the document structure and neighboring values
when choosing which candidates to extract. OCR and candidate extraction can still
miss printed captions.

The model is distributed under the repository's MIT license.
