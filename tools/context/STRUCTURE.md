# Does interpretation change the reconstructed document?

## Captions are not products · D1167

Purchase rows whose description ends in a colon were captions with the
value beside them read as a price: “Amount:”, “Tax Rate:(9.00%):”,
“CLIENT ID:”, “Fax:”, “Table A.2:”. None of the 516 CORD gold products
ends in a colon, and all 27 predicted items that did were captions. Such
an item is dropped before the basket is matched, so the caption keeps
its own role and its row is no longer reported as a broken purchase.

## Rejecting numbers that are not prices · D1165

The audit's multipart and outside-row reports exposed interpretations
that the document could never honestly reflect. A street address, a
phone line or a VAT number became a one-row purchase table, with a
postal code or a registration number as the price. Feeding these back
into the reconstruction would make it worse, so remove them first.

A zero-padded integer of four or more digits is never a price. When at
least two other products print cents, a bare integer of four or more
digits is not a price if it lies more than five of its own line heights
from every cents price on its page. A product beside the priced rows
stays: its decimal point may simply be missing, as in “MILANESE 1300”.

Two caption guards complete it. A fuzzy service-charge caption needs one
readable amount (the merchant “CLOUDTECH SERVICES” in bank ledgers glued
“CR” and two cells into one value). A count needs digits: a “Qty” column
heading followed by more headings is not a count, and on the synthetic
invoice that false count blocked the whole basket.

Across 935 records 27 changed. Purchase tables 630 → 616, rows outside
document rows 266 → 246, unbound fields 107 → 103, multipart fields
225 → 220. 27 junk rows were removed and nine real products appeared:
five on the synthetic invoice, three on sg-050 and one on a SROIE
recording. Two real products with misread prices on issue 37 were lost
(“PRES G R DAHATA 1006” and “FIAMBRE PÁ PD 2006”, unit price 232). The
three general-layout records that changed lost a ZIP code row and two
contract headings. Payment scores are unchanged.

## Restoring payment sources · D1164

A repeated literal amount can fill an empty spot beside its printed
label. Require the primary OCR run and another pass to agree on the
same box, no overlapping rival, the exact label and vacant space. This
restored “50000” beside “Tunai” on CORD test 9 and two printed zeros
on tests 82 and 99. A damaged currency prefix (“R+”) now binds to its
own printed block when the two-letter marker and every digit agree.
This linked the total on test 21. Never discard digits or change the
selected value.

Across 935 records only those four changed. Unbound fields 111 → 107.
Remaining correct but unlinked payments: totals on tests 23, 56 and 58
and validations 64 and 73, change on test 9 and validation 56, and
cash on validation 7. Test 56 is a split amount (“• 8.” and “999”)
recorded as a multipart field. Test 23 has an empty TOTAL value cell.

## Recovering the adjacent field label · D1163

When the value already belongs to a cell or paragraph, check its
immediately preceding sibling of the same kind. Require every label
word center inside the single printed region and aligned with the
value to its right. Reject competing word owners. Compare the entire
block with the label after normalizing case, spacing and punctuation.
Require four normalized characters. Allow one edit only when both
forms have at least five letters and consist solely of a–z.

In the synthetic statement the first-page label “Account holder” and
the following paragraph both contain “Account”. The full label removes
the ambiguity. Receipt examples include “CASHIDR” beside “CASH IDR”
and “SUBTOTAL” beside “SUETOTAL”. The field keeps its chosen reading.
The link names the block that contains the printed evidence.

Reran the 34 live scans with missing labels and all 733 offline
records. Reused 168 live results without missing labels. Exactly 15
label links changed across 935 records, with no other JSON changes.
Nine are same-row fields. Pin all 15, including six issue recordings.

### Remaining payment sources

The CORD scorer now lists correct amounts without verified document
sources under `unlinkedMatches`. Six totals, three cash payments and
three change values still lack links. On test 9, both printed labels
survive but no separate amount block overlaps either selected source.
On test 21 and validation 73 the right amount is visible with a
damaged currency prefix or a bullet. These need different repairs.
Avoid binding by numeric similarity alone. On validation 64 the exact
amount appears elsewhere and the selected location says “20,0.00”.

## Labels on continued tables · D1162

Of 242 missing label links after D1161, 152 came from one synthetic
three-page statement. The table has one visible header. Its repeated
copies on pages two and three are recorded as dropped rows. Preserve
those copies and the local reading ranges for location queries. The
field's `labelNode` identifies the visible column heading, which can
be on an earlier page. The amount's `sourceNode` stays on its own page.

Require a single dropped header at the label center, a body cell below
it on the same page and an exact single-word heading in the same table.
Matching both column edges restored 115 links. For 37 debits the left
divider moved 4.52 points. Allow at most the printed label height of
movement on one side, with the opposite edge fixed and the label center
inside both column intervals. Reject ambiguous copies and broad spans.

Across 935 records, 934 results were byte-identical. Only the 152
label references changed in the remaining result. Reran 733 offline
records and reused 202 live scans after checking that none had both
a missing label and a dropped repeated header. The increase in
cross-row field links is entirely within header-to-body links.
This measures one layout. At D1162 the first-page account holder was
ambiguous because overlapping paragraphs both contain “Account”. D1163 resolves it.

## Restoring word and caption links · D1161

Match source words using the same NFC, ligature and radical folds as
the reconstructed text. Leave the reading and its word ranges alone.
For example, the English receipt keeps the original “mufﬁn” spelling
as evidence for “muffin”. Six PDFs exercise Chinese, Japanese, Spanish
and English captions, dates, a subtotal and an address.

A price pass can introduce a typo. For short purchase lists, switch
the entire caption to the primary reading only when the same printed
price agrees and a separate view corroborates the caption at the same
location. Require comparable confidence and distinct geometry for
the disputed word. An equally strong rival blocks the switch. Restrict
differences to two edits in one alphabetic word with matching ends
and at least six matching letters elsewhere. A near match can bind to
an existing cell only with an anchored word, all word centers inside
the cell and the aligned price to its right.

CORD test 38 and validation 59 show the same purchase. Both now read
“1 | Hotplate Tahu | 58,000”, with all nine quantities and descriptions
attached to their own rows. This is one distinct spelling correction.
Across 935 records, intact pairs rose from 826 to 833, complete tables
from 309 to 312 and matched reference rows from 342 to 344.
Correct separate counts rose from 74 to 76. No lost pairs or payment
score changes. Reran 200 live receipts, 598 PDF inputs and 135 issue
outputs. The two scanned statements were rerun for the binding change
and reused for the caption vote.

## Reuniting split OCR table rows · D1160

The 935-record audit found 18 adjacent pairs of OCR rows with at
least 70% vertical overlap relative to the shorter row and no column
filled twice. Geometry alone would join feedback captions to a service
charge and a total. Require the same semantic purchase to supply
evidence on both sides of the split. Preserve column boundaries and
the original nonempty cells. Reject headers, spans, competing text,
nested content and ambiguous overlapping proposals.

A separate case has wrapped product names, prices, and a middle
quantity column. Require the whole two-column grid to agree with
the purchase list, at least two isolated printed counts, aligned
source digits for every row and a clear horizontal gap. Rebuild
three columns with the original word boxes for counts. On CORD
validation 40 this restores the first missing glyph and moves two
standalone digits without losing either region of the wrapped names.

