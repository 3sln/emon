# Opportunity backlog (2026-12-24 read-only swarm)

Ranked by a 25-agent read-only review of release147 outputs against corpus gold (12 lanes, each with an adversarial verifier). Draft patches for the top items are kept outside the repo; each lands only after cc-run validation and the gates, with its own DEVLOG entry.


I merged overlapping items into one row each (cord-summary, cord-extras, lexicon and issues covered several of the same cases). Each item is ranked by gain × confidence ÷ (effort × risk). I took the gains from the verifiers' corrected estimates.

| # | Title | Doc type | Est. gain | Effort | Risk | Verdict |
|---|---|---|---|---|---|---|
| 1 | Set genre statement from a verified ledger, from opening + closing, or from period + balance; re-check after fill pass 2 | statements | 7 records get genre (the OCR'd agami scans follow) | S | low | confirmed |
| 2 | A balance of 2M or more after `Rs.` is dropped | agami T1 | 15 closing_balance | S | low | confirmed |
| 3 | List-item runover lines at the marker x or an in-between indent | layout | ~27 records, ~300 split lines | S | low-med | confirmed |
| 4 | Negative balances get no amount | statements | 6 closing_balance | S | low | confirmed |
| 5 | Bullets in pi or symbol fonts that map to `v` | layout (IBM manuals) | 13 records, ~60 items | S | low | confirmed |
| 6 | A header cell used as a field value; identifier roles need a digit | statements, synth tables | 12 false rows, 9 records | S | low | confirmed |
| 7 | An open first line is promoted to a heading (hd-continues) | layout | ~250 false headings, 38 records | M | med | confirmed |
| 8 | Phantom columns that no body cell uses | ICDAR | 8-10 tables | S | low-med | confirmed |
| 9 | Discount scorer compares unsigned and signed values | scorer | discount 4/10 to 7/10 (baseline only) | XS | none | confirmed |
| 10 | si-match fuzzy guards: no non-glyph edits on short words; no edit inside a word that is an exact key of another role; add `cash payment` | all | ~21 false rows in 18 records, plus cordtest_16 | S | med | partly unverified |
| 11 | Keyed identifier values and missing invoice-number captions | invoices, POs | ~7 fields | S | med-low | confirmed |
| 12 | Missing statement captions, plus stripping qualifiers from captions (trailing currency, `in SGD`, date, `(n)`) | statements, taxi | ~6 records, 10+ fields | S | low | confirmed / weakened |
| 13 | Summary-equation repairs: misread rate taken as the value, promote an alternative tax, column shifted up | CORD | ~8 fields | M | med | confirmed / weakened |
| 14 | Tables swallow prose, captions and the next stacked table | ICDAR, arXiv | 6-8 docs, ~8-10 tables | M | low-med | confirmed |
| 15 | Bind an unowned amount to the single leaf that covers its box | CORD, issues | 3 CORD totals sourced, plus ~4 issue records | S | low | confirmed |
| 16 | `Total <component>` composition, plus `restaurant tax`, `total discount`, `serv` | receipts, statements | 6-8 fields | M | med | confirmed |
| 17 | Leader-dot TOC lines are never heading candidates (interim P4.12) | layout | ~30 false headings, ~6 records | S | low | confirmed |
| 18 | A bare marker beside a multi-line body is a list item, not a heading | layout | ~21 headings, 8 records | S | low | weakened |
| 19 | Zero-priced and unpriced items with a count | CORD items | 5-6 items | M | med | confirmed |
| 20 | Leading count versus a trailing digit in the name (same line) | CORD items | 3 names, 1 count | S | low-med | confirmed |
| 21 | `DISC ITEM` / `AMOUNT` lines are glued onto product names | CORD items | ~3 items | S | low | confirmed |
| 22 | Page numbers on one-page documents (npages==1, no trusted tree, years excluded) | DocLayNet | ~110-130 records, not scored | M | med-low | weakened |
| 23 | Generalise the D1091 duplicate-stamp rule to captions | CORD DOM | 6-8 false seals | S-M | low | weakened |
| 24 | Duplicate same-role rows: the widest grouped amount at the shared box wins | CORD, issues | 2-4 fields | S | low-med | weakened |
| 25 | Period rows emit start and end; a `From D1 To D2` value becomes a range | agami | 200 records, not scored | M | low | confirmed |
| 26 | Qty-above-name layout | CORD items | 4 items | M | low-med | confirmed |
| 27 | Ruled bands holding several rows; rowspan stub split | ICDAR us-* | 4 docs, big recall gain | M | med | confirmed (probe first) |
| 28 | Outdented group labels are merged into the stub above | ICDAR | ~15 rows, 4 docs | S-M | low | confirmed |
| 29 | Measurement: textConflict, modifier matches, a balanced-basket flag | tooling | ratchets for 13, 15, 19 | S | none | confirmed / weakened |
| 30 | Date roles must parse as dates; due-date captions; date fields from the temporal pass | invoices, issues | ~6 + 17 records | S | low | unverified |

## Top 12

**1. Statement genre from written evidence.** Set genre 2 when si-grid-ledger verifies a table, or when both opening and closing balances are selected, or when period start and end plus a balance are selected. Make the decision in kin, in si-process before genre is emitted, so every host agrees. The current si-statement-fields test runs on the neutral pass, so evaluate it again after pass 2. Validate on bsb-004, livebank_027d5cab33544e65, livebank_010962604aa11b7e, both arq-fictional records, financial_adfb6138a4772cac and financial_aed5c09e910f1eca. No non-statement record matches today. Diff the pass-2 rows.

**2. `Rs.`-prefixed wide amounts.** In si-fill's "Adjacent headings" drop (semantic.kin ~737), accept the value when si-wide-amount reads it after the same currency-prefix skip that si-number uses. si-wide-amount must also skip that prefix when it writes the amount. Validate on the 15 T1 records (agami f5598e6881afa970, 564f609cd1a047bc, …), and check CORD `Rp.` totals.

**3. List runover.** In ls-hang and ls-hang-col (lists.kin), when the item's sentence is open and the next line starts lower case (or the item ends in letter+hyphen), accept that line's x anywhere in [markx − tol, textx + tol]. Keep every gap, style and region boundary. Validate on irs_11, doclaynet-v1.2_10 and _6, and arxiv_3. Re-run the heading and list goldens.

**4. Signed balances.** Allow a leading U+002D or U+2212 for opening, closing and available balance roles in si-number (also after the Rs. skip) and in si-wide-amount, and write the sign into the amount. Validate on agami 56f16c11dd467a65, b7d08a80a91c9eee and the other 4. Land this together with #2.

**5. Pi-font bullets.** In ls-parse, ls-strong and ls-symbol, treat a one-glyph word at line start in a symbolic font (Symbolic flag or Symbol/ZapfDingbats encoding) as a strong bullet when the next word is in another font. A sibling at the same x must still confirm it. Validate on doclaynet-v1.2_21, _13, _61 and _72, and arXiv math pages.

**6. Headings next to headings, and identifiers.** Widen D1179's si-has-digit drop to transaction_id and the numeric si-account-role identifiers. In si-fill, beside the Adjacent-headings check, drop a value that is a head-row cell, or an exact key of a column or amount concept (debit, credit, balance). Drop a caption that ends in a preposition (bsb-002 `Payments received by → 5`). Validate on the livebank pair, the six pdf_* `Region→Balance` records and bsb-002.

**7. hd-continues.** Remove the sp<2 guard when the unit's last line is open (hd-line-closed==0) or ends in letter+hyphen, and the next line is tight, in the body class and starts lower case. Split a styled run-in lead out as an inline span. Validate on doclaynet-v1.2_0, irs_12, irs_11 and udhr_6. Run heading-check P/R and the h-* fixtures.

**8. Phantom columns.** Next to the D744 cleanup (tb-prune-leading), merge any interior or edge column where no body row has a cell of its own. Exempt columns that have their own non-empty header cell, and widget columns. Validate on eu-004 table 9, us-035a, eu-014, and the bank-grid laws (an empty Credit column must stay).

**9. Discount scorer.** In score-cord-payments.mjs, compare absolute values for the discount role only. Record the new baseline as a scorer change, not an engine gain. Affects cordvalidation_7, cordvalidation_96 and cordtest_0.

**10. si-match fuzzy guards.** (a) Refuse a hit (d>0) when an edit is not a glyph-class substitution (lx-ocr-edit fails) and edits×4 ≥ query length. Gate the language-mismatch part on lang>0. (b) Refuse a multiword hit whose edited word is itself an exact key of another role. (c) Add `en receipt cash cash payment`. Validate on the pdf_* `Tape→tax` records, icdar2013_314b, issue_58-rb-2-105-pp and cordtest_16. Guard the CORD gains from misreads that still score above 750 (`tunat`, `kenbali`).

**11. Keyed identifiers.** Add rd-keyed-id in physical.kin: after an exact identifier-role key, accept one same-line token with at least 3 digits, an optional letter prefix and `-`/`/` groups, that is not a key, date or amount. Add the captions rechnungsnummer, n° de facture, numéro de facture, nº de factura, 請求書番号 and n.º de orden. Leave `p.o. #` out until normalization keeps the `#`. Validate on the five deck invoices and syn-PO-02 and -07. The bsb and agami Customer Id fields must not change. No scorer covers this.

**12. Statement captions and caption qualifiers.** Add multi-word statement-context keys (solde d'ouverture/de fermeture, starting balance, total incoming/outgoing, inflows/outflows, total deposit/withdrawal amount, 結餘/存入總額/提取總額/戶口號碼, payment(s), credits, purchases). Do not add bare deposit or withdrawal: agami description cells contain them. Generalise the qualifier strip in si-fill (trailing ISO code, `in XXX`, a colon, a date, `(n)`, a leading currency code), and apply it only when the head matches a role exactly. Add `total fare`. Validate on bsb-001 (carried forward), -002, -003, -004, -005, arq e089 (its gold is in references.json) and taxiticket-769.

## GitHub issues (queued 2026-12-25)

- **#61 (done, D1216). A two-column tagged PDF (OpenOffice export)
  interleaves its columns.** WCAG PDF3 example 1, `reading-order-2cols-oo.pdf`. The
  Word export of the same page passes and is the control.
  - The right column's continuation comes before the title.
  - The title splits into two headings.
  - The first line of the left-column section joins the right column's
    list introduction.
  - The tagged structure gives the order. Start by comparing the
    StructTree / MCID order the two exports give.
  - Done when: `Header One` comes before `Another list`, the title is
    one heading, and both lists keep 3 and 4 items.
- **#62 follow-ups (after D1253).** Two empsit labels still under-span.
  - p. 35 `Percent of all employees` is 3.06% off the centre of its four
    columns (the band is 3%). That table has a phantom column 1 when
    `tb-centred-groups` runs, pruned later.
  - A 3.5% band lets it through but breaks A-15 (back to 4 of 6) and
    shifts eu-018 and us-035a. Left at 3%.
  - p. 13 `Not seasonally adjusted` stays at 2 of 3.
- **#62. BLS A-15: `Seasonally adjusted` spans 2 of its 6 columns.**
  `empsit_10022026.pdf`, page 26. The same report as #60 (D1169).
  - Table 5810 is a measure column plus 3 not seasonally adjusted and 6
    seasonally adjusted columns. Cell 5817 gets `colspan=2`, with two
    empty header cells on each side.
  - A-13 in the same report passes since D1169. This is a different
    case, present in preview.17 as well.
  - Start at the D1169 group-label fold: find why A-15's label row
    claims only the central two columns (the label's box against the
    six columns' extents, and the empty header cells).
  - Done when: the group is `colspan=6`, and U-3 and U-6 resolve all 18
    associations.
  - Findings (2026-12-26, nothing landed). The corpus edition shows
    the same 3+2 header, page 26.
    - The label's words are over May and June, centred on the gutter
      between them (x 454.5).
    - A-15 is a partial grid fitted to two proved rows (`tb-text-grid`
      with `ext 3`). `hb`, the end of the header, is computed only for
      `ext 0`, so the issue-60 label rule never runs for A-15.
    - That rule also starts only from a label inside one column
      (`(== a b)`).
    - With both relaxed, a synthetic A-15 (new law, centred label over
      two of six columns) spans 6. The real page still spans 2.
      Probes showed that with `ext 3` the label's centre lies 1-2 pt
      outside the nearest gutter. The centre of the six columns,
      computed from those gutters, is 5 pt or more off as well.
      `ext 3`'s gutters come from the proved rows' ink and are not the
      columns' extents.
    - A rule spanning the empty run around a centred label broke A-13
      (`Employed` merged with `Occupation`).
    - Tried next: centring against the ink of the rows' words in the
      label's columns (`tb-col-of ch` per word). Under `ext 3` no row
      word maps to the columns either side of May and June. The
      label's column indices and the words' do not agree in that grid,
      so the `ext 3` path (`tb-text-grid` from line ~4821, two proved
      rows) needs a study of how its `ch` relates to the final cells
      before any span rule can rely on it.
  - Fixture: bls.gov answers automated downloads with 403. The corpus
    holds an earlier edition, `corpus/tables/gov-reports/bls-empsit.pdf`
    (SHA-256 `3307e36f...`, not the issue's `7e727c82...`). Its A-15 may
    show the same layout. The issue's exact file needs a manual download.
- Fixtures for #61 are in `.cache/issues/61/` (`oo.pdf`, `word.pdf`).
  Their hashes match the issue.
- **#63 (done, D1220 and D1221). A bill's nested list loses a wrapped
  subclause and its next-page continuation.** H.R. 3100 enrolled,
  `.cache/issues/63/bill.pdf` (SHA-256 matches the issue).
  - Bill layout: each marker one indent step in, its runover one step
    out ((A) at x 256 runs over at 236, the x of (1)'s marker).
  - (A)'s runover `by’’;` becomes a paragraph of its own. That closes
    the lists, so (B) and (C) start a new top-level list. `pa-new-par`
    makes the break: a forced join there restores it. (B)'s runover,
    with the same geometry, joins.
  - (5)'s quoted `(iv)` text on page 2 is a new section under the
    running label `H. R. 3100—2`, read as a heading.
  - Next: bisect `pa-new-par` for (A); then the running label, and the
    page-break continuation of an item that ends `the following:`.

## ExpressExpense SRD receipts (2026-12-31, live Apple Vision)

Forty of the 200 SRD photos were read and checked for self-consistency
(they have no field gold). D1256 to D1263 came from this review. Still
open:

- Value under a tilted label (1056): a skewed photo puts each value
  between its label and the next one, so `Sales Tax` took the
  `Sub-total` value. Pair summary labels along the item rows' slope.
- Value printed above its label (1176): a card slip prints `$41.45`,
  then `AMOUNT`, so no amount binds.
- Pre-tax `Net Total` with a comp line (1086): the sale balances only
  with the `($12.00)` comp counted as negative. `net total` stays
  total, because Malaysian receipts use it for the final amount.
- A cut-short reading under another role (1006, D1260): `$6` of the tax
  `$6.93` stays a selected total. `hy-solve` should treat a cut-short
  value as overlapping its full reading.
- Card advert over the merchant (1046, D1263): it needs a strict mark
  for long brand keys such as `discover`.
- An order-type banner as the merchant (1196, `*** TO GO * * *`) on a
  receipt that prints no name.
- A check number on the merchant's line (1182, `Finnegan's Way Check
  822819`).
- No invoice genre (D1258): an invoice is null, the same as an
  unclassified page. Adding one changes the output contract, so it is
  the maintainer's decision.

## Larger design items (multi-step)
- Signed single-amount ledgers (opening + Σ = closing). Prerequisites: the si-grid-money space, `$` and en-dash parsing (bsb-005), the `531.56 0.00` cell split, and cross-page linking. The linking has several parts: a head row with a date and money cell counts as body, a one-row continuation linked by balance, and word-level footer removal.
- Pairing key/value grids in OCR scans (rd-position OCR variant feeding si-align-fields), plus the Cr/Dr token split. The payoff covers all 200 agami scans once they are OCRed.
- Full P4.12 TOC stage, with entries bottom-aligned (gov-reports_2).
- Party markers (seller/buyer) and a context.title evidence field. Start with the narrow piece: exclude marked blocks when choosing the issuer (the lintvoice organisation). New types: a diverse-documents-v1 native dev family, PO total and shipping roles, a payslip equation, utility current_charges captions. Generator vocabulary is a bias risk.
- Header-band fold (extend D1169), splitting ruled bands, and the small two-column tables (probe tb-score on us-033 first).
- Text fidelity: a textAgrees flag first, then rewrites gated on D786 closure.
- CORD genre-null receipts: gate each pass on a reconciled summary block. Do not flip genre.

## Unverified (no verifier ran)
- Summary column shifted up (cordtest_98, cordvalidation_94). It is folded into #13.
- `N.00 ITEMS` as two words (cordtest_61).
- Restoring unbound count and service values (cordtest_93, cordvalidation_45).
- Lone `Debit` re-roled to card_payment on receipts.
- Receipt summary rows merged in the DOM (28 CORD hits).
- Separator spelling differs between the body and the field value.
- Issue replays need property checks, not only byte pins.
- Every invoice-lane item except invoice numbers: due dates, space-grouped lintvoice totals, VAT `%` taken as the quantity, non-item rows, VAT breakdown tables, parties.
- `Brutto`, `Nettobetrag` and `total fare` keys.
- Dates from the temporal pass becoming date fields.
- The `apr` collision: only the rule that drops a non-percent interest_rate was checked.

Several items are scored nowhere: page numbers, period ranges, invoice numbers, parties and the layout fixes. They need a scorer before any gain can be claimed.
