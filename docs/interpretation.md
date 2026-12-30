# Reading and interpreting a document

The Rust SDK exposes recognition, reconstruction and interpretation.
JavaScript supports raw recognition, interpretation of normalized OCR
and direct resolution of scans and PDFs. Go, Java and C# can resolve
a document or interpret normalized words supplied by your OCR provider. The existing `convert`
path and Model schema remain available.

## Interpret normalized OCR in Go, Java and C#

Pass an ordered list of observations, a dictionary in Emon's text pack
format, a locale guess (empty if unknown) and an optional purchase
reread. These calls do no OCR. They return semantic annotations as JSON
and a mapping back to your words. For full document resolution with
the reconstructed `Document` and `Index`, see [Document and Index](#document-and-index).

| SDK | Entry point | Observation type | Omit reread with |
| --- | --- | --- | --- |
| Go | `emon.InterpretOcr(words, pack, "en-US", nil)` | `emon.OcrObservation` | `nil` |
| Java | `emon.api.Interpretation.interpretOcr(words, pack, "en-US", null)` | `Interpretation.Observation` | `null` |
| C# | `emon.Api.Interpretation.InterpretOcr(words, pack, "en-US")` | `Interpretation.Observation` | optional argument |

An observation contains text, page (starting at 1), line, left, top,
right, bottom, confidence (0 to 1000), run and a seal-strip flag.
Use page centipoints from the top left. For ordinary OCR use run 0
and a false flag. Supply at most 8,192 words, each with 1 to 1,024
Unicode scalars. The combined limit is 262,144 scalars including ten
header cells per word. The UTF-8 limits are 4 MiB for the dictionary
and 32 bytes for the locale guess.

For a single-page purchase block, pass a `PurchaseReread` with page
width and height in centipoints, the zero-based original index of
the subtotal label, and the crop observations. Alternate descriptions
and prices for 2 to 14 items, then append the subtotal amount, total
label and total amount. See [purchase validation](#experimental-purchase-rows-in-rust)
for the balance and geometry requirements.

In the result, `applied` indicates whether Kin accepted the proposal.
Use each word index in `annotations` to look up a source ID in
`sourceIds`. IDs below the original word count refer to the input.
Subtract that count from higher IDs to index the crops. `displacedIds`
lists original observations replaced by the proposal. Keep both inputs
for review. An invalid proposal returns the original annotations and
identity mapping. Invalid primary words or dictionary records produce
a Go error, Java `IllegalArgumentException` or C# `ArgumentException`.

## Watermarks

The raw reading keeps observed words, including text that reconstruction
identifies as a watermark. The default document body, table cells and
semantic fields exclude those words. Look in `document.dropped` for entries
with `reason` equal to `watermark`, including the page, box and dropped text.
The original PDF stays unchanged. Exclusion from the body is not redaction.

* PDF visibility analysis skips optional content groups with an explicit
  `/Subtype /Watermark`, or with both the exact name `Watermark` (ignoring
  ASCII case) and `/Usage /PageElement /Subtype /BG`. This covers marked
  content and XObjects. A name alone leaves the layer visible. Separately,
  the reader recognizes `/Artifact` watermark marks.
* Fused PDF and OCR lines can supply geometric evidence. Short, oversized
  diagonal labels qualify directly. Longer tilted text requires repetition.
  A large horizontal overlay must repeat and intersect body text at two
  distinct heights. The furniture setting `Keep` bypasses this geometry pass.
* Before OCR, the Rust engine and browser PDFium adapter can hide confirmed
  groups in the render source. They substitute a same-length dictionary with
  `/Usage /View /ViewState /OFF` for both full-page and text-free renders.
  Rust and browser range readers apply substitutions as they read.
  When the browser stages an async source, it restores PDFium’s private
  buffer after each render. Asset crops use the original
  appearance. A failed filtered render retries the original source.
* This optimization requires an unencrypted indirect object stored outside
  an object stream with a verified cross-reference entry and enough room
  for the replacement.
  The reader checks up to 64 groups and scans at most 4 KiB per object.
  Compressed dictionaries, unsupported layouts, and geometry-only detections
  retain their original pixels. Custom browser renderers can ignore the
  optional `watermarkSpans` pairs of byte offset and length.
  Text baked into an image cannot be separated this way.

## Document and Index

Export a **resolution** to keep both the reconstructed tree and the semantic
index. Exporting a Model by itself gives the document alone. Both serializers
read the current document, including application metadata added since resolution.

| SDK | Resolve one input | Export both parts |
| --- | --- | --- |
| Go | `r, err := engine.Resolve(input, opts, pack, "en-US")` | `r.ToJSON()` |
| Java | `var r = engine.resolve(input, opts, pack, "en-US");` | `r.toJson()` |
| C# | `var r = engine.Resolve(input, opts, pack, "en-US");` | `r.ToJson()` |
| Rust | `let r = reading.resolve(&mut dictionary)?;` | `r.to_json()` |
| JavaScript | `await resolveDocument(emon, input, shards)` | Pass `{output: 'utf8'}` as the fourth argument or serialize the returned object |

The JSON object has two members, `document` and `index`. Traverse
`document.body` and each root in `document.furniture`, following
`children` to build a lookup by `id`. For each facet, read
`nodes.get(facet.node).metadata[facet.metadata]`. Both numbers are local to
this export. A node ID is independent of sibling position. Preserve repeated
keys and the order of metadata records. An unbound facet uses the document
root (ID 0). Do not treat that as a location on the page.

`index.context.rows` contains selected fields, their alternatives and
source evidence. `index.context.sections` contains tables with annotations,
columns, rows and cells. Unclassified pairs, temporal observations and
locale evidence also remain in context.

Each selected scalar field has a document metadata record with
`kind: "field"`, a semantic `key`, a document-local `fieldId`, sensitivity,
printed label and value, score, edits and source word range. Amounts
and percentages use decimal strings. When available, `currencySource`
identifies the evidence for `currency`. A fused word can also carry
`valueStartScalar` or `valueEndScalar`. These offsets count Unicode
scalars within the word. An `organization` whose value holds a company form
(`S.A. de C.V.`, `S. de R.L.`, `S.R.L.`) misread or written short also
carries `canonical`, the same name with the form spelled out (`(.V.` is
`C.V.`); the printed `value` is unchanged.

Look for records of kind `alternative` on the same node with the same
`fieldId`. They can have a different source node and source range.
A field spanning several nodes has `binding: "multipart"` and individual
`value_part` records. Missing ownership leaves the record on the root
with `binding: "unbound"`. The score ranks candidates. It is not a
probability.

Table, column and cell records share a zero-based `tableId`. One physical
table can contain several semantic groups. A group binds to a physical
table when all main-row cells agree on the owner. Modifier rows do not
change that decision. An unbound group stays on the root, and individual
cells can still point to their own source nodes.

* Columns specify a `type` of `text`, `number` or `amount`. When supported by
  evidence, they include `headerWord`, `defaultSign`, `currency` and
  `currencySource`. The zero-based `physicalColumn` accounts for column
  spans and appears only when the observed positions agree.
* Cells carry a zero-based `row`, an optional zero-based `child` within that
  row, and either a `value` or a `fieldId` referencing a context row.
  The source range starts at `valueWord` and excludes `valueEnd`. Wrapped
  descriptions can add a second range from `continuationWord` up to but
  excluding `continuationEnd`.

Go, Java and C# take dictionary text and an optional locale guess (empty
string if unknown). They return a Model and a JSON string for the index.
To read a facet's metadata without serializing again, use
`document.node(id).metadata().get(position)` in Java or
`document.Node(id)!.Metadata()[position]` in C# after validating the ID.
Both node lookups return null for an invalid ID. Go returns a node and a
success flag from `document.Node(id)`. The returned metadata collections
are detached from the underlying document.

An indexed record also contains the zero-based `facet` position in
`index.facets`. The facet's `row` or `section` selects the complete
annotation in context. `index.wordNodes[word]` gives each word's block ID or -1 for no
unique match.

When resolving a single PNG or JPEG, Go, Java, C# and JavaScript may ask the
configured OCR provider to reread a merged price column or a partial
quantity column. Return word boxes relative to the cropped bitmap.
The SDK translates them to the original page. A price repair uses at
most eight crops totaling 1 MiB. Both prices must have a reported
confidence of at least 900 out of 1000. A quantity repair uses one
multi-line crop up to 2 MiB, including the start of the product names. Turning OCR readings off disables this
pass. Ordinary conversion and transcript replay never request it.

A successful split includes `index.priceRows` with the original and
replacement observations. The corrected value and its source identify
the auxiliary OCR run. An unsupported crop or a failed provider read
discards the optional pass. Plan errors and resource limits still apply.
Whole purchase blocks require a separate caller-supplied proposal.

On statements with a recognized transaction table, an account number
introduces an `account` group. The group's row identifies the account
number in the Go, Java and C# index. The number, opening and closing
balances and transaction tables carry a zero-based `parent` position in
the full facet list. A table preceding the first account stays ungrouped.
A missing heading between two accounts can still leave the second table
under the first account. Transaction cells link to context rows by
`fieldId` and do not repeat as top-level facets.

### Rust and Wasm binding details

Call `reading.resolve(&mut dictionary)?` to obtain a Rust `Resolution`. Its public
fields are `document` and `index`, with types `emon::interpretation::Document`
(the existing Model) and `emon::interpretation::Index`. The input descriptor
`emon::reading::Document` stays in the reading module. Resolution consumes the
reading so that node IDs are assigned before applications receive any pointers.

* `result.to_json()` emits `{document, index}`. Render that same tree with
  `result.to_html(&HtmlOptions::default())`. The test driver accepts
  `--out=resolved` and `--out=resolved-html` with the usual lexicon flags.
* Iterate `result.index.find("transactions")` for every match. For each facet,
  fetch `result.document.node(facet.node)` and read `node.metadata()[facet.metadata]`.
  JSON uses node IDs and zero-based metadata positions. Optional `parent` is
  a position in the complete ordered `index.facets` array. Statements use the
  preceding detected account for transaction and balance groups. This is a heuristic.
* Each node can carry an ordered list of records with string keys and string or
  signed 32-bit integer values. Use `document.add_metadata(id, &record)` to
  append application annotations. Existing offsets stay valid. This does not
  automatically add a facet. Use application-specific keys to avoid collisions.
* A selected field and its alternatives share a `fieldId`. Read the selected
  record first, then inspect records with `kind` equal to `alternative` on
  the same node. A different source may have its own `sourceNode`.
  The range from `valueWord` up to but excluding `valueEnd` refers to source
  word IDs. Look up `index.sources` by its sparse `word` keys.
  A total split by OCR reading order can also have a second range
  from `continuationWord` up to but excluding `continuationEnd`.
  Concatenate the digits from those two ranges, skipping intervening
  words. Rust exposes the trailing word as `Row.continuation_word`.
  Use the individual source boxes for highlighting. The selected amount
  may disagree with the original cell text when OCR readings conflict.
  For a value spanning several nodes, the facet points to its first node
  and the selected record has `binding` set to `multipart`. Follow the
  `value_part` records with that field ID and matching `valueWord`. Each
  part ends at the next part's start and has a `nextNode` until the last
  part. Repeated headers can share one node in `document.furniture` with
  distinct source ranges. Include both furniture and body in the ID lookup.
  Ambiguous bindings retain evidence on node 0 with `binding` set to `unbound`.
  A node match alone is insufficient for redaction.
* A physical table with no recognized purpose
  gets the generic facet key `table`. For a single header row, column
  records point to the printed heading via `headerNode`. Multiple header
  rows retain their full structure in the document.
  Generic unclassified pairs, temporal readings,
  labels and document-level predictions remain available in `index.context`.

Resolution is experimental. It builds provisional layout, tests semantic evidence
and binds the index to the final tree. The first structural rule splits a merged
description, quantity and unit price when at least two distinct rows in a simple
whitespace table match the printed text and arithmetic. The rule also
handles an empty inferred middle column. Summary labels span the new columns.
A run of aligned paragraph pairs can become a table under the same arithmetic
checks. Each page keeps its own table. Both digital and OCR receipts keep
standalone prices separate from left-hand labels on the next page. If checks fail, ordinary layout survives. The
existing `layout.interpret()` path leaves layout unchanged.

In the optional interpretation Wasm build use
`resolvePdf(emon, bytes, shards, {localeGuess: 'fi-FI'})` from
`@3sln/emon/interpret`. This synchronous entry accepts up to 16 MiB of
born-digital PDF bytes and uses the text layer only. Run it in a worker for
large documents. The byte limit bounds input size only. The separate
`interpretOcr` entry still accepts normalized words.

### Running balances

Resolution can recognize a physical transaction table even when printed
headers are fragmented. With exact account-number and opening or closing
balance labels, it tests up to 64 body rows and 24 columns. A unique balance
column must explain at least three transitions and at least one third of the
sample's adjacent pairs. `balanceMatches` reports the support count. The
arithmetic check accepts two decimal places and up to nine whole digits.

Read the table's `column` records by `physicalColumn`. Separate `credit` and
`debit` columns can carry `defaultSign`. A shared `amount` column can have a
companion `direction` column. Its `positiveToken` and `negativeToken` come
from the document when each repeats at least twice and all verified examples
agree. A missing direction stays unknown.

The amount and balance cells retain their printed text. Read the selected
decimal string from the cell record's `amount`. When a detached minus sign
looks misplaced, the record keeps the original signed reading in
`alternativeAmount`. The `check` property explains the choice.

- `running_balance` means adjacent movements support the positive reading.
- `off_baseline_dash` means the mark lies horizontally inside the digits on a
  different baseline. Look up `dashWord` and `valueWord` in `index.sources`
  for the original boxes. Arithmetic supporting the negative reading vetoes
  this correction.

A physical transaction row can carry metadata with `kind` set to
`transaction_status` and `key` set to `failed`. This requires an exact
failure marker, a readable balance and empty movement columns. The original
amount stays blank. If the preceding balance in the same body group agrees,
the record adds `netChange` of `"0.00"` and `check` of `unchanged_balance`.
The word range can include an attached reference, as in `FAILED-ABC`.

Add a single-token `failed_marker` to a statement shard to supply another
term (portable role 86, context 2). These markers use exact normalized lookup,
including before a hyphen, slash or colon. Codes 77–85 are reserved.
Geometry and status checks skip documents over 100,000 nodes to bound
scratch space. Missing annotations leave the underlying cells available.

## Moving from marks

The standalone marks and financial marks packages are discontinued. The Rust
preview accepts document input or a replay transcript. It needs word geometry,
so a saved Model JSON alone cannot be upgraded to a reading. Existing consumers
can continue to use ordinary Model conversion. The browser SDK supports live
recognition, transcript replay and normalized OCR. Dart has no layered wrapper yet.

Move application labels into a dictionary shard. Use the printed label and value
word ranges in the interpretation to highlight evidence. These rows have a
separate schema from Model marks. Keep the Model for ordinary text and tables.
Use an OCR adapter for raster inputs and scanned PDFs. Check `word_count()`
and the exported runs before treating an empty result as a blank document.

## Stop after reading

```rust
use emon::{Engine, Input, Options};

fn read(engine: &Engine, bytes: Vec<u8>) -> Result<String, emon::Error> {
    let mut reading = engine.recognize(Input::bytes(bytes), &Options::default())?;
    Ok(reading.to_json())
}
```

The page units still plan and perform OCR, including retries. A reading contains
the recorded word occurrences and native PDF text before document reconstruction.
Each word has a local ID, page, run, line, box in centipoints, confidence and text.
OCR occurrences also carry pixel coordinates. Run -1 identifies the PDF text layer.
Synthetic fusion and arbitration words are excluded. A reading is resumable in
memory. Its JSON is an export, with no JSON import API. Figure rendering requires
the existing full conversion loop.

## Select shards, then interpret

```rust
use emon::{Engine, Input, Options, HtmlOptions};
use emon::interpretation::Dictionary;
use emon::lexicons::{fi, sv};

fn process(engine: &Engine, bytes: Vec<u8>) -> Result<String, emon::Error> {
    let mut dictionary = Dictionary::from_shards([
        fi::generic::SHARD, fi::receipt::SHARD,
        sv::generic::SHARD, sv::receipt::SHARD,
        "011fiFI\tOma summa\n",
    ]).expect("valid application vocabulary");
    let input = Input::bytes(bytes).with_locale_guess("fi-FI");
    let reading = engine.recognize(input, &Options::default())?;
    let mut layout = reading.reconstruct()?;
    let result = layout.interpret(&mut dictionary);
    for row in result.rows() {
        println!("{} = {}", row.label, row.value);
        if row.conflict {
            for other in &row.alternatives {
                println!("  also read {} at {:?}", other.value, other.value_words);
            }
        }
    }
    let _html = result.to_html(&HtmlOptions::default());
    Ok(result.to_json())
}
```

Build the dictionary once and reuse it across documents. Reinterpret a layout
with a different dictionary without rerunning OCR. The `reading`, `processing`,
`interpretation` and `lexicons` modules are in the same crate. Each locale and
context pair has its own module. Nothing loads a default dictionary.

| Pass to `Dictionary::from_shards` | Contents |
| --- | --- |
| `emon::lexicons::EVERYTHING` | All current domains and languages |
| `emon::lexicons::FINANCE` | Financial and general document labels |
| `emon::lexicons::IDENTITY` | Names, contact details, birth dates and IDs |
| `emon::lexicons::DOCUMENT` | Dates, times and document metadata |
| `[emon::lexicons::es::identity::SHARD]` | Only Spanish identity labels |
| `emon::lexicons::fi::RECEIPTS` | Finnish financial, receipt and document labels |
| `emon::lexicons::en_us::STATEMENTS` | English base plus applicable US terms |
| `[emon::lexicons::sv::statement::SHARD]` | Only Swedish statement terms |
| `[include_str!("shop.lex")]` | Only the application's compiled terms |

Combine compositions with `fi::RECEIPTS.iter().chain(sv::RECEIPTS)`. Duplicate
records collapse. Equal scores for different roles cause abstention. A context
match can break the tie. The SDK indexes only the supplied shards.

### Author a shard

Use the same four tab-separated columns as the built-in [identity](../lexicons/identity.tsv),
[document](../lexicons/document.tsv) and [financial](../lexicons/financial.tsv) shards.
The [shop example](../lexicons/shop.tsv) is an optional consumer shard.
Malaysian receipt terms ship in `en_my::receipt::SHARD`. Include `en_my::IDENTITY` for local address hints. Use `en_my::RECEIPTS`
for the base English vocabulary plus those regional terms.
The first column accepts a two-letter language and optional two-letter region.
Use `nb` for Norwegian Bokmål or `nn` for Nynorsk. The composer maps `no` to `nb`.

```text
fi-FI	receipt	total	Oma summa
en	generic	amount_due	Please remit
```

Contexts are `generic`, `receipt`, `statement`, `identity` and `document`.
A context describes where a label is used. A role describes the value.
For example, a statement's “account holder” and a form's “full name”
both yield `person_name`. Include identity vocabulary for general names
and addresses even when processing financial documents.

| Meaning | Available keys |
| --- | --- |
| People and contact details | `person_name`, `first_name`, `last_name`, `address`, `email`, `phone`, `postal_code`, `city`, `state_region`, `country`, `organization` |
| Identity | `government_id`, `birth_date`, `ssn`, `curp`, `tax_id`, `passport_number`, `employee_id` |
| Dates and periods | `date`, `time`, `period`, `period_start`, `period_end`, `due_date`, `issue_date` |
| References | `document_number`, `reference_number`, `customer_id`, `invoice_number`, `order_number`, `transaction_id` |
| Amounts and counts | `total`, `subtotal`, `tax`, `cash`, `change`, `tip`, `discount`, `item_count`, `product_count`, `amount_due`, `balance`, `credit`, `debit`, `currency`, `interest_rate`, `rounding`, `service_charge`, `card_payment`, `electronic_payment` |
| Accounts and institutions | `account_number`, `card_number`, `bank_name`, `branch_name`, `branch_code`, `routing_number`, `account_type`, `ifsc_code`, `micr_code` |

Custom entries add vocabulary for these roles. Adding a new role or rule requires a Kin change.

```sh
python3 tools/compose_lexicon.py --shard lexicons/shop.tsv -o shop.lex
python3 tools/compose_lexicon.py --pack receipts --locale fi-FI --locale sv-SE -o nordic.lex
python3 tools/compose_lexicon.py --pack identity --pack document --locale en-US --locale es-MX -o forms.lex
python3 tools/compose_lexicon.py --pack everything -o all.lex
python3 tools/compose_lexicon.py --rust -o host/rust/src/lexicons.rs
```

Repeat `--pack` and `--shard` to combine them in one output. Locale filters apply
to all inputs. Domain filters apply to built-ins. Explicit shards retain their
declared contexts. The final command regenerates the SDK modules after editing
the built-in TSV. Consumers using the Rust constants need no Python installation.

The portable UTF-8 record uses the two-digit role number from [ROLE_CODES](../tools/compose_lexicon.py),
one context digit (0–4 in the order listed), language, region or `--`, tab, label and LF.
The Rust loader accepts up to 4 MiB. Labels normalize to 1–62 Unicode scalars.
A missing exact key triggers indexed Levenshtein search. Queries of 1–3 scalars
require an exact match, 4–7 allow one edit and 8–64 allow two. A search exceeding
the candidate budget abstains and sets `limited`. Context rewards agreement on
language, region and document kind. A score ranks hypotheses and has no
probabilistic calibration.

For keys up to four normalized characters, uppercase ASCII acronyms and
short identity or account keys have a stricter rule. Fuzzy selection requires
a single visual substitution and, when known, a matching language. This
also applies to consumer shards. Current glyph groups are `0/O`, `1/I/L`,
`2/Z`, `5/S`, `8/B` and `U/V`. An ordinary insertion, deletion or a change
from `O` to `U` cannot promote `CORP` to `CURP`. A fuzzy CURP candidate
also needs an 18-character value with a digit at position five. This is a
shape check only. An exact label remains available across languages.

The index retrieves candidates using the same bounded edit distance as
before. During semantic ranking one visual substitution receives half
the usual edit penalty. The raw `edits` count is unchanged.

## Graceful degradation

Interpretation is additive. Read the ordinary Model for paragraphs and tables,
`interpretation.fields` for generic field candidates and `interpretation.rows`
for roles with supporting evidence. Each field carries page, run, printed
label and value, plus half-open `labelWords` and `valueWords` ranges. The two
lists overlap by design. Word ranges identify the same evidence across them.
Use the role when supported and fall back to the generic candidate otherwise.
A field is a hypothesis. Repeated OCR runs and ordinary numeric prose can
produce extra candidates.

For example, an invoice headed “Invoice” might contain a paragraph,
`Project owner: Jane Doe`, `Total: pending` and `Tax 7.00`. The paragraph stays
in the Model. Both text fields survive without a dictionary. The tax amount
can acquire a role while the pending total stays textual. No invoice template
has to succeed. Generic links currently cover nearby numeric or temporal values
and separate same-line values following a colon. Other text remains in the
Model and reading even when it cannot be paired.

Receipt and statement evidence can coexist. On conflict the document backs
off to the financial family, with no specific genre. A failed or saturated
lookup leaves the generic candidate and independent matches available.
A malformed dictionary is rejected when built, before use. Callers can
still use the layout or interpret with an empty dictionary.

## Compound labels and typed values

The dictionary tries the whole label first. For an unmatched numeric row,
it can combine exact one- and two-word components. A total or payable must
be present. An unknown component prevents composition. These dictionary
roles provide context without producing fields of their own.

| Component | Example | Effect |
| --- | --- | --- |
| `total_modifier` | “incl” or “eat in” | Qualifies the total and allows a tax name |
| `settlement_modifier` | “after rounding” | Favors a final `amount_due` |
| `bank_marker` | “bank” | Supports an unlabeled institution heading |
| `receipt_title` | “receipt” | Enables receipt layout analysis |
| `merchant_marker`, `address_marker`, `contact_marker` | Business, street and contact terms | Help separate header blocks |
| `month_name` | A written month | Supports date detection |
| `authorization_marker` | “autorización” or “varmennus” | Identifies nearby terminal authorization text |
| `card_entry_marker` | “chip” or “sin contacto” | Identifies a card entry method before the payment amount |

For example, “Total After Adj Incl GST” combines a total, a settlement
modifier, a total modifier and a tax name. Supply the receipt shard for
modifiers. An inferred `bank_name` requires a prominent first-page heading
above account evidence. Its label is empty and `inference` is `bank-heading`.
An explicit bank name takes precedence.

### Sections, tables and layout

Version 2 of the interpretation overlay exposes `sections` in JSON and
`interpretation.sections()` in Rust. A section owns its page-local tables.
The same role can occur more than once on a page. Each table has columns
and rows. A row has sparse cells keyed by `column` and optional child rows.
Use `row.cell("description")` in Rust. Unknown annotation keys and roles
can be ignored when reading the structure. The underlying Model remains
available even when no semantic table is identified. Its paragraphs,
fields, columns and general tables are independent of these interpretations.

A table's `annotations.role` can be `line_items` or `transactions`.
Column annotations include `type` (text, number or amount), optional
`headerWord`, and currency with its source where known. A null currency
indicates insufficient or conflicting evidence. A transaction cell can
link to a field by `fieldId`. Look up that ID in the fields in `rows`,
since IDs can be sparse. A column's `defaultSign` of 1 or −1 describes
the observed change in running balance in reading order. It takes two
consistent deltas and no contradictory deltas. Printed values stay intact.
The separate `labels` array records exact dictionary spans even when an
associated value cannot be recovered. A label alone supplies no value.

The Model carries cell edge properties such as `borderTop` when a graphics
rule covers that side. Geometry-enabled HTML emits these as
`data-emon-border-top` and corresponding right, bottom and left attributes.
Values such as `0.75pt solid rgb(0,0,0)` can be applied as CSS borders.
Use collapsed borders to avoid rendering a shared edge twice. The first
column's point bounds are in `data-emon-col-box` in left, top, right, bottom
order alongside `data-emon-col` (page, band and column). The Model layout
map covers every fragment. HTML keeps reading order and leaves visual
positioning to the consumer. Words alone cannot establish border styles.

### Receipts

Include a receipt shard to enable item detection. Include the identity terms
for address hints. A header can supply `organization`, `address`, `date` and
`time`. Check the row inference and original words. A written month can be recognized through the document dictionary. A two-digit year or an
ambiguous day and month can remain printed text without a resolved date.

A company suffix in the header can help identify the merchant even when OCR misreads the logo.
For example, `organization` can retain `Mercado S DE RL DE CV` in `value` and add
`Mercado S. DE R.L. DE C.V.` in `canonical`. The extra field appears when the spelling changes.
A date split across nearby lines, such as `19/12` above `/2026`, can be read as one date.

Card and electronic tender use `card_payment` and `electronic_payment`.
A printed “Credit” or “Debit” matching a rounded payable just below a
nearby gross total can be a card payment. The original label stays on the
row. Account numbers, balances and ledger columns block this inference.
Masked card numbers are separate sensitive fields.

For Malaysian addresses, include the `ms` or `en-MY` identity shard. In a
receipt heading, `12,Jalan` can start an address even if OCR returned a
single word. A recognized contact prefix such as `Tel:` can end the address
even when attached to a phone number. Both keep the original OCR boxes.
On tilted lines the reader follows adjacent aligned words within the same
OCR run and line.

Select tables with the `line_items` role within each section.
Each item has a `description` and printed `line_total`. Optional fields are
`quantity`, `unit_price`, `item_code`, `item_discount` and `item_subtotal`.
The last is a separately printed net price supported by the reduction.
Each Rust `SemanticCell` carries its display value and half-open word range.
The JSON field has `value`, `valueWord`, `valueEnd`, `box` and `sources`.
A unit price or line total split across adjacent words can span multiple
sources. For example, `20.` and `000` yield `20.000` with both word IDs.
Adjacent numbers without a separator remain separate.

When a description resumes after the quantity and price, the first
range ends before those numeric cells. Rust exposes the second range
as `SemanticCell.continuation`. JSON and resolved cell metadata give
`continuationWord` and `continuationEnd`, also half-open. The display
value joins both spans with a space. JSON `sources` lists the actual
words in order. Use their individual boxes for precise highlighting
because the enclosing `box` can cover unrelated content.

When a single uninterrupted description wraps into an otherwise
empty row, or into a paragraph immediately below the table, Emon
can join the printed fragments in the priced row. The description
cell then has two regions in `at`, one for each line. Use both
regions to locate the text. This repair requires a matching OCR
span for each fragment and a separate price cell on the first row.

Some OCR engines read the price column separately. A continuation
can then follow the quantity in word order. Emon checks consecutive
prices against both purchase rows before joining the description.
When the two parts occupy the first cells of consecutive physical
rows, the first cell carries the full description in metadata and
`continuationNode` gives the second cell's document ID. Both cells
retain their printed text and regions.

On a single-purchase receipt, the description can continue in the
next paragraph. Emon requires a one-unit purchase, a recognized
subtotal caption and a repeated price. The first paragraph's
description metadata then links to the following paragraph through
`continuationNode`.

When a short word ending closes a parenthesis on the preceding
line, Emon can recover the full name above a quantity and price
line. The quantity times unit price must equal the line total.
A recovered ending that was missing from the paragraph adds its
own region. Word boundaries follow the OCR reading, so a word
split across lines can still contain a space.

Rows are anchored to printed prices above the settlement section.
A second OCR observation can supply a missing quantity or unit price
when the price agrees at the same location. The selector compares competing
readings and wrapped names, checking source conflicts and printed arithmetic.
A matching subtotal adds evidence. It cannot create missing prices.

A price or count on the next line can cut a long description short.
Emon extends the description along its original line when another
OCR pass confirms the adjacent words at the same positions. A separate
count to the right can also support a one-letter prefix. The source
range stays within one pass. Multiplication signs and recognized
currency prefixes remain outside the recovered name.

On tilted receipts two adjacent prices can appear closest to the
same printed name. If a leading count and a sloping product name
establish the offset to the price column, Emon follows that offset
down the table. It moves the name and count together and keeps each
price in place. When a later name would be reused, the entire affected
sequence must have replacements before the change is applied.

When a receipt prints the extended price beside a product and the
unit price on a detail line below it, different OCR passes can report
two purchases. Emon can combine those observations if the description
words align at the same location, currencies agree and the printed
count times the lower price equals the extended price. The detail
line can supply an `item_code` as well. Each cell keeps the source
words from the pass that supplied it.

If OCR joins the count and price, Emon looks for another observation
with the same code and a separate count and price. Their characters
must reproduce the joined token exactly. Conflicting count splits
leave the rows separate. Identical names on different lines also
remain distinct.

Two distinct priced rows can establish a leading or trailing quantity
column within a purchase section. Emon can then recover an isolated
digit or two-digit count from the same OCR pass on another row. The
recovered cell points to the printed word. Repeated OCR passes of a
single row cannot establish the column.

A receipt footer can give the item count before its label, as in
`3 Items`. Emon also accepts a printed number next to a recognized
total when it lines up with every purchase quantity on the page and
equals their sum. In that case the count has an empty label and the
total retains its own label. For a split reading like `Items` and
`:13`, `valueStartScalar` skips the colon in the second source word.

For `4.00xItems`, the value is `4.00` and the label is `Items`.
Both refer to the original OCR word and box. `valueEndScalar` is the
exclusive end of the value in that word. The suffix must match an
item count label in the supplied dictionary.

On receipts with two clearly paired counts, `product_count` is the
number of products reported by the merchant and `item_count` is
the number of units. For example, `ITEMS 2   QTY 11` reports two
products and eleven units. The printed counts may also be equal.
Both fields carry their original labels and values. Neither carries
an amount or currency. Use `item_count` entries in the dictionary
for both captions. Emon derives `product_count` from the pair.

This distinction currently recognizes English terms such as
`Items` and `Qty` and Indonesian product labels such as `Total barang`
paired with `Qty`. The active dictionary must recognize both labels.
A quantity caption can come from a different OCR pass than its value.
For a detached `Total Qty` caption below a total, Emon requires one
aligned reading in the price column. It can accept an initial O or D
for Q if the corrected label exactly matches the dictionary.
A lone `item_count` can still refer to either measure. Check its label and supporting evidence.

An `item_count` can carry `corroboration` when the page has a single
purchase table with at least two parent rows, each with a plain
positive integer quantity. For example, with quantities 1 and 10,
a printed 11 can receive `matches-quantity-sum` and a printed 2
can receive `matches-row-count`. In Rust these are `Support::MatchesQuantitySum`
and `Support::MatchesRowCount`. Include both variants in exhaustive matches.
A repeated product can occupy several rows. The row count alone
cannot establish how many distinct products were bought. Emon
leaves the evidence absent if both calculations give the same
number or a quantity is missing.

If OCR joins a parenthesized quantity to the price, a single word
can supply two fields. For `(Qty=4.00)240.000`, the count occupies
Unicode scalar offsets [5, 9) and the price starts at offset 10.
Both fields point to the same word and document node. Read
`valueStartScalar` and `valueEndScalar` to distinguish the spans.
An omitted end means the rest of the word. This repair requires an
aligned total label, a recognized quantity key and an exact payment
equation. The original text and word box remain intact.

A receipt that prints the subtotal, tax, amount before rounding,
rounding adjustment and payable in sequence can expose the
intermediate amount as `total_before_rounding`. The final payable
remains `total`. When a quantity caption is misread as a product,
Emon checks the earlier line prices and quantities against the
printed subtotal and count before shortening the purchase table.

A bare three-digit integer can be a count or a unit price. Emon
favours a printed count when it lines up with a neighbouring row's
count on the same side of the name and divides the extended amount
exactly in minor units. This is a heuristic. The cell keeps the
original OCR word and its bounding box.

When the quantity cell is absent, check the row's `annotations` for
`inferredQuantity` and `quantityInference`. The document also carries
both properties on the description's cell metadata. Neither hint adds
a quantity column or a source box for a number that wasn't read.

`balanced-item-count` suggests one unit per missing quantity when the
printed item count equals the sum of the observed quantities plus one
per missing row. The prices must add up to the subtotal (or the total
if no subtotal was found). The footer must be visible in the price
reading. A competing digit at the same location blocks the hint.
Multi-row tables need at least one observed quantity. A merchant can
count distinct products instead of units, so treat this as an estimate.

`line-total-divided-by-unit-price` requires separate aligned
prices with consistent currency evidence and an exact positive integer
ratio from 1 through 99. Rows with a recognized discount, separate net
amount or modifier are excluded. The two price cells carry the source
locations. The hint has no box of its own and can be wrong if OCR
misread a price or the receipt omitted an adjustment.

An unreadable label can make a subtotal look like one more purchase.
An `item-sum-and-tax` inference means the printed amount matched the sum
of the preceding items and adding the following tax gave the printed
total. Emon keeps the amount's source words. It skips this inference
when the row has a quantity, unit price or product code. Repeated purchases
with identical amounts can still appear on separate rows.

If one pass reads “Milk2” and another separates “Milk” and “2” at the
same location and price, the separate reading can supply both the name
and the count. Each cell points to its own observed words. A digit at
the end of a name alone is insufficient. A repeated quantity column on
the left can also help preserve names such as “Combo 1”.

A parent can have multiple `children` with the `modifier` role. Each child has a description, optional
quantity and optional printed line total. The Rust vector is empty when no
children were identified. JSON omits the key in that case. A missing price
is distinct from a printed zero. Each child field has its own source ranges.
After two aligned counts, another OCR pass can supply a missing digit
in the same column. The quantity then points to that pass. An unclear
count can leave a modifier with just its description. Avoid assuming a
missing quantity is one.

A modifier can be part of the parent price. Check for missing or extra
items and review discounts before summing. The same printed reduction
can also appear as a labeled row.

A fused OCR word such as `Date:11/02/23` can yield a separate label and value.
Both refer to the same word and bounding box. In JSON, `valueStartScalar`
counts Unicode scalars from the start of that word to the value. This is
a text offset. The engine cannot locate individual glyphs within the box
from that observation alone.

A displaced label can produce a `tilted-row` inference. This includes exact
multiword total labels such as “Net Total” when OCR lists the labels before
the prices. A separate currency marker such as `(RM)` or `(USD):` can
supply the currency while the value points to the price alone.

When the cash label is closer to the change amount than its own
price, Emon can reconnect the label to a printed amount between
the total and change. This recovery requires an exact cash label,
one matching amount in the same OCR pass, and a positive change
that adds to the total to give the cash tendered. The value keeps
its own source word and box. Tall, overlapping boxes can still
represent separate settlement rows when both columns agree on
their order and the cash amount is larger.

On a card or wallet row, four digits beside the payment label can
be an identifier. Emon can select a separate printed amount in the
total column if it matches the nearby labelled total or amount due
in the same OCR pass. A competing tender or multiple candidate
prices block this correction. The payment keeps the amount's
source word and box. The four digits remain in the reading without
a new claim about which account they identify. If a second pass
assigns those digits to the same payment label, its reading can
appear in `alternatives`. The corrected row carries `corroboration`
of `matches-payment-total`. Rust consumers matching `Support`
exhaustively should handle `MatchesPaymentTotal` as well.

A separate check handles four digits immediately beside a card
label. A nearby authorization marker and a smaller total, a separate
payment matching the total, or a card entry method followed by a
currency-marked decimal amount can identify a card suffix. When the
dictionary includes `card_number`, Emon keeps the four digits as
sensitive text with the original source box. The field can contain
only the visible suffix. A matching or larger bill can indicate a
whole-number or split payment and blocks this check.

Include the locale's receipt shard for terminal cues. Custom dictionaries
can supply a single-word `authorization_marker` (portable role 87) and
one- or two-word `card_entry_marker` (role 88) in receipt context 1.
Emon uses exact normalized matching for both. Rebuild previously composed
dictionaries to include these cues, including the English ones.

OCR can also join a payment label and four digits into one word,
such as `VISA1234`. Emon checks the prefix against the supplied
dictionary and requires an exact, unambiguous card or wallet
match. The same price and layout checks apply. A printed change
of zero is allowed. Positive change blocks this recovery.
The returned label retains the full printed word, including the
digits. Only the separate price contributes to the value box.

When OCR reads a decimal point as a dash in a cash settlement,
the reader can retain `value` of `5-30` and supply `amount` of `5.30` if
the labelled total, cash and change reconcile in the same OCR pass. A
standalone range is insufficient evidence.

Some tills print change as a negative amount. For example, a
`change` value of `-4,500` can have a normalized `amount` of
`-4500.00`. To check a cash settlement, subtract the absolute
value of change from cash. If one OCR reading recognizes the
caption and another reads the price more clearly, the selected
field and the reconstructed text may differ. Check the field's
alternatives and source before acting on a discrepancy.

A printed amount matching cash minus change can yield `tender-match`.
On a short receipt, a clipped total such as `000` may be recoverable
when the unit price, line total and cash less change all agree. In that
case `valueWord` and `valueEnd` locate the fragment. The selected `value`
comes from `supportWord` (Rust `Row.support_word`), the intact price in
the same reading. The raw fragment remains available as an alternative.
For review or redaction, inspect both locations.

Some receipts end at a subtotal. When the nearby cash and change confirm
that subtotal without a competing total or another payment, `subtotal`
and an inferred `total` can point to the same source words. Count that
amount only once. A rounding label beside the payable can yield
`rounded-payable`. These are clues for ranking candidates.
When comparing selected totals, nearby repeated amounts, electronic payment
and matching rounding adjustments can raise the score. A payment printed
as a credit can support a total when subtracting printed change from the
payment magnitude agrees. The printed sign stays available. Check the
source before using a suggested total.

Keep `value` for display. JSON `amount` and `percent` are optional decimal
strings. Rust exposes `Row.decimal` with the unit determined by the field key.
An interest rate printed as “3.95% p.a.” has `percent` equal to `"3.95"`.
A discount is a positive magnitude subtracted once. Rounding retains its sign.
The arithmetic supports bounded amounts with at most two fractional digits
and signed adjustments smaller than one unit. Confirm ambiguous separators
and currencies with other precision before using these values. Identifiers
stay textual so leading zeros survive.

For a parsed date or time, read `temporal`. A complete written date such as
“23rd September 2016”, “September 23, 2016” or “4 de mayo de 2025” carries
its printed text, source offset and ISO date. For styled dates the `node`
is the enclosing block. Read `start` as a zero-based Unicode code point
offset in its `text`, including explicit line breaks. Running headers and
footers can instead refer to a furniture node's `template`. A date such
as “5th day of March, 2019” can retain superscript styling in semantic
HTML, as can a separately underlined month.

The calendar parser recognizes
month names in English, Danish, Finnish, Icelandic, Norwegian, Swedish,
Dutch, French, German, Indonesian, Italian, Portuguese and Spanish, plus
selected abbreviations. These spellings are built into the parser independently
of the dictionary shards used to identify fields. A written date does not
establish the order of ambiguous numeric dates elsewhere.

Receipt `date` rows concatenate source words and can exist without a
calendar reading, for example when the year is incomplete. Use the document
for the original spacing and superscript styling.

A `settlement` check can combine subtotal, tax, tip, service charge,
discount and rounding. An earlier gross total and a printed rounding
adjustment can also support a later payable. If two OCR readings disagree
about a subtotal, the reader can still compare total with cash minus change.
Conflicting currencies or two complete equations that give different answers
suppress the arithmetic check. These rules only score printed candidates. A mathematically
consistent choice may still refer to the wrong transaction.

## Finding sensitive values and their sources

Use `interpretation.rows` for classified values. The stable type `fieldKey`
equals `role`. Two names can share that key. The local `fieldId` groups a
pick with its alternatives, whose keys can differ. IDs may change on another
interpretation. Rust exposes `field_key`, `field_id` and `sensitivity`.
Generic geometry candidates in `fields` remain unclassified with a null key
and `unassessed` sensitivity, even when they overlap a selected row.

* `sensitive` covers account and card numbers, government IDs, SSNs, CURPs,
  tax IDs, passport numbers and birth dates.
* `potentially_sensitive` includes names, addresses, contact details,
  customer and employee IDs, several references and monetary fields.
* `unassessed` offers no assurance about disclosure. Classification depends
  on labels and the supplied shards. An unlabeled ID can be missed. A label
  does not validate the number.

With the relevant identity roles loaded, the interpreter can propose contact
fields without a label. Each proposal keeps the printed value and its word
sources. The annotation's `inference` describes the evidence.

| Inference | Evidence |
| --- | --- |
| `email-pattern` | A single ASCII token with a local part and a dotted mail domain |
| `international-phone` | An isolated number beginning with `+` with a recognized calling code and compatible length |
| `phone-prefix` | A dictionary phone prefix adjacent to the number or immediately above it |
| `contact-phone` | An isolated local number below a name or address, or immediately above or below an email |
| `repeated-name` | An isolated, exact match for a printed name with a strong explicit label anywhere in the document |
| `email-name-match` | Two printed title-case words just above an email whose local part matches `first.last` |
| `mailing-block` | A repeated name with aligned address lines and a postal code, or a numbered street ending in a dictionary street term followed by a city, two uppercase letters and a five-digit ZIP |

A contact line can include several values. For example, in
`Tel (206) 555-0101 Fax (206) 555-0102`, the phone candidate ends before
`Fax`. The parser checks exact dictionary prefixes in addition to its
ordinary label matching.

For a repeated name, `anchorWord` in annotations identifies the first
word of the explicitly labeled value. The repeated occurrence keeps its
own sources. Only explicit observations can seed the lookup. Nearby
address and phone evidence stays on the same page and reading run.

Phone detection checks the number as well as its label. The identity
shards include abbreviations such as `Tel.`, `Cel.` and `Mob.`. The
interpreter reserves recognized values before considering unlabeled
numbers and checks for competing labels immediately above them.
For local numbers without a phone label, the region narrows possible
lengths. Without a region the parser requires grouping as well as a
nearby contact. The length tables are generated from
[libphonenumber metadata](https://github.com/google/libphonenumber/blob/master/resources/PhoneNumberMetadata.xml).
They describe possible lengths. They cannot verify that a number is
assigned, or distinguish every similarly formatted identifier.

The street rule needs a US region or a separate US or USA line beneath
the locality. A printed country can supply that evidence even when the
device locale is foreign. A street alone supplies no person name. These
patterns can miss uncommon names, local phone formats and split email
addresses. A shared mailbox can resemble a person's name. Review the
source text before using an inferred field for redaction.

### Reading order and field sources

PDF paint order can put values before labels, or put all the labels
before all the values. During interpretation, emon groups horizontal
digital text lines by page position. Two separated columns can form a
field group when their edges align across nearby rows and at least two
different field roles match dictionary labels exactly. This helps
distinguish forms from adjacent prose columns. A single isolated pair
still relies on the ordinary field rules.

Within these groups, strong characters indicate script direction. When
one fragment reads right to left and the other left to right, the
explicit language or locale hint can put the right-hand label first.
The grouping preserves word order inside each fragment. It leaves
PDF drawing order, reading word IDs and the original layout links
intact. A label and its value have independent source ranges. Either
range can come first.

For review, inspect the pick, its alternatives and their individual `sources`.
A value's `box` encloses its words and may include unrelated content between
lines. Each word source carries its own box and one-based page. Reading JSON
has `words[].source`. Rust callers can use `layout.word_source_json(id)` for
each word in `value_words` after releasing the interpretation borrow.

* Boxes use displayed page coordinates in hundredths of a point, ordered
  left, top, right, bottom from the cropped, rotated page's upper left.
  PDF metadata can include `pageObject`, `rotation` in degrees and `cropBox`
  in PDF page coordinates in hundredths of a point.
* A `pdf-text` word can span several `operators`. For each text-show operation,
  `object` and `generation` identify the containing stream when available.
  `decodedOffset` counts bytes to the operator in the decoded stream.
  `glyphs` is a half-open range local to that operation. A shared Form XObject
  can appear on multiple pages. Editing its stream can affect every use.
* An `ocr` word gives image-derived geometry without text operators.
  Missing references cannot be used as edit targets.

The output retains sensitive text. Treat these locations as review candidates.
Use a PDF editor to [apply redactions and sanitize hidden content](https://helpx.adobe.com/acrobat/desktop/protect-documents/redact-pdfs/redact.html)
and verify the saved copy before sharing it.

## Reviewing a pick

`result.rows()` and JSON `interpretation.rows` give the preferred interpretation
of each matched field. Display its `label` and `value` first. Each alternative
includes the observed text, role, score, evidence and word ranges. JSON also
includes the run and box. The list follows observation order. It is empty for
a single candidate. Use `result.candidates()` for a flat view including the
passed-over observations.

* `conflict` flags disagreements about role, amount, other value text or
  different explicit currencies. Repeated readings of the same amount can
  agree despite formatting differences. Two different fields with equal
  amounts remain independent.
* `scoreMargin` is the winning score minus the highest other score. A tie
  gives zero and keeps the earliest observation. A missing competitor gives
  `null`. Neither case implies certainty. `ocrConfidence` is the lowest
  confidence of the value words, in the original engine's units. PDF text
  can have a sentinel of `-1`. It does not measure semantic accuracy.
* For a review UI, show conflicting alternatives beside the chosen value,
  especially on a tie. Keep the chosen word range when the user overrides
  the pick. A lone candidate can also be wrong. Use application constraints
  before trusting it.
* Grouping uses vertical overlap and nearby right edges on the same page,
  within 64 following candidates of the first observation. Misaligned retries
  may remain separate. Unclassified fields stay in `fields`. The OCR-only
  reading keeps every original observation, including words without a role.
  The semantic pick does not overwrite the reconstructed paragraph text.

### Receipts with displaced columns

On a single page Emon can match product codes and prices in vertical
order even when the price column is tilted relative to the labels.
It requires consistent spacing across columns, the same number of
codes and prices, repeated trailing price letters, and two checks.
Subtotal plus tax must equal total, and the line prices must sum to
the subtotal or total. A trailing class marker can resemble a third
decimal digit. In that case the interpreted line price omits the
marker while the OCR word range still includes it. A count or
weight and unit rate must multiply to the printed line price after
rounding. The ordinary extraction stays in place if the column checks fail.

On a tipped card slip, a masked card number and a nearby charge in
the same currency can identify a base amount. Emon emits that printed
charge as `subtotal` only when it and the tip add up to the total.
The heading immediately above the address can identify the merchant
when the logo at the top belongs to the payment processor.

### Overlapping receipt photos

Pass ordered photos through the usual Rust resolution path. The input
retains the individual image sources, so the reader can check overlap
without copying the original encoded bytes.

```rust
let input = Input::images([Input::bytes(top), Input::bytes(bottom)])?;
let reading = engine.recognize(input.with_locale_guess("es-MX"), &options)?;
let result = reading.resolve(&mut dictionary)?;
```

With live Apple Vision or Tesseract, OCR effort 2 or higher and two to
eight images, resolution checks whether every adjacent pair aligns.
A successful registration runs OCR on one stitched image. Narrow receipts
with repeated malformed prices can trigger one additional pass. This can
take several seconds. Recognition alone, ordinary reconstruction,
transcript replay, step sessions and PDFs skip the extra OCR.
Use `Capture::Scan` for separate sheets. Effort 0 or 1 and
`OcrReadings::Off` also disable the automatic pass.

The stitched result needs a priced item table. If an original total
disappears, the original pages survive. A conflicting amount can replace
the only original total when the item sum and tax calculation support it.
The automatic pass compares dot decimals with two fractional digits or
grouped whole amounts. Include receipt shards for the expected languages.

For a cell with `sourceSpace` set to `capture`, follow its word IDs in
`index.captureSources` to the original photograph. Replaced cells keep
`compositeValue`, `compositeWord` and `compositeEnd` for the stitched
alternative in `index.sources`. Recovered rows without a matching layout
node have unbound metadata on the root. Use semantic cell values for
extraction. HTML still renders the text of the selected layout.

### Price row recovery

With the Rust `vision` feature, a live `Engine::recognize` followed
by `Reading::resolve` automatically checks for prices merged across
two physical rows and for gaps in a quantity column. This applies to single PNG and JPEG inputs whose
first reading uses Apple Vision on the original view at 24 centipoints
per pixel. Other engines, transcript replay, step sessions, PDFs and
`OcrReadings::Off` skip automatic recovery.

While the decoded page is available, the reader looks for a repeated
right edge, a tall numeric box and separate bands of ink. The reading
can keep up to eight price crops totaling at most 1 MiB or one
quantity crop up to 2 MiB. It releases the
page bitmap. Only resolution calls Vision on these crops. Recognition
JSON and ordinary reconstruction keep their original observations.
Treat an in-memory reading as potentially containing image data.

For quantities, a crop must reproduce at least two original digits
and supply a single aligned digit for each product. Existing quantities
must agree. A recognized item count must agree with the sum. An
ambiguous row rejects the entire proposed column. A recovered digit
has a word box and can fill an empty quantity cell or join a product
caption. If the layout cannot be verified, its metadata can remain
unbound. For a projected word, look up `index.priceRows.sourceIds[word]`
and match that ID to a crop observation. The evidence can include
unselected readings. Use the table cells to find selected quantities.

Use `reading.resolve_with_price_rows(&mut dictionary, 0, &[])` to
skip automatic requests. For a caller-provided OCR pass, supply the
observations explicitly as shown below. This API is available without
the Vision feature.

```rust
use emon::processing::PriceReread;

// Use observed page coordinates and the typical text height in centipoints.
let prices = [
    PriceReread { text: "54,000", bounds: [1200, 600, 1900, 800], confidence: 950, line: 0 },
    PriceReread { text: "104,000", bounds: [1150, 800, 1900, 1000], confidence: 940, line: 1 },
];
let resolved = reading.resolve_with_price_rows(&mut dictionary, 200, &prices)?;
```

Supply a single auxiliary run with two to 32 observations of up to
32 Unicode scalars each. Confidence ranges from 0 to 1000. The primary
OCR run must be run zero. Kin checks row spacing, column overlap,
complete price syntax and neighbouring numeric fragments. It abstains
on conflicting regions, mixed PDF text, more than 4,096 original words
or more than 64 tall candidates. The procedure changes interpretation
links. It leaves the input raster and raw OCR transcript intact.

On a successful split, word references in the index use the projected
word order. Use `index.price_rows.as_ref()` and `source_id(word)` to
trace them back. In JSON, `index.priceRows.sourceIds[word]` gives
the original reading word ID when below `originalCount`. Subtract
`originalCount` from larger IDs to index the supplied rereads.
`observations` groups the merged word, both selected rereads and
excluded fragments by the original merged word ID in `region`.
It records exact text, confidence, run, line and box. Layout may
normalize spaces inside a price. Preserve the observation text for
review. Treat these alternatives as potentially sensitive OCR data.

### Experimental purchase rows in Rust

If your OCR pass merges adjacent products, you can supply a complete
reread of one block on a single JPEG or PNG. This method does no further
OCR. Use the primary word ID for the subtotal label and `PriceReread`
for each other cell. Give boxes in page centipoints from the top left,
confidence from 0 to 1000 and a nonnegative line number.

```rust
let region = processing::PurchaseReread {
    items: &[(first_description, first_price), (second_description, second_price)],
    subtotal_word,
    subtotal,
    total_label,
    total,
};
let resolved = reading.resolve_with_purchase_rows(&mut dictionary, &region)?;
```

Supply 2 to 14 pairs in printed order, then the subtotal and total.
Each cell must contain 1 to 64 characters. The primary reading must have
at most 4,096 words and a word spanning two adjacent items. Both summary
labels must match their roles in your dictionary. Prices must be positive
with two decimal places (dot or comma). Only item prices may end in a
single ASCII tax letter. The sum must equal both summary amounts, so
this method skips blocks with a separate tax or tip added after subtotal.

If validation or layout checks fail, resolution uses the original reading.
Check `index.price_rows` for a projection. Auxiliary source IDs follow
the pairs in order (description then price), then the subtotal amount,
total label and total amount. Retain the original reading for review.
The HTML can present recovered rows as paragraphs.


## Reading the result

* `layout.model` retains the ordinary reconstruction. `processing::links(&layout)`
  gives half-open label and value word ranges. `layout.word_text(id)` retrieves
  the printed fragment. The interpretation JSON contains `model` and
  `interpretation`. The latter is also available separately as `result.annotations`.
* `family` may identify a financial document with no specific `genre`. Row
  sections group metadata, account fields and summary fields by role. Statement
  column links require aligned headers and a debit or credit paired with a balance.
  They refer back to the header words. They do not rebuild multiline descriptions.
* `selected` marks a local winner among overlapping observations. Several distinct
  total rows can win. A receipt may contain both tax and settlement totals.
  For a single receipt, rank selected `total` and `amount_due` rows by score.
  An explicit amount due receives a preference over an intermediate total.
  A matching equation carries more weight. Rates printed with a separate
  percent sign stay in the field label when a tax amount follows.
  An arithmetic `check` requires observed operands. `corroboration` records
  weaker evidence such as a matching cash amount with no printed change.
  Neither signal creates missing digits. Split values can join across a printed
  separator. The original words remain available. Always validate before posting.
* Explicit `Options.locale` wins over the phone hint. Two distinct unambiguous
  exact label roles can establish language. A conflicting phone language then
  supplies no region. Language and region sources are reported separately.
  A clear numeric date elsewhere can override the locale order. Ambiguous dates
  retain alternatives when the evidence conflicts or is insufficient. Numeric and
  written dates require a four-digit year. Semantic HTML wraps resolved dates and clocks
  in `<time datetime="…">` and preserves the printed text. Financial discoveries
  remain in the interpretation overlay and do not rewrite the HTML.
* Currency evidence is local first, followed by a unique document currency, then
  a compatible locale default. A bare dollar sign or `kr` can remain unresolved.
  Mixed currencies disable document-wide arithmetic. Currency inference does
  not convert values.

See [measurements and limitations](../tools/context/SDK.md) for the receipt replay,
dictionary benchmark and linker checks.

## Browser recognition and resolution

Call `await emon.recognize(input, {ports})` with either Wasm module to stop
after page reading. The result has the same runs, words, boxes and sources as
the Rust reading. Separate OCR passes stay separate. A PDF text word has
`run: -1` and may have operator references. An OCR word has a nonnegative
run ID and its original pixel box. Page assembly does not create an extra
PDF text observation for each recognized word.

For a document and its index, use the interpretation module. This example
assumes a registered OCR port and PDF renderer as in the
[JavaScript adapter setup](hosts/js.md). Pass a File directly in a worker.

```js
import { Emon } from '@3sln/emon'
import { resolveDocument } from '@3sln/emon/interpret'
import { EVERYTHING } from '@3sln/emon/lexicons/everything'

const emon = await Emon.load('/interpret.wasm')
const options = { ports: { ocr, render }, localeGuess: 'fi-FI' }
const { document, index } = await resolveDocument(emon, file, EVERYTHING, options)
```

`resolveDocument` runs recognition and reconstruction together, preserving
layout and provenance. For a single PNG or JPEG, the OCR port can receive
up to eight additional single-line price requests totaling at most 1 MiB
of pixels or one multi-line quantity request of up to 2 MiB. Each `req.bitmap()` returns a cropped PNG. Return boxes relative
to that image. Set `ocrReadings: 'off'` to skip these requests, for example
when an OCR service charges per call.

On success, `index.priceRows` maps corrected words to the original and
replacement observations. See [price row recovery](#price-row-recovery).
`recognize`, `convert` and transcript replay skip these rereads. To reuse
a previously recorded conversion, supply its `transcript` in place of
`ports`. Recording and asset extraction use `convert`. The synchronous
`resolvePdf` remains available for text-layer-only input up to 16 MiB.

### Memory and transfer

Kin stores the document in flat integer arrays for nodes, attributes,
text, regions and other data. The browser can return a single transferable
`Uint8Array` of UTF-8 JSON for either a reading or a resolution. Request
`output: 'utf8'` to avoid building a JavaScript object graph. In a worker,
use this in place of the object-returning call above.

```js
const bytes = await resolveDocument(emon, file, EVERYTHING, { ...options, output: 'utf8' })
postMessage(bytes, [bytes.buffer])
```

The SDK copies the serialized bytes out of Wasm once. Transferring the
buffer detaches it in the sender. Decode and parse it only when needed.
This is a serialized result. The working arrays and the temporary output
inside Wasm still require memory proportional to document content.

The browser and serial Rust engine process raster requests one page at a
time. A page can have several views and OCR attempts. The renderer caches
one page view for reuse by crops. Rust can opt into additional parallelism.
See [JavaScript source handling](hosts/js.md#in-a-browser) for differences
between a file in a worker, a range URL and a forward-only stream.

## Browser interpretation of normalized OCR

The npm package includes `@3sln/emon/interpret.wasm`. Serve that file at
`/interpret.wasm` in the example below. It supports conversion too, so reuse
one instance. For conversion alone, serve the smaller `emon.wasm`.
Building the npm package from source with `bb package --host js` requires
Python 3 for dictionary generation. Applications need no Python runtime.

```js
import { Emon } from '@3sln/emon'
import { interpretOcr } from '@3sln/emon/interpret'
import { SHARD as generic } from '@3sln/emon/lexicons/sv/generic'
import { SHARD as receiptLabels } from '@3sln/emon/lexicons/sv/receipt'
import { SHARD as dates } from '@3sln/emon/lexicons/sv/document'

const emon = await Emon.load('/interpret.wasm')
const receipt = interpretOcr(emon, reading, [generic, receiptLabels, dates], {
  localeGuess: 'sv-SE'
})
for (const section of receipt.sections) {
  for (const table of section.tables) {
    if (table.annotations.role !== 'line_items') continue
    for (const row of table.rows) {
      const cells = Object.fromEntries(row.cells.map(c => [c.column, c.value]))
      console.log(section.page, cells.description, cells.line_total, row.children ?? [])
    }
  }
}
```

Each `@3sln/emon/lexicons/<locale>/<context>` module exports a `SHARD` string.
The paths follow the Rust module names, including `fi`, `nb`, `nn`, `da`,
`sv` and `is`. Include the base language alongside a region such as `en_us`.
Pass one string directly or combine built-in and custom strings in an array. For all built-ins, import
`{ EVERYTHING }` from `@3sln/emon/lexicons/everything` and pass it directly
as the third argument to `interpretOcr`, `resolveDocument` or `resolvePdf`.

Supply the parsed normalized OCR reading and UTF-8 dictionary shard strings.
Each word needs its original page, line, nonnegative run ID, centipoint box
`[left, top, right, bottom]`, confidence from 0 to 1000, and text. This path
consumes OCR observations only. Use `resolveDocument` for mixed PDFs or
digital text with operator locations. A converted Model lacks those inputs.

The synchronous `interpretOcr` adapter limits a batch to 8,192 words, 1,024 Unicode
scalars per word, and 262,144 input cells including ten metadata cells per
word. It conservatively counts UTF-16 units for the batch limit. The combined
dictionary is limited to 4 MiB of UTF-8. Split unusually long documents at
page boundaries. Run the SDK in a worker for large batches. The
[comparison report](../tools/context/GRAPH.md) gives measured memory and
latency, including a 2,048-item receipt.
