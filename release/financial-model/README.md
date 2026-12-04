# Financial label embedding

This projection is bundled by the optional financial marks add-ons.
It uses 81,920 signed weight bytes and a 2,039-byte manifest.

The corpus study `financial/label-training/absolute-cosine-financial-v1`
contains the exact annotated training rows, trainer, calibrated benchmark
settings, and replay results for this `base-related` model. These two files
match that artifact byte for byte.

The package tags candidate text against the application's include and exclude
terms. Marks can overlap. Use the document structure and neighboring values
when choosing which candidates to extract. The preview was evaluated on
receipts, and localized short labels and OCR-corrupted inputs still have
coverage gaps.

The model is distributed under the repository's MIT license.
