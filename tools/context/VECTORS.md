# Can Emon look up a vector instead of running an encoder?

Yes. Use one dictionary key for a normalized phrase and one record per meaning
and context. A record points to a shared role vector and a shared context.
The same word can have several records. A new alias can point to an existing
role without changing a model. An entirely new expression needs some bridge
to the dictionary, such as an OCR variant, edit distance, translation or an
encoder.

For example, a query for a closing balance can use a unit vector along the
closing-balance axis. For each label on the page, build a vector of support
for each role. Compare those vectors to the query by cosine. Keep the absolute
lexical score separately. A poor match with one nonzero coordinate can still
have cosine 1. A production system needs an abstention test before it returns
any value.

## Measured storage

The [source-disjoint evaluation](HELDOUT.md) provides 66 synthetic development
documents and 21 external test documents. Only the 66 supply dictionary entries.
The expansion adds 238 generic training phrases from the legacy language-tagged
subset of current-head-distillation-v1, excluding confusers. These phrases have
no document ID, so their upstream provenance cannot be checked by document hash.
The 54 initially unseen evaluation fields remain unseen.

| Inventory | Keys | Contextual entries | Packed bytes | Gzip | Packed with shared 32D int8 vectors |
|---|---:|---:|---:|---:|---:|
| 6 languages, 7 locale tags | 232 | 319 | 8,109 | 3,396 | 8,941 |
| 17 languages, 24 locale tags | 452 | 556 | 13,999 | 5,855 | 14,863 |

The larger inventory has 27 roles. Giving every entry its own 32-byte vector
instead would cost 31,791 bytes total. The sparse version stores only the
role ID for a unit vector. The packed format has two counts, UTF-8 role and
context tables, length-prefixed normalized keys, and four uint16 fields per
entry (key, role, context, count). A new meaning for an existing key costs
eight bytes plus any new shared definitions. A new 14-byte key with one
meaning adds 24 bytes. At this assumed length 10,000 such keys would take
240,000 bytes plus the shared tables. This is a sizing example, not a
coverage estimate.

The prefix schema is domain, genre, section and locale. Section is a wildcard
throughout because these sources lack gold section annotations. The language
distribution is uneven. These are small financial vocabularies. The numbers
exclude the lookup index, runtime and any models producing context.

## Does the distance help?

The spelling score is one minus normalized Levenshtein distance. Context is
a sparse vector of genre, statement family when applicable, language and
locale. Compare by cosine. Multiply the spelling score by
`1 + 0.15 × (contextSimilarity − 0.25)`. Missing context gets 0.25, a
neutral multiplier. A full match gets 1.1125 and a disjoint match 0.9625.
Take the maximum per role. These constants are experimental. A production
variant can scale the 0.15 by confidence independently for each axis.

Compare two direct lookup representations. The sparse version uses role
coordinates directly. The static 32D version uses a shared signed-byte
vector per role with weight 100 on the role and 50 on related hand-assigned
families. Mix these vectors using the role scores, normalize and compare
against the requested vector. Neither method trains a text encoder.

| Context, expanded inventory | Best role /85 fields | Sparse search /76 queries | Static 32D search /76 queries |
|---|---:|---:|---:|
| Missing | 52 | 53 | 52 |
| Predicted genre and locale | 60 | 61 | 53 |
| Supplied true genre and locale | 61 | 61 | 53 |
| Deliberately wrong genre and language | 51 | 53 | 52 |

The predictions come from two ridge models fit on the 66 documents using
Emon candidate text. Genre and full locale are separate outputs. Each search
asks for a role present in a test document and ranks the supplied printed
labels within that document. Count a unique positive first place only. This
is **not** end-to-end OCR or an absent-field test. With the smaller inventory
predicted context scored 52/85, 61/76 and 52/76 respectively.

All eight additional field-role hits from predicted context were repetitions
of the invoice phrase “Net Worth” moving from net pay to subtotal. Giving
each of the 36 distinct normalized label/role pairs equal weight, accuracy
rose from 47.2% to 50.0% in the expanded inventory. The aggregate gain is
fragile. The two inventories and context variants are paired diagnostics on
previously examined data. A fresh test needs independent templates, missing
fields, unannotated distractors and real sections.

## Are learned models just undertrained?

The earlier low-rank projection did not train on context. Here a linear
projection of character n-grams and context is trained alongside role
prototypes with softmax cross-entropy over scaled cosine similarities.
Alternate full-context and context-free updates. Evaluate decoded int8
weights at steps 10 and 100, using seeds 1, 2 and 3. Report the median
number of correct roles out of 85 with predicted context. Parentheses
show the seed range at 100 updates.

| Buckets × dimensions | Original bytes | 371 examples, 10 → 100 | 609 examples, 10 → 100 |
|---|---:|---:|---:|
| 512 × 16 | 9,768 | 34 → 44 (43–45) | 33 → 44 (43–45) |
| 2,048 × 32 | 67,961 | 37 → 47 (42–52) | 33 → 44 (44–51) |
| 8,192 × 64 | 528,409 | 39 → 44 (44–52) | 38 → 46 (44–47) |

More optimization helped. Neither increasing capacity nor adding the generic
phrases produced a consistent gain. This does not test a pretrained multilingual
encoder, context-rich data at scale or distillation from a stronger teacher.
Keep the sparse dictionary as a baseline. Test learned retrieval on unfamiliar
wording at matched false-positive rates before adding it to the runtime.

## Reproduce

Use the [experiment environment](README.md) with DATA set to the original
corpus/financial directory. No model downloads or SDK changes are required.

```sh
cd tools/context
python3.12 -m unittest
python3.12 vector_table.py "$DATA"
VECLIB_MAXIMUM_THREADS=1 python3.12 learn_context.py "$DATA"
```