Seven CORD scans and one Portuguese issue recording changed. Reran
22 live candidates, PDFs and issue transcripts, reusing the remaining
180 live records. No semantic purchase values changed. The only
change to the indexed context was the node ID of a date after row
compaction. Verify it against the document text. Split rows 32 → 24,
misplaced counts 21 → 17, intact pairs 822 → 826, strict rows
33,342 → 33,349, complete tables 308 → 309. Correct quantities
in separate cells rose from 68 to 74 on eligible CORD matches.
Two more rows have a shared caption cell.

A physical merge does not guarantee a source binding. The two
readings of Hotplate Tahu still disagree on the final word, so
the price is now on the right row but the interpreted name and
recovered quantity remain unbound at D1160. D1161 closes this gap.

## Decimal quantities and mixed reading order · D1159

A restaurant receipt printed four leading 1.00 quantities. PP-OCR
assigned table 96 to the first product and missed the last purchase.
ML Kit separated the prices from their names, splitting one quantity
into 1 and 00 on another pass. Both engines supplied enough geometry
to check the columns. The four prices 20, 19, 14 and 24 sum to the
selected subtotal of 77.

Require three existing decimal prefixes immediately before names,
at least two ones, aligned price and quantity columns, and exact
agreement with a single selected subtotal. An aligned existing
quantity vetoes replacement. A split reading needs corroboration
from a whole decimal at the same position. Permit one final
contiguous item just before the subtotal. Reject a selected total
inside the basket. An alternative subtotal on the final price no
longer splits a verified basket into separate tables.

For a sequence of OCR paragraphs, the price can precede or follow
the caption. Require adjacent pairs with no skipped blocks, one
parent, matching numeric values and source geometry. Reuse the
table builder and rebind only after model validation. The two
columns keep the quantity with the caption. The source text is
preserved, including the ML Kit spelling 01ive.

Across 935 records, 817 → 822 intact pairs and 494 → 502 quantities
on the description row. Displaced quantities fell from 22 to 21.
Six more rows share a caption cell, with strict rows unchanged.
Only the two recordings of this one receipt changed. The comparison
reran PDFs and issue transcripts, reusing 202 live OCR results with
no matching subtotal and decimal unit-price pattern. This is a
regression case, not an independent accuracy estimate.

## Keeping contact fields out of receipt tables · D1158

A postal code, phone fragment or customer ID can look like a price.
After field selection, discard a candidate purchase when a selected
phone or customer ID owns its entire single-word price of three to
nine digits. For an address, require the description to be inside
that same field too. Skip lists over 256 items. Run this before
quantity assignment and table reconstruction. Address overlap alone
would remove real products from CORD test 99.

Of 935 records, 11 changed. The 13 removed purchases comprised
eight postal codes, four phone fragments and one customer ID.
The affected documents retained 54 other purchase rows with
identical cell values and sources. All 137 surviving cell bindings
retain their node kind, text, row text and binding status. Compare
by source ranges because table and row IDs can change. Outside-grid
rows dropped from 281 to 268. The 817 intact pairs, 308 complete
tables, 4,708 fields and all scored CORD quantities held steady.
The comparison reran PDFs, issue transcripts and the two live scans
with both a qualifying field and a semantic table.

Open cases include merchant and driver IDs without selected fields,
which can still look like purchases. D1159 addresses the separate
restaurant table number and decimal prefix issue.

## Recovering partial quantity columns · D1157

A narrow crop can remove the context OCR needs for isolated digits.
In a development probe with reference geometry, a width of three
mean digit heights recovered 3 of 40 missing quantities. Twelve
heights reached 22 but also turned a one into a seven. The shipped
planner uses only primary OCR geometry, includes part of the names
and limits the request to one multiline crop. See
[OCR provider behavior](../../docs/interpretation.md).

Require a unique, ordered column of digits for the entire basket
and agreement with existing counts and any printed item count.
Keep the original grid until price and description repairs finish.
An earlier order lost ten description–price pairs on one scan.
Fill verified empty cells or prefix exact two-column captions.
Keep uncertain bindings explicit.

Across 935 records, 817 intact name–price pairs and 308 complete
tables remain. On 263 eligible CORD matches, printed quantities
increase from 223 to 240 correct, with seven more inferred correctly
and zero scored errors. Four development scans represent three
distinct receipts. Only crop evidence changed in six more scans.
The final rerun covers all 17 CORD scans with crop evidence from
the full sweep, reusing the other outputs.

The placement audit compares quantity and description independently
of price. Of 774 observed quantities, 494 share a row with the name
(including 176 in the name cell), 22 occupy another row, and 258
lack a physical row or cell for one or both values. Correct printed
counts sharing the name's row rose from 129 to 144. This measures
binding, not text fidelity. Strict rows fell by seven net, from
33,349 to 33,342. Seven additional counts share a caption, and
two more rows have at least one unbound cell. No existing pairs
were lost. Split quantities and merged descriptions still need work.

## Grounding inferred quantities in the document · D1156

A row may have no quantity glyph. Preserve the arithmetic hint on
the description metadata and in the index row annotations. This also
covers all 21 existing unit-price hints in the 935-document audit.
Neither method manufactures a cell or an OCR region.

When a receipt's prices balance and the footer leaves exactly one
unit per missing row, a single simple basket can suggest those ones.
Exclude modifiers, unit prices, adjustments and ambiguous counts.
Require a matching footer digit in the price pass. CORD validation 75
selects the footer in pass 4, but pass 0 saw the same 6 in that box.
This recovers Mango Float. Validation 48 and 92 supply three more.
A conflicting digit vetoes the inference. The footer may count
distinct products, so the annotation remains an estimate.

Across 263 unambiguous CORD count references matched independently on
description and price, printed counts stay at 223 correct and zero
wrong. Correct arithmetic hints rise from three to seven with no
observed errors. The remaining 33 have neither. These are development
examples. Only seven of 25 inferred counts have a reference here.
The audit now reports inferred counts separately and checks that
the description metadata agrees with the row.

Compared 935 outputs with D1155, including fresh OCR on 200 CORD
receipts. After tightening the cross-pass check, reran all 21
documents with selected item counts and a missing purchase quantity.
Seventeen outputs changed. Removing only the new metadata and four
new hints reproduced every previous parsed JSON object. Payment
completion stayed at 137/199, 66/98 and 6/9 across the three suites.

## Bringing observed quantities back into receipt rows · D1155

An interpreted quantity can have an OCR box even when the reconstructed
table has only two columns. A candidate third column needs repeated
aligned counts, or a single observed 1 corroborated by a printed
one-item summary. For a tilted single purchase the price must still
be in the adjacent cell and pass the existing baseline tolerance.
Headers and summaries span the two left columns. A leading I on the
coffee receipt stays an I.

An omitted count must be outside the caption cell, beside the exact
product text and supported by another row in the same OCR pass.
On Singapore 066 this restores four observed digits. The fifth was
already inside the last caption. The new table includes the recovered
boxes and the split line ranges refer to their own slices of text.

For a reconciled multiline basket, check the count and first complete
word before splitting. Keep all remaining words and serving instructions.
A single letter from another OCR pass whose center falls inside the
digit can be an alternative reading of the count. On issue 49 a t in
the same location as 1 previously matched a letter in Spaghetti.
Preserve the link to the quantity if the letter loses that accidental
match. Leave conflicting digits alone.

Validate the proposed document, rebind the sources and verify that
every promoted quantity and the start of its caption point to the
intended cells. Roll back the candidate and the appended text if
any of these checks fail.

