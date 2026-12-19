# Which documents should Emon tackle next?

## Recommendation

Start with **purchase orders and delivery notes**, paired with the invoices
Emon already sees. Then add order confirmations, packing lists and remittance
advices. For a consumer-facing app, start instead with **payslips and utility
bills**. For an app that fills travel forms or redacts uploaded files, start
with **passport data pages**.

This is a product hypothesis for an embeddable, multilingual SDK. The ranking
weighs repeated manual work, what a customer can do with the result, how often
the document can check its own readings, reuse of existing capabilities, and
the cost of obtaining representative examples. It assumes the customer has
PDFs, scans or phone images. The sources below establish real workflows and
formats. They do not establish market size, regional adoption or willingness
to pay. A customer already receiving structured order messages has much less
reason to OCR the same order.

## Priority for a general-purpose SDK

| Priority | Documents | First useful result | Main failure to test |
| --- | --- | --- | --- |
| 1 | Purchase orders, sales orders, order confirmations | Import orders into a seller's system and show changes to quantity, price, delivery date and terms | Buyer and seller IDs swapped, revisions double-counted, line IDs confused with SKUs |
| 2 | Delivery notes, goods receipts, packing lists, proof of delivery | Match shipments to open orders, expose shortages and damaged goods | Ordered, dispatched, accepted and returned quantities conflated |
| 3 | Remittance advice, credit and debit notes, payment confirmations | Allocate a payment across invoices and explain deductions | Treating a payment instruction as settlement or subtracting a credit twice |
| 4 | Quotations, estimates, pro formas, repair bids | Compare offers by item, unit, validity and exclusions, then prefill a PO | Options or subtotals counted as committed purchases |
| 5 | Payslips, employment letters, annual earnings certificates | Prefill income forms and let a reviewer inspect the relevant pay periods | Current and cumulative earnings confused, multiple jobs merged |
| 6 | Utility, telecom and municipal bills | Extract the service address, billing period, meter readings and usage | Mailing address mistaken for service address, estimated usage treated as measured |
| 7 | Contracts, leases, renewals, amendments | Find parties, term dates, deposits, notice language and signature blocks | Superseded terms promoted to current facts, conditional dates presented as fixed |
| 8 | Bills of lading, air waybills, origin certificates, customs forms | Assemble shipment records from multilingual trade packets | Master and house references mixed, package counts read as units |
| 9 | Passport data pages, then selected licence and ID families | Prefill or redact names, dates, issuing country and identifiers locally | Check digits taken as proof of authenticity, missed duplicate identifiers |
| 10 | Insurance schedules, claim statements and benefit explanations | Link parties, coverage periods and billed, allowed and paid amounts | Patient responsibility confused with a bill or prior payment |
| 11 | Work orders, service reports, timesheets and inspection forms | Link equipment, labour, parts, measurements, checks and sign-off | Handwritten changes, unchecked boxes and blank signatures |
| 12 | Safety data sheets, certificates of analysis and product specifications | Index product, revision, section, batch, measurement, limit and unit | Wrong units, comparison operators or revision attached to a value |

Ranks 5 through 12 are especially sensitive to the application. A distributor
with a willing pilot customer could justify moving safety data sheets or
certificates of analysis to the top. A travel app should also consider
itineraries, booking confirmations, boarding passes and rental agreements.
A personal archive could link warranties, serial numbers and return deadlines
to receipts. A developer doing document search may get more from contracts,
annual reports and manuals than from any fixed form.

## Why purchase orders lead

An order requests 12 cases at EUR 30 per case. A dispatch note lists eight,
a receiving record accepts seven and flags one as damaged, and the invoice
bills eight. The consumer needs four observations, each with a source, plus
a possible discrepancy. Collapsing them to a single quantity destroys the
useful information. None alone proves what should be paid.

An order number plus supplier and line reference is a strong join candidate.
The same product description alone is weak. Case-to-unit conversions need a
printed conversion factor. Preserve conflicting identifiers and allow
one-to-many links for partial shipments, consolidated invoices and returns.
Keep matching across files in an optional consumer layer. A caller processing
one document still gets a useful result without retaining the entire bundle.

