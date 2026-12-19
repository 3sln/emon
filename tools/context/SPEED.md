# Indexed label search

The native experiment visits **every one of 4,153 Emon spans across 111 financial
documents** (largest 267 spans), including repeated words and misses. It normalizes
with ICU NFKC and full case folding, keeps letters and numbers, handles exact matches,
then searches within Levenshtein radius 1 for lengths 4–7 and 2 from 8 characters
on. Shorter strings require an exact hit. The search scores matching senses with
the sparse context rule in VECTORS.md and computes the winning role and cosine.
The document context is precomputed. OCR, candidate generation, index construction,
context inference and serialization are outside the timer.

| Keys | Length buckets + scan | Banded trie | Partition index | Partition bytes |
|---|---:|---:|---:|---:|
| 103 receipt, English and untagged | 0.133 ms | 0.097 ms | 0.064 ms | 4,764 |
| 317 receipt | 0.387 ms | 0.233 ms | 0.065 ms | 16,452 |
| 517 financial | 0.629 ms | 0.319 ms | 0.063 ms | 29,980 |
| 10,000 synthetic stress | 8.440 ms | 0.384 ms | 0.084 ms | 541,280 |

These are the p95 across per-document median times on one arm64 Mac with
clang++ -O3, one warmup and 3 scan or 7 indexed repetitions. At 10,000 keys,
the partition index took 0.96 microseconds per span and 0.287 ms on the slowest
document. It verified 15,112 distances versus 3,434,681 for the length-filtered
bit-parallel scan. Construction took 0.30 ms for just the partitions. Bytes
count populated buckets, links and visitation stamps, excluding unused vector
capacity, the common dictionary and exact map. Synthetic entries are concatenated
real keys, mostly longer than the queries. Adversarial common fragments can cause
linear work. This is a native prototype, not a mobile or generated SDK guarantee.

Split keys into three disjoint pieces (two for shorter keys where only one edit
can match). At least one piece survives unchanged. For each possible key length,
probe the pieces at offsets compatible with the edit budget on both sides.
Hash collisions add candidates. Verify the entire string before accepting.
The trie walks only viable distance bands. Both and the optimized scan must
agree with a scalar dynamic-programming reference on every hit ID and distance
for all spans plus mutations. These guarantees apply to exact-first bounded
search. The previous experiment scoring every key regardless of distance can
return different answers. Speed alone does not establish extraction quality.

Run from tools/context with DATA set to corpus/financial and optionally ICU to
the local ICU prefix. Use a fresh directory for the experimental vocabulary.

```sh
sh run-speed.sh
python3.12 packs.py "$DATA" /tmp/receipts.bin --pack receipts --language sv --language fi
```

The experimental compiler unions selected genre and language records once,
retaining generic financial entries and untagged CORD keys. Inputs include CORD
validation labels and archived training data. Use these files only for local
experiments. The 317-key receipt dictionary is 7,898 bytes versus 15,323 for
finance. The language filter here is experimental and does not guarantee region
coverage. See the SDK pack documentation for the maintained vocabulary.