Six of 935 documents changed against D1154. Each gained a complete
table. Quantities in their own cells rose from 282 to 294 of 753
counted pairs. The two additional single-item examples are CORD
validation 80 and test 83. No printed words were lost. The four
restored digits on Singapore 066 are the only additions. No product
values or source word ranges changed. CORD recognition remains
223 correct and 40 absent among 263 eligible counts.

## Reused quantity readings · D1154

A second OCR word ID can refer to the same ink. Look for matching
readings from different passes aligned to the same product, with
one assigned to a different baseline. A copy alone cannot tell us
what was on the other row. Change a bare digit only when another
pass puts an independent count immediately before the right name
and the alternatives agree. In CORD validation 20, a second view
places 1 beside TAHU while the 2 belongs to JAMUR. The 1 has an OCR
source but no corresponding printed digit in the reconstructed
paragraph.

A repeated two-digit multiplier right after a name may instead be
part of the name. Require a unique observed count on the left,
supported by two more products in that column. In CORD test 38 and
validation 59 this restores “XLB Org Pork 10x” and the separate
quantity 1. These are two scans of the same purchase. The following
products no longer inherit 10x. This check is independent of genre.

Rejected an earlier rule that discarded repeated digits even when
it had no replacement. Correct CORD counts fell from 220 to 219.
Two Hong Kong photos confirmed three more dropped ones. Preserving
the old values in ambiguous cases leaves some shared source boxes.
Treat those links as uncertain for highlighting or redaction.

Across the 935-document comparison with D1153, five CORD scans
changed. Correct quantities rose from 220/261 to 223/263. Restoring
the full name on two scans added two eligible matches. TAHU changed
from wrong to correct and Sicito Babi from wrong to absent. Among
eligible matches, 40 counts remain missing and none conflict with
the reference. Correct counts in distinct cells rose from 57 to 59.
The two other scans improved source attribution for a modifier and a
soup. The latter still has no direct cell. This is a development
comparison with known cases.

## Quantities in the reconstructed table · D1153

A quantity can be reported after the descriptions or in a separate
crop. Look just to the left of each name on the same printed line.
Require a matching count column on another product in that OCR run,
or an explicit one-item summary for a single purchase. Compare the
offset to each name so a tilted receipt can still qualify. Only
interpret a speck after a single unit between two observed ones in
the same column. Keep the punctuation in the document. The search
stops at 64 purchases or 2,048 OCR words.

A repeated count at the start of a merged cell can become its own
column in a simple two-column whitespace table. The printed count,
space and description must account for the entire cell. Keep all
other captions and summaries spanning the original width. Check the
model and rebind the original OCR sources before accepting a change.

Issue 58 Singapore 018 also has a duplicate reading of the suffix of
“Blanc 1664” as an extra purchase. The other prices must explain the
printed subtotal without that token. A second reading supplies the
trailing zero in 18.90. With a second observation of the missing final
price, the partial table and following paragraphs become three rows
of three cells. The prices 21.90, 18.90 and 21.90 sum to 62.70. The
document keeps the OCR spelling “Parmesan Truffla Fries”.

The audit reports `countedPairs` for interpreted rows with a quantity,
description and line total. `separateCounts` counts those with three
distinct cells in one physical row. These measure reconstruction
given an interpretation. They cannot establish whether the printed
quantity itself was recognized correctly.

For a separate recognition check, match each CORD name and price
first. Score a parseable reference count only if all references for
that pair agree. Of 261 eligible matches, 220 counts are correct
(previously 218), two are wrong and 39 are absent. Correct counts in
separate cells rose from 20 to 57. These are development results on
a subset of products. Full receipt accuracy remains unmeasured.

## Reading prices at the ends of product descriptions · D1152

Some OCR engines return a block of captions and a separate block
of amounts. On a receipt with no payment rows, inspect the first OCR
run for exact subtotal, tax and total captions from the enabled shards.
Require unique aligned two-decimal prices, compatible currency evidence,
a common right edge, and an exact subtotal plus tax equation. This scan
is bounded to 1,024 words across runs, 384 in the first run and 40
positive price probes. Captions can include a qualifier or a currency
marker. The reconstructed definition retains its printed colon.

A second check can recover a missing basket. Sort the aligned prices
above the subtotal by vertical position. Require their full sum to
match the subtotal, a repeated two-word instruction on at least three
product lines and a final explicitly labelled gratuity with quantity
one. A tip suggestion printed after the total cannot enter this
column. If the evidence is incomplete the payment fields stand alone.

Rebuild the table only from contiguous OCR blocks with literal price
nodes and identifiable names. Preserve continuation text, including
dining instructions. A final product mistaken for a numbered heading
can contribute its number when the quantity word independently agrees.
Rebind the document before accepting the table. For a damaged final
word, require at least two preceding words linked to one cell, the
price in its next cell and both final word centres inside the name cell.

Issue 49, blind2 English 00 on ML Kit, supplies the regression example.
The five products sum to 43.90 and the charged gratuity adds 6.59.
The printed subtotal of 50.49 and tax of 2.74 give 53.23. The extra
tip line is blank. Only the juice quantity is linked. Other quantity
marks are absent, fused or detached in the OCR. The printed text still
contains reading errors in the continuation lines and total caption.

## Resolving conflicting receipt captions · D1151

An OCR pass can put a count under TOTAL or pick an internal number
as a price. Compare the competing captions and price positions before
publishing two fields. Keep rejected observations as alternatives.
For two equally priced lines, require independent evidence of the
stacked captions before assigning one to subtotal and one to total.
A signed discount also needs its own matching label and observation.

Short fuzzy tip labels need plausible OCR substitutions and language
support. In particular, FOOD alone cannot establish a Dutch tip.
For Indonesian restaurant tax, require the enabled caption, a printed
rate consistent with the amount, and a separate cash and change pair
that settles the total. Collapse repeated observations of a settlement
only when position, amount and currency agree. Keep the printed price
even when rounding leaves a residual. Validation 95 has a subtotal of
27,272, tax of 2,700 and a total of 30,000. The 28 difference remains.

When a receipt shows category totals, count only the products if
two independent sums agree with a lower printed subtotal on the same
page. Require at least four products with quantities and at least two
single-word categories without quantities or unit prices. Both sums
use extended prices, including prices split over two OCR words. Keep
the printed summaries in the document. Preserve every candidate if
either sum disagrees.

### Reuniting a detached OCR price column

Only consider a leading sidebar of prices with a neighbouring stack
of descriptions and captions. Consume whole OCR paragraphs in order,
including any merged lines, using exact text slices and word centres
inside the source regions. Check both columns against the individual
purchases, subtotal and total. An optional final tender line must
repeat the amount. Apply the new two-column table only if the model
validates and all previously bound words still resolve.

For unlinked product names, check the cell immediately before the
known price. Match the entire cell, allowing ASCII case differences
and an already bound quantity. Require the word centres in the cell
and reject conflicting word links. The original printed spelling and
the selected OCR spelling remain independently available.

### Excluding page references from purchases

A tax guide exposed a second problem. Removing a false tip let
the basket parser reach more of the alphabetical index. On a digital
page from page 12 onward, check for four or more lines ending in
ascending pairs of earlier page numbers. Require both one-digit and
longer final numbers. A receipt title, subtotal or total keeps the
ordinary extraction path available. This guard only suppresses basket
inference. It leaves the document text and the other fields intact.