[Peppol ordering](https://docs.peppol.eu/poacc/upgrade-3/profiles/28-ordering/)
and [despatch advice](https://docs.peppol.eu/poacc/upgrade-3/profiles/30-despatchadvice/)
provide concrete examples of the distinction between order, seller response
and shipment. Use their concepts as a vocabulary and a source of test cases.
Where a structured message is available, accept that evidence directly and
compare it with the visible document.

## Regional pilot choices

These are example workflows to recruit for, not claims of measured demand.

| Region | First packet to collect | What the region adds |
| --- | --- | --- |
| Hong Kong | Bilingual packing list, air waybill, delivery order | Traditional Chinese and English names for the same party, carrier references. [Hong Kong Customs](https://www.customs.gov.hk/en/service-enforcement-information/cargo-clearance/import-export-clearance/index.html) |
| Mainland China | Supplier PO, packing list, transport document | Simplified Chinese, mixed Latin part codes, model and quantity columns. [Chinese customs declaration measures](https://www.mofcom.gov.cn/zcfb/zgdwjjmywg/art/2025/art_703b3595d0b540a3aec57766577e5481.html) |
| Japan | Quotation, order and delivery slip, followed by import papers | Japanese date forms, full-width codes, seals over typed text. [Japan Customs](https://www.customs.go.jp/english/c-answer_e/imtsukan/1107_e.htm) |
| South Korea | Order, transaction detail sheet and packing list | Hangul and Latin identifiers, supplier references, amounts in won. [Korea Customs Service](https://www.customs.go.kr/kcs/cm/cntnts/cntntsView.do?cntntsId=817&mi=2819) |
| Finland, Sweden, Norway, Denmark and Iceland | Order, order response and dispatch advice, plus a utility bill pilot | Finnish and Swedish on the same form, currencies, decimals and unit abbreviations. [Finland State Treasury](https://www.valtiokonttori.fi/en/getting-to-know-peppol-part-2-order-processes-in-the-peppol-network/) |
| Rest of Europe | Supplier orders, credit notes, payslips, lease schedules | Distinguish local tax and party identifiers. Separate pay periods from payment dates. [UK payroll example](https://www.gov.uk/running-payroll/payslips) |
| Mexico and Brazil | Delivery and transport paperwork paired with the electronic original | Separate the shipment from the tax record. Use XML where supplied. [Mexico SAT Carta Porte](https://wwwmat.sat.gob.mx/consultas/68823/complemento-carta-porte-) and [Brazil DACTE](https://www.cte.fazenda.gov.br/PORTAL/exibirArquivo.aspx?conteudo=yIxPYTwmPQM%3D#page=7) |
| Other Latin America | Local purchase orders, dispatch guides and payroll statements | Country packs for local terms, tax identifiers and currencies. Test Chile, Colombia and Peru separately before grouping Spanish-language results. |
| US and Canada | PO, receiving record and remittance advice, plus English and French income documents | Province and state variation, CAD versus USD, gross pay versus annual figures. [US export documents](https://www.trade.gov/common-export-documents) and [Canadian income documentation example](https://www.canada.ca/en/financial-consumer-agency/services/mortgages/preapproval-qualify-mortgage.html) |
| Other useful coverage | Indian and Southeast Asian supplier packets, Arabic and English delivery notes | Indian digit grouping, multilingual forms, right-to-left labels with left-to-right IDs. Start when a partner can supply varied examples. |

## Identity and specialist documents

Passports are the best first identity experiment. [ICAO Doc 9303, Part 4](https://www.icao.int/sites/default/files/publications/DocSeries/9303_p4_cons_en.pdf)
defines a machine-readable zone for passport data pages. Check its structure
and digits, compare it with visually printed fields and keep both spellings.
Transliteration differences are expected. Preserve century ambiguity and
separate nationality from issuing country. A clean read establishes no
authenticity or ownership. For redaction, include the machine-readable zone
as well as repeated printed fields.

Driving licences need a jurisdiction and generation strategy. A narrow
US/Canada pilot could compare the visible text with PDF417 data where
present, using the [AAMVA card design standard](https://aamva.org/getmedia/feab821e-baa5-4524-b865-3eb172b51acd/2026-DLID-Card-Design-Standard.pdf#page=45).
Emon's barcode figure classification does not decode the payload. A separate
decoder can stay optional. Test both sides, glare, cut corners and unsupported
formats. Use authorized specimens and synthetic cases, avoid retaining real
personal data in fixtures, and expose incomplete redaction coverage.

Two other structured examples are the [CMS explanation of benefits](https://www.cms.gov/initiatives/your-patient-rights/medical-bill-rights/get-help/guides-resources/read-explanation-benefits)
and the [OSHA safety data sheet](https://www.osha.gov/sites/default/files/publications/OSHA3514.pdf).
Both reward section-aware extraction and evidence links. Keep medical,
safety and eligibility judgments outside extraction.

## First engineering and validation work

1. **Map parties and references.** Keep names, addresses and IDs generic.
   Annotate their roles within a section, including buyer, supplier, payer,
   consignee, ship-to and bill-to. An invoice can cite a PO without being one.
   At commit `98f37a16`, the four built-in `order_number` labels are all
   English. Generic Chinese already includes both scripts for totals. Add
   region-specific labels where they differ and test mixed-language documents.
2. **Annotate table columns.** Add line reference, buyer and seller product
   codes, ordered, shipped and received quantities, unit, pack size, unit
   price, line amount and requested versus actual dates. Use section-owned
   tables and repeatable facets. Keep unclassified rows. The current shard
   format supplies vocabulary. New roles and contextual rules need Kin work.
3. **Recruit before scaling.** Ask pilot teams for monthly volume, entry time,
   error cost, structured originals available, review requirements and sample
   access. Estimate hours saved as eligible monthly documents times the
   difference between current handling time and review time, divided by 60
   when measured in minutes. Include corrections and failed extractions.
4. **Run a blinded pilot.** Start with a Nordic buyer and a bilingual Asian or
   Latin American supplier. Split by organization and template family before
   tuning. Hold out entire trading relationships and keep duplicate scans and
   electronic originals together. Include unrelated lookalikes, cancellations,
   partial deliveries, returns and multi-order invoices. Benchmark text PDFs,
   scans and phone photos separately. Require human review of reference labels.
5. **Decide on evidence.** Report required-field exact matches, role swaps,
   whole-row precision and recall, false links, abstentions, source offsets and
   boxes, manual correction time, peak browser memory and latency. Compare
   against the existing generic parser and manual entry. Break results down by
   language and supplier. Treat a confidently wrong link as a higher-cost
   error than sending a row for review. Expand the pack that saves the most
   review time at an acceptable false-match rate for the customer.