## Reconciling printed prices and purchase rows · D1150

For a selected price without a source, inspect up to eight alternatives
from its own decision. Require matching captions, field roles and
currencies, and one aligned price word per reading from different
OCR runs. A single digit may differ. Both centres must land in the
same unique OCR leaf and its text must support the alternative.
Keep the original selection, printed text, alternatives and margin.
For example, test 35 links 51,000 to the printed 56,000. Neither
matches the reference of 50,000. Count this as an extraction error.

After assembling the basket, use the final rows to check header
and payment boundaries. A leading phone prefix or split numeric ID
needs two later decimal prices before removal. This covers cases
where recovery treated an ID prefix as a unit price. Exclude exact
total captions followed by a currency unit, including the U/V
confusion in EURO. Suppress an inferred merchant when its entire
source span is the first product description in a multi-row basket.

Issue 58 purchase ticket 675 exercises two OCR engines. Neither
should emit the VAT registration number as tax, treat it as a
purchase, or include the total in the basket. The two engines
recover different products. Several prices and descriptions are
still damaged. No reference accuracy is claimed for these rows.

## Recovering a missing decimal from another OCR run · D1150

On the issue 49 English hamburger receipt, the image has one
price column. Some OCR runs lose decimal points. Use a different
run at the same position only if it supplies the same digits and
prefix with a decimal mark before the last two digits. Never divide
an amount by 100 on the strength of arithmetic alone.

- Tax needs three successive prices in one run. Here 2.00 plus .17
  agrees with the labelled amount due of $2.17.
- Cash needs a nearby amount due and a uniquely labelled change
  amount in the original tender run. Here $3.00 minus $.83 agrees
  with $2.17. An exact first word can support a two-word cash caption.
  Skip the tender repair if a change or another payment method is
  already present.
- Reject conflicting totals or currencies. Bound the search to
  64 proposals and 2,048 words. The winning amounts retain their
  OCR word ranges. The printed values, caption links, competing
  readings and score margins remain available in the resolved model.

A fuzzy cash, change or tax caption also needs a plausible value.
When the value cannot be parsed, reject digitless text and ungrouped
strings of more than ten digits. For fuzzy tax captions, also reject
a short zero-padded number followed by another long digit group. This removes a cashier's name and
two misclassified VAT registration numbers. It does not identify the
registration numbers as tax IDs.

## Price punctuation and source ownership · D1149

The selected OCR amount and the visible amount can use different
punctuation. For example, a German decimal comma may be a period
in the table, or one pass may read a thousands separator as a gap.
Find the source after selection, without changing the numeric decision.

Require all digits, their positions around the separator and any
minus sign to agree. Accept a damaged colon or a space only before
a three-digit group. Reject extra punctuation, missing decimals,
additional words and ambiguous owners. For two OCR words require
both centres in the same table cell. The search only examines
unbound payments and has a shared limit of 65,536 node visits.

## Keeping earlier repairs when a price block splits · D1148

On CORD test 69, OCR missed the tender caption. The printed total
and change surround two right-aligned crop readings. The upper one
matches total. The lower one equals total plus positive change.
Require this exact settlement, one intervening price and the same
page and column. The inferred cash role points to the observed
amount. The empty caption cell preserves the missing evidence.

On validation 70, quantity and description paragraphs precede two
prices that OCR combined. Require the complete basket to reconcile
with subtotal. Keep the physical description even when the selected
OCR reading differs by one letter in a low-confidence paragraph.
The model retains “1 Octa Hot” alongside “Ocha Hot” in metadata.
The second item still reads “Leson Plate” for “Lemon Plate”.

In both layouts the original damaged price survives in the index's
price observations. Rebind the changed paragraphs atomically and
require both new price owners. Carry bindings on untouched nodes
through the node ID map. Recomputing them from text alone lost
earlier repairs to the tax and total on validation 70, causing the
model check to reject a valid purchase table.

## Matching amounts to the right row · D1147

On validation 60 the total and card payment were both 180,000.
Each crop has its own region inside the same merged price block.
Use the two printed captions and require the entire block to agree
with both crop readings before separating the two rows.

On validation 62 a blank total cell sits above a cash cell that
contains a merged number. Require consecutive, aligned crop values,
the printed change just below them, and exact settlement before
replacing the two price cells. The noisy reading `62,00,000` remains
available in the price observations. The original captions are retained.

Some grouped prices occupy two OCR words, such as `56.` and `364`.
Bind both words together only when both centres lie inside the same
OCR cell beside the selected caption and all digits and signs match.
A damaged first glyph on a crop-backed total can also be anchored
when only its punctuation differs and the remaining text is exact.

## A merged payment column and a detached zero · D1146

On CORD validation 46, the first OCR pass combined two payments into
one block in a sidebar. Recovery separated them, but each price also
overlapped the next caption. The old links made the entire cash payment
look like change. The detached zero was present in OCR, outside the
normal caption overlap threshold.

Before field scoring, reconsider these links only for a consecutive
total, cash and change sequence with two crop prices in the same
column. Require equal positive amounts, a matching price immediately
above and a separate, aligned, unclaimed zero. A missing zero, nonzero
change or disagreeing price blocks the repair. The zero retains its own
word index and confidence.

During document feedback, check the selected fields against all three
printed captions and both crop readings against the merged paragraph.
Replace the paragraph and three captions with a two-column table while
keeping the other children in the note. Each amount owns its OCR box.
A failed structural check leaves the semantic result available.

## Wrapped purchase descriptions · D1145

A single contiguous item name sometimes spans two physical rows. On
CORD test 17, “Cheese” had the quantity and price and “Croquette” was
alone on the next row. On validation 40, “Fries” was a paragraph under
the table. The index had the full strings but no single owner for them.

After grid refinement, require two exact OCR fragments in the same
column, a separately bound price on the first row and no other text
on the second. A trailing paragraph must immediately follow the table.
Keep both regions on the surviving cell. Reject a rebuild if model
validation or rebinding fails. The original words remain available.

Test 17 contributes two joins, validation 40 three and validation 41
one. Keep the independent prices on issue 32 even though a predicted
name crosses those rows. Likewise, keep a following heading separate
when the supposed price has no owner on the first row.

## Sloped columns and price fragments · D1144

CORD test 85 has an extra name before the first price, then an extra
price before the subtotal. On this camera angle a price can vertically
overlap the next name. The earlier interpretation assigned the first
amount to the second name, repeated two names and mistook digits of
amounts for quantities. Parts of the physical table were already
correct.

Try the column repair only for a small, simple basket with at least
two repeated name observations from different OCR passes. Require a
consistent subtotal and separate name and price columns from a single
pass. Bound the offset between columns, changes in skew, row spacing,
word count and amount size. A long name can extend into the amount
column when the price spacing also allows a wrap. The count of names
must match the count of prices, both price endpoints must agree with
the earlier basket and the entire sum must balance. Never synthesize
an amount from the residual. A missing quantity needs an established
count column and two agreeing independent readings at that location.

For an OCR grid, check all captions and amounts before changing any
row. Join complementary empty cells and split spanning cells along
the selected source ranges. Retain the physical text, including
`10 1. 000` and `4 1. 000`. The indexed values are `10.000` and
`4.000`. Revalidate the document and all previous word bindings before
committing. The four observed quantities still share cells with their
names, so seven rows satisfy the stricter one-cell-per-value measure.

## Duplicate purchases across OCR passes · D1143

On CORD test 47 the name, quantity and unit price occupy one physical
row. The code and line total occupy the next. One OCR pass paired the
name with the unit price while another paired it with the extension.
Keep the complete name even when one pass reads the numeral inside
the name as a quantity. Require matching word positions and values,
an aligned code below the name, a separate amount column and exact
multiplication. Retain the zero-price bag. Exclude the short header
number only when the coded rows account for the printed total and count.

The document retains both physical rows. The cell metadata on them
shares a semantic row ID. The audit still counts these as splits in
`split` and `goldSplit`. It reports `codedPairs` separately when the two
rows are consecutive siblings, uniquely owned, and have a matching
name, quantity, unit price, code and extension in the printed cells.
`goldCodedPairs` also requires a reference name and price match.

On test 97 a second reading of the same name took the quantity and
rate above the next purchase. Match the next extension arithmetically
and check the column positions. Recover the same pattern earlier in
the receipt. On validation 41 the same name was reused with overlapping
price fragments. Remove that interpretation and retain the document
text. The printed 390,000 is legible but OCR did not supply a reliable
product name on that line. Test 41 is a separate control with two
identical drinks at different vertical positions.

## Separated digits on a total line · D1142

Validation 70 has one reading down the caption column and another
down the prices. A tall competing box spans the subtotal and service
rows. A third reading splits the total into `121` and `798`, with a
count and other unrelated words between them in reading order.

Require four ordered dictionary captions, a consistent column of three
positive amounts and a same-pass pair of digit groups on the total line.
The groups must fit the gap and alignment limits and equal the sum
exactly. Reject conflicting sums. Group these four readings before
considering tall rivals. Retain the rivals as alternatives.

The original grid lost the subtotal caption and merged the service and
tax amounts. Split only a matching pair of literal amounts in weak OCR
cells. Recheck model validity and all previously bound words before
accepting the new rows. Preserve the physical `P$1` and `198` readings.
The selected tax label and payable amount are `PB1` and `121798`.
Check both source ranges in the field metadata, context row and sparse
source list. The intervening words belong to neither range.

## Product names above a price line or before a subtotal · D1141

Test 60 prints a quantity, unit price and line total below each
name. Check that multiplication before accepting either repair.
The first name ends with an unclosed parenthesis and a short
fragment on the following line. Join the contiguous words. When
the exact preceding paragraph survives and the fragment lacks a
node, restore its text and source region there. Another OCR pass
reads the second name's package count as a purchase price. Require
the same preceding word at the same position and identical digits
after the 1 versus opening parenthesis before dropping that rival.

Validation 94 has one purchase, with a quantity of one and a
second line aligned under its name. Use the matching repeated
price and exact subtotal dictionary entry to establish the end of
the name. Keep both paragraphs and link them. Check the sibling
relationship as well as the four source words. Reject unknown
captions, price mismatches and marked modifiers. Neither example
puts the complete name and price in separate cells of one physical
row, so the stricter preservation metric does not increase.

## Wrapped names in column-ordered OCR · D1140

On CORD test 51 the engine reads names and quantities down the left
before returning to the prices on the right. Looking immediately
after the price for a second line misses MEDAN, SEAFOOD and SIRAM.
For this order require consecutive prices in one column, aligned
with the two purchases. The gap from the quantity to the next
description must consist of one aligned line with no intervening
words, numeric price or modifier marker. Preserve the existing
row-ordered path.

Check that the combined name includes both word ranges and excludes
the quantity. Keep the original physical rows. Bind a two-cell name
to the first cell only when the continuation is the first cell of
the next sibling row and the name also starts in the first column.
Audit the continuation node link and keep the table facet on the
physical table. A name that crosses unrelated nodes stays unbound.

## Counts and prices in one receipt word · D1139

Test 92 has an aligned total caption and one word containing
`(Qty=4.00)240.000`. Check the quantity key in the supplied dictionary,
the closing parenthesis, a positive integer quantity and a complete
price suffix. Require a confirmed payment equation. Select both
nonoverlapping scalar ranges. Preserve the full word in one definition
and retain both fields on that node. Test the offsets by slicing its
text and comparing the result with each selected value.

On test 51 the last two apparent purchases are a count with an
unlabelled subtotal and a tax row. The first four prices add to
303,646 and the quantities add to eight. This supports reading
`ITEM5:8` as a count with a damaged final S. Only try the correction
when the original label is unknown and the corrected label has an
exact count key. The 10% rate and the printed 30,365 agree to
the nearest whole currency unit. The next three prices are 334,011,
11 and 334,000. Retain the first as `total_before_rounding` and the
last as the payable. An unexplained difference keeps the original
purchase candidates. The physical receipt table still includes
the summary cells. Its line-item annotation covers four purchases.

One unbound token can keep a line-items facet on the document root.
For a low-confidence description cell, allow a single damaged leading
word if its centre lies inside that cell, at least two following
words match the entire suffix and the price is in a separate cell
of that physical row. Preserve both the printed text and the
alternative description in the metadata.

## Detached quantity captions · D1138

Several OCR readings can agree on a number without placing its
label beside it in reading order. On validation 25 the strongest
reading of seven comes from a different pass than `Total Oty`.
Allow the rounded Q confusion only when the corrected caption is
an enabled count key and the high-confidence number continues
the column below a recognized total. Keep the printed caption,
the edit and the number. There is no second readable seven.

On validation 70 a separate crop reads `Total Qty`. A weak reading
of the product label had claimed both the quantity and part of
the total. Use the exact quantity caption, the independent product
label and the two positions to recover both threes. Keep the
displaced 121 as an alternative on the product field. Recover the
missing quantity in free space beside a unique, low-confidence
caption block. The document keeps the damaged caption text.

The search checks a bounded number of word pairs. Skip statements,
overlapping claims by other roles and conflicting quantities.
The regression checks also cover two abstentions. Test 39 has no
reading of 17. Test 96 has one generic count without a second
caption or other evidence distinguishing products from units.

## Paired product and unit counts · D1137

A receipt can report how many products and how many units were
purchased. After selecting the winning readings, look for exactly
two unambiguous counts on the same page. Require distinct recognized
captions and a shared baseline with separate numbers or two nearby
rows with aligned values. Decline contradictory quantity or row
evidence. The product count must be positive and cannot exceed the
unit count. Preserve a lone `item_count` as originally read.

Test 59 has nine products and 21 units. The quantity label is read
as `Total Dty`. Accept a rounded initial in a longer quantity label
only after the dictionary matched it at one edit, the other label
identifies products and the units exceed the products. Restore the
missing printed nine from its OCR box only if the matching caption
has room beside it. Validation 76 has two products and 11 units.

Test 49 and test 86 show why numeric checks alone are insufficient.
In `TOTAL QTY 2 ITEM 2 PCS`, both counts are two. Require a reading
with both suffixes and both winning values at their respective
positions. Check the text of each indexed node to catch reversal.
Test 90 checks equal counts on separate rows. Validation 70
originally had three selected counts. D1138 resolves the competing
readings using another crop.

## Counts, card payments and subtotals without labels · D1136

A total caption can contain a second field. For a layout such as
`TOTAL (2 items)    120,000`, check that the first word means total
and the caption without the quantity matches an item count key.
Keep the quantity on the term and put the separate price in its
definition. Zero is a valid count. Leave malformed counts and
unknown units alone.

On CORD test 12 the primary reconstruction reads the caption as
`TOTAL 12 itemi`. Keep that text and the alternative total of 12.
The receipt also has a card label, a second price equal to the total
and a zero read twice in the change position. These observations
allow the missing zero to be restored in free space with its source
box. A balanced payment alone cannot supply missing text.

On test 38 and validation 59 the price beside the count has no
caption. Follow consecutive charge rows up from the total, checking
positions and currency in one reading. Only accept a separate
printed amount that reconciles exactly. Both scans show the same
purchase of 561,800 plus 42,135 service and 60,394 tax for 664,329.
The subtotal facet points to the original price. The count retains
its own definition. No subtotal label is invented.

On validation 77 the subtotal node reads `R058000,00`. A reading
with a recognized two-letter currency prefix (`Rp58000,00`) can
bind to it if the first letter and entire numeric suffix including
separators match and the second letter was read as zero.

## Multiword payment labels and damaged currency prefixes · D1135

The receipt shards include English customer cash, change and
included-tax labels and Indonesian tender and change labels.
A tax crop nested inside a longer price can yield a second, smaller
OCR box. Group it with the longer reading when both ends of the
caption agree across passes and the prices align vertically. CORD
test 43 keeps 15,069 as an alternative to the printed 15,000.

A separately read currency can still be part of the reconstructed
price node. Accept an exact numeric suffix with a short currency
prefix matching the local currency. Keep the complete node when
forming label–value pairs. This also covers a Portuguese receipt
where the EUR price preceded its label in reading order.

On validation 82 a second cash caption overlaps the change price.
Require an exact payable and tender, consecutive price positions,
matching currencies and a complete printed settlement. In this
context only, try the letters i and l for up to two trailing OCR
ones in the damaged caption. The result must match a change key
in the supplied dictionary. Keep the displaced cash assignment
as an alternative. The usual reconstruction pass pairs the change
label with the price. On validation 61 the separate 50 adjustment
remains visible and the simple cash equation stays unverified.

On validation 77, OCR read the same two-letter currency prefix
with a trailing zero on both total and change. A separate token
beside cash supplied the currency. Require one aligned reading
with both damaged prefixes, a matching labelled subtotal, and
printed amounts that balance exactly. Require a competing total
and a change reading exceeding cash. Exclude split tenders and
conflicting cash amounts. The selected values start two scalars
into their source words. Keep the previous readings alongside
the selections on the same definition nodes.

## Change readings and tax on an amount due · D1134

When only one OCR reading identifies a change caption, another
reading may still capture the price. On receipts with at most 64
candidate fields, require consistent positive cash and payable
amounts, no card or electronic payment, and matching caption and
price positions. In one reading, require consecutive captions and
prices, matching currencies and a printed change equal to cash
minus the payable. Keep the earlier reading as an alternative.
If neither caption nor price binds directly, require a single
alternative with both cells in the same row, matching geometry
and at most one disputed price digit. Bind both together.

On CORD validation 63 this selects 53,200 beside the damaged
caption and keeps the alternative 55.200. The reconstructed cell
still reads 55,200. On validation 13 the printed change is negative.
Use its magnitude in cash arithmetic and preserve its sign in the
context row and field metadata.

For a separated tax column, accept a labelled amount due as the
upper bound of the calculation when the same reading has no other
total or amount due. Require the same printed evidence as for a
total. Validation 61 now exposes the 750 tax between 7,500 and
8,250. The payable keeps its own role.

## Tied change amounts and missing captions · D1133

After scoring OCR candidates and before accepting repair requests,
check tied change readings. Require a single selected positive cash
payment and one positive total or amount due above change in the
same price column. The candidate must have the same score as the
original pick. Its pass must include the selected amounts beside
consecutive explicit captions in the same currency. Require the
printed change to equal cash minus the payable. A calculated amount
without a matching reading is never a candidate.

Promote the matching reading and retain the earlier choice in
the alternatives. Keep a zero score margin and the conflict flag.
The new winner participates in the ordinary repair pass. CORD
test 49 checks the exported reading, document cell and alternative.

For an unbound single-word caption next to a selected price, allow
one whole matching cell to its left in the same row. Require
horizontal containment and vertical overlap. This handles labels
on sloped scans whose centers fall just outside the cell.

## Intermediate totals and payment sources · D1132

Some receipts have a short total caption followed by a tax caption
and a longer total caption. Treat the first price as a subtotal when
the three printed prices balance in the same currency and OCR pass.
Check the captions and the price column separately. A tilted scan
can have a consistent vertical offset between the two columns.
The rule requires a receipt classification and an enabled subtotal
key. Preserve the words on both total captions. The index supplies
the different roles.

A pair of selected total and cash readings can share one clipped
price block. Replace a prefix ending at a separator only if it matches
the first crop and both crop centers are inside the damaged block.
Both captions must match consecutive paragraphs. Verify that both
prices bind to the new table before committing. The merged reading
and alternate fragments remain available in `index.priceRows`.
This changes the reconstructed text inventory on CORD test 35.

For a selected price with no text source, check the caption's row
past empty cells. A space after a thousands mark can vary between
OCR passes. The same price can also precede trailing text. Keep the
physical text intact. If a digit differs, require a competing reading
in the same decision that already binds to a cell beside the same
caption. Check the role, currency, digit count and position. Only a
unique cell containing the selected word's center can supply the
source. A source link locates the printed evidence. It does not
guarantee that the cell text and the picked interpretation agree.

## Truncated prices and percentages · D1131

One printed payment can become two selected fields when a second
OCR pass stops at a separator. The shorter box shares the left edge
of the full price while its right edge is far away. For subtotal,
total, tax, cash and change, compare the digits before the separator,
the price boxes and the positions of the captions. Keep separate
payments on the same pass distinct. For the new roles require
explicit captions and matching currency evidence.

A different failure occurs when a tax rate becomes a second monetary
value. Look for another pass with the same caption, a matching rate
prefix at the same position, a percent sign and a separate price
farther right. Put both readings into the same decision and penalize
the clipped reading. Preserve it as an alternative, including its
own source and score. A tax label without percentage evidence cannot
trigger the rate rule.

The payment-row check follows each selected facet back to the
document. It verifies both the picked amount and the alternate
reading under the same field ID. These checks cover three clipped
prices and three percentage misreads. The issue replays separately
check two-decimal prices and GST captions.

## Item counts, repeated prices and tax columns · D1130

When cash minus change verifies a printed total, check for a separate
price beside an exact item-count caption on the preceding line. The
vertical distance between the two prices must agree with the distance
between the captions. Require a unique unused price, a matching amount,
a compatible currency and an enabled subtotal key. Leave the inferred
subtotal unlabelled. A single price cannot serve both roles.

A tall price band sometimes contains two rows with no clear gap.
Keep a viable crop plan unchanged. If the normal plan would discard
its only crop, try dividing a band at least 1.5 times the reference
height. Both halves must fall inside suspect text and away from
confident readings. The eight-crop and 1 MiB limits still apply.
When two independent readings reproduce the same price, the document
can reuse that text in separate cells with distinct crop coordinates.
The item count and total caption must match the surrounding blocks.

A skewed table may also place both prices one row too early. Require
an empty corner at each end and three selected fields before shifting
the prices. Restore an omitted change amount only from its OCR source.
For stacked fields inside a two-column whitespace row, split only if
the selected pairs consume all text in order and their boxes progress
down the page. Preserve the original punctuation.

Even without a confident receipt classification, a separated tax
column can be checked against the subtotal, optional service charge
and total. Require a printed amount, an exact dictionary label in
the same pass and a balancing equation. The label can span a word
and a digit, as in `PB 1`. Check an adjacent whole percentage when
present. A difference alone never generates a tax field.

The audit counts `sharedAmountCells` once per cell carrying fields
with distinct amount word IDs. These can be merged lines or competing
OCR passes over one printed value. Inspect the sources before treating
the count as an error rate. A same-row label alone cannot distinguish
these cases.

## Detached separators and side-by-side payments · D1129

A value like `:9,000` can follow a separate change label. Require a
neighboring exact dictionary key on the same page and OCR pass. The
source word keeps its colon. The exported value starts after it.
The rule covers subtotal, tax, total, amount due, cash and change.
It leaves tip suggestions alone.

Cash and change can occupy opposite ends of the same line. Look above
each side for a total caption and price. Accept a one-edit caption
only when the printed price agrees with cash minus change and the
currencies are compatible. A matching printed total prevents another
inference from the price on the preceding item-count row.

A pair of selected fields can share a paragraph. Split only when the
ordered word spans cover its entire text and support separate boxes.
If two overlapping price cells both contain the same amount, the
cell beside the selected caption can resolve the tie. For a single
group of three digits, a comma and period can represent the same
amount in different readings. Preserve the source glyphs and require
matching digits, geometry and a unique nearby source.

The payment scorer reports `sourced` alongside `correct`. A correct
reading counts as sourced when its facet points to field metadata
on a text node with that same source ID. A value attached to the
document root can be correct while still missing a source. This
metric checks links. It does not establish the accuracy of each box.

## Competing captions and interleaved rows · D1128

Run `node tools/context/check-payment-rows.mjs AUDIT_DIR` after the audit.
The check follows the selected rows through the index to their source
nodes. It also checks the alternate readings for #30, #31 and #58.

* A tall total or subtotal label can take a price from the line above.
  Compare the two aligned prices only when the nearer one follows the
  label. Each label and its price must share a page and OCR pass.
  Preserve the displaced price as an alternative. Distinct pages can
  still have separate totals.
* For a duplicated payment label, require the missing printed label,
  matching currency and exact cash minus change. A missing value node
  can be restored from an unbound OCR word. Arithmetic alone cannot
  supply the text.
* A printed whole percentage and an exact net plus tax equation can
  corroborate a second reading of a tax row. On CORD test 85, the tax
  cell retains `17 1. 950` while its field carries `17.950`. Both are
  available to consumers.
* Two overlapping body rows can contain two or three interleaved pairs.
  Only split a plain two-column whitespace table when winning pairs
  consume every cell in order and geometry separates the rows. Rebind
  the words after reconstruction. An unmatched suffix vetoes the edit.

### Scoring payment fields

Run `node tools/context/score-cord-payments.mjs corpus/financial/cord-v2 AUDIT_DIR [BASELINE_DIR]`
on the same 100 test and 100 validation scans for each build. Keep the
OCR engine, lexicon and input flags fixed. This measures agreement with
labelled values on a development corpus. It does not measure false
positives on unlabelled fields or generalization to unseen merchants.

Pass `--additional` before the paths to score a separate set of
references for service charge, signed discount, card payment,
electronic payment and quantity. Quantity uses `menuqty_cnt`
(total units), excluding `menutype_cnt` (distinct types). Accept
integer counts with optional .00, parentheses or the quantity
markers found in CORD. Require the exact selected text in the
indexed metadata even when the reference uses a different format.
Use `--products` separately for the merchant’s product count
(`menutype_cnt`). Keep these reports separate because their
denominators differ and some receipts occur in all three.

Each numeric subtotal, tax, total, cash or change reference requires
exactly one selected reading of that role with the same amount. Keep
zero and signed amounts. Exclude arrays and nonnumeric placeholders.
A complete receipt matches every scored reference and has at least one.
The miss breakdown assigns one reason per reference in priority order.

1. The right amount and role were selected along with another winner.
2. An alternative has the right role and amount.
3. Another role has the same amount. Equal cash and total are common,
   so this alone cannot justify a repair.
4. The selected role has a different amount.
5. The role is missing and none of the above explains it.

The sourced count requires the selected role, amount, raw value
and field ID to agree with the metadata at the indexed text node.
The node's own text may differ when another OCR reading won.
Compare `sourceGains` and `sourceLosses` separately from changes in
correctness. The `visibleMisses` list flags missed references whose
amount appears as a whole text node or token in the body. Use it to
find candidates for review. A repeated price elsewhere in the
document earns no credit.

## Shifted payment columns · D1127

Run `node tools/context/check-payment-rows.mjs AUDIT_DIR` on the resolved
issue replays and CORD scans. In #49 the OCR engine ordered labels and amounts in two
columns. Nearest-row assignment picked the previous amount twice.
The settlement rule proposes a competing set of labels when three
amounts share a vertical offset and satisfy cash minus change. It can
extend the same column to an adjacent tax code only with a printed
subtotal, dictionary evidence and a second exact equation. A displaced
subtotal needs both exact labels. A paired subtotal permits one OCR
confusion in the tax code.

For interleaved paragraphs, all three winning pairs must cover six
consecutive plain siblings once each. The writer can then put terms
and definitions in reading order without moving unrelated content.
The check follows five index facets to table rows on ML Kit and to
term/definition pairs on Apple Vision. It also checks the original
readings remain accessible as alternatives.

## Where repairs originate · D1125

A rule proposes a relationship between **source words**. Only the
writer needs to know whether those words currently occupy paragraphs,
cells or a newly created table. The proposal stays valid if an earlier
edit changes node IDs.

- For a labelled scalar, use `si-attach-label` when adding a caption to
  an inferred value. Dictionary matches and arithmetic corrections
  carry requests in the candidate record. Slot 9 travels through row
  copies, compaction and rollback. At scoring, `si-select` records the
  candidate offsets before replacing the slot with its exported check.
  `si-choose-repairs` retains only winning offsets. A value without a
  request cannot create a definition or join rows.
- The form alignment rule proposes untyped pairs only for plausible
  compact values. Typed observations reserve their source spans even
  when they lose. This prevents the untyped fallback from reviving a
  losing association.
- `si-purchases` and `si-ledgers` emit requests alongside their
  descriptors. Product requests refer to the item and descriptor,
  modifiers attach to the preceding main row, and ledger rows reserve
  their cells. The writer resolves those references against current
  word ownership.
- A running-balance grid can propose additional group boundaries from
  geometry. Its evidence becomes available after the grid stage.

There are two ordered opportunities to commit. First, `si-refine`
plans product grids. Then `si-feedback` resolves row groups, typed
fields and untyped forms against the resulting tree. Both use
`si-commit` to remap links, validate the model, rebind all words and
swap arenas only if every previously owned word remains bound. A failed
grid proposal leaves the original tree available for independent fields.
The index and temporal references are emitted against the final tree.

Semantic rules can consume earlier candidate evidence in their normal
order. The resolver does not rerun classification or arithmetic on its
own output. This bounds the work and avoids counting a repair as fresh
evidence for itself. Within a stage, requests compete for source nodes
before the stage commits. The [Kin tests](../../kin/recoverytest.kin)
cover a stale node ID after a grid insertion and a rejected field with
an independently plausible fallback.

## Complementary field rows · D1124

Of the 19 cross-row links outside the usual header-to-body pattern in
D1123, three had complementary cells on the same printed line. CORD
test 51 and 99 put the rounding amount above its label. Replay 31
(PP-OCR) put the discount below its coded label. A selected field can
now combine such rows in a whitespace grid. The rows must be adjacent,
in the same body, and overlap by at least half the shorter height.
Corresponding column edges must agree. Each row must be otherwise
empty and free of spans, competing table evidence or complex content.
The original printed cells survive, including an optional short
alphanumeric code before the label. All three repairs agree with
resolved HTML.

Compared with `d86fc7de`, only those three cases changed among 935
inputs. Fields in distinct cells of one row increased from 2,824 to
2,827. Cross-row fields fell from 93 to 90, including 74 ordinary
header references. All 332 additional outputs stayed byte-identical.

The other 16 include 14 body pairs with additional printed content
and two body-to-header references. In some rows the proposed value
would displace an existing amount. For example, the cash and change
rows in replay 49 (CORD 072) already have printed amounts. The selection needs
review before moving either value.

## How interpretation repairs the tree · D1123

The [Kin resolver](../../kin/semantic.kin) now finishes selecting
fields, tables and child rows before it edits the tree. Each rule family
contributes through a shared result. Adding a dictionary key or a new
way of selecting a value requires no document-type switch in the writer.

| Evidence | Where it reaches the document |
| --- | --- |
| Overlap, duplicate readings, fused words and accepted price crops | Continuity and reading selection supply the words for binding. Recovered prices can establish item rows. A crop with no physical owner cannot supply a replacement text box. |
| Aligned forms, dictionary and OCR corrections, inline labels, identifiers, dates and contact fields | Selected label and value spans enter `si-field-plan`. Complete plain paragraphs become a term and definition. Aligned successive pairs can share a definition list. |
| Labels outside the dictionary | A colon, short label and compact numeric or acronym value can establish a pair. Typed observations and table cells take precedence. A colon by itself is insufficient. |
| Skew, offset summaries, tax, discount, tender, subtotal and basket arithmetic | The winning reading after `si-select` supplies the spans. The printed strings stay visible. Amounts, alternatives and source references remain on the document. |
| Name repetition, addresses, nearby phone numbers, unlabelled headings and contact detection | Preserve the selected source nodes and protect them from conflicting raw links. A value alone supplies no evidence for a new label. |
| Purchases, projected prices, modifiers, split amounts and ledger columns | `si-refine` recovers supported grids. `si-feedback` protects the complete table spans and groups contiguous physical child rows with their parent. |
| Running balances and wrapped descriptions | A verified grid and an adjacent movement with a balance can establish ownership from same-page overlap and a clear geometric margin. Ambiguous positions stay separate. Extra body groups preserve every printed row and cell. Arithmetic can cross these internal splits, stopping at original body boundaries. |
| Locale, temporal parsing, currency, sensitivity, sign and amount corrections | These describe values. The index and node annotations retain them without changing the printed spelling or inventing a location. Temporal offsets are calculated after restructuring. |

The shared [index writer](../../kin/recovery.kin) and the
[Rust adapter](../../host/rust/src/engine.rs) bind to the final node IDs.
The Rust adapter also annotates unclaimed physical grids and secondary
capture readings. Neither a root fallback nor a normalized amount implies
a physical repair. The read-only and asset-dependent paths retain stable
node addresses.

The rewrite requires full text coverage, simple source regions and
compatible geometry. It leaves styled or partial paragraphs, overlapping
words and spanning rows alone. It validates the replacement tree and
rebinds all words before swapping arenas. If validation fails, binding
exceeds its budget or a previously bound word loses its owner, the
original tree remains in use. The pass skips trees above 100,000 nodes.

### Paired comparison with `27200fd9`

Of 935 inputs, 735 produced text. The 200 level-0 scans still serve
as empty controls. Relative to the previous resolver, 141 outputs
changed. Compared with plain reconstruction, 149 trees differed in
shape, up from 16. This is evidence of structural feedback rather
than a count of correct classifications.

| Check | Before | After |
| --- | ---: | ---: |
| Physical definitions | 74 | 335 |
| Selected fields with their own adjacent term and definition | 21 | 238 |
| Label and value both bound to paragraphs | 431 | 211 |
| Body groups | 930 | 1,032 |
| Selected fields | 4,686 | 4,686 |
| Unbound fields | 175 | 175 |
| Label and value in different physical rows | 93 | 93 |
| Broken facets or dangling metadata references | 0 | 0 |
| CORD reference pairs in distinct cells of one row | 184 | 184 |

Cross-row labels include 74 header-to-body references. Of these, 68
are debit, credit and balance fields sharing a column header. Moving
these labels into each row would break the header structure. The other
19 cross-row fields comprise 17 body-to-body pairs and two body labels
with values in the header. These warrant separate review.

The comparison preserved the printed token inventory, selected values,
alternative values, source word ranges and existing intact item pairs.
Node addresses and temporal offsets can change. The scan check still
matches 149 and 98 complete movement and balance pairs respectively.
Type 2 gained 88 body groups. Of its grouped fragments, **19 matched
the preceding transaction** and **51 the following transaction** uniquely.
Another 16 matched multiple reference descriptions. The digital text is
used only for evaluation. Two other fragments were left without an owner.
An earlier trial accidentally grouped one with an incomplete transaction
and a subsequent complete one. The final rule separates unassigned notes
when partitioning a body.

The resolved HTML sequence of definition, table, body and row tags
matched the tree on the 17 changed digital PDFs, both scans and all
eight receipts with new body groups (six CORD and two pinned replays).
The 180-document digital statement holdout report stayed identical.
These are regression checks on known cases. No new holdout was used
to claim that the grouping precision generalizes.

### Additional layout and form checks

The second sample covers 332 inputs and 1,884 pages. Use the same
dictionary for all cases. Take all 13 IRS forms, eight arXiv papers,
three government reports, 20 UDHR documents and four XFUND images.
For each remaining directory, sort the relative PDF paths, exclude
Apple sidecars and take positions `floor(i * files / n)` for
`0 <= i < n`. Use 24 CUAD contracts, 60 `pdfa-eng-wds`
documents and 200 DocLayNet PDFs. Run PDFs at OCR level 0 and the
images with Apple Vision at level 4.

Compared with ordinary reconstruction, **29 documents changed shape**
and gained 63 definitions. All 29 rendered the same ordered definition,
table, body and row tags in resolved HTML as in the resolved tree.
Two changed reading order. None lost or gained printed tokens.
Examples include Spanish dates and time ranges, Japanese phone and
email fields, and contract names, addresses and country labels. A
citation and programming example found during the trial are excluded
by the final guards. This is a structural comparison. It does not
establish the correctness of every field classification.

For more than 4,096 words, up to 4,096 pages and 100,000 nodes,
`si-bind` partitions a page into 16 horizontal bands. Regions crossing
a boundary stay in the page-wide list. A per-node cursor wraps around
for nonsequential text. This adds at most 165,552 logical 32-bit cells
over the original page index. The eight-million-step search budget
stays in force. Relative to the same repair pass with the original
lookup, limited documents fell from eight to three, unbound fields
from 62 to 47 and missing label references from 34 to 20. The
remaining limited cases were a 126-page IRS document, a 48-page
paper and a 72-page `pdfa-eng-wds` document. Two labelled fields
still span physical rows. None of the 988 facet references broke.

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

The proposed next step was to test both neighbors using page geometry, column positions and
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
