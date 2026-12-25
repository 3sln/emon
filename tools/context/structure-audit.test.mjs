import assert from 'node:assert/strict'
import test from 'node:test'
import { audit } from './structure-audit.mjs'
import { bodyAmounts, matches, paymentSources, quantity, reason, rupiah } from './score-cord-payments.mjs'

test('CORD payment references distinguish thousands, cents and absent values', () => {
  for (const raw of ['Rp. 19,500', '19.500,00', '19500.00', '19 500']) {
    assert.equal(rupiah(raw), '19500.00')
  }
  assert.equal(rupiah('0'), '0.00')
  assert.equal(rupiah('-4,500'), '-4500.00')
  assert.equal(rupiah('-'), null)
  assert.equal(rupiah(['10', '20']), null)
})

test('a split payment needs both sources and matching document ranges', () => {
  const parts = { fieldId: 3, value: '15000', amount: '15000.00',
    valueWord: 4, valueEnd: 5, continuationWord: 8, continuationEnd: 9 }
  const sources = [{ word: 4 }, { word: 8 }]
  const row = { ...parts, selected: true, role: 'total', sources }
  const field = { ...parts, kind: 'field', key: 'total', sourceNode: 1 }
  const body = { id: 1, text: '000', metadata: [field] }
  const data = { document: { body }, index: { sources, context: { rows: [row] },
    facets: [{ node: 1, key: 'total', metadata: 0 }] } }
  assert.deepEqual([...paymentSources(data)], [3])
  data.index.sources = sources.slice(0, 1)
  assert.equal(paymentSources(data).size, 0)
  data.index.sources = sources
  field.continuationWord = 7
  assert.equal(paymentSources(data).size, 0)
  field.continuationWord = 8
  row.sources = [...sources].reverse()
  assert.equal(paymentSources(data).size, 0)
})

test('quantity labels and prices have distinct comparisons', () => {
  for (const value of ['4', '(4', '4.00xITEMS', '(Qty=4.00)']) assert.equal(quantity(value), '4')
  assert.equal(quantity('0'), '0')
  for (const value of ['4.50', '1,260.00', '4%', ['4'], '-4']) assert.equal(quantity(value), null)
  const row = { role: 'item_count', selected: true, value: '04', fieldId: 7 }
  const products = { ...row, role: 'product_count', value: '2' }
  assert(matches([row, products], 'item_count', '4'))
  assert(matches([row, products], 'product_count', '2'))
  assert.equal(reason([products], 'item_count', '2'), 'missing')
  assert(!matches([row, row], 'item_count', '4'))
  assert.equal(reason([row], 'total', '4.00'), 'missing')
  const field = { kind: 'field', key: row.role, fieldId: 7, sourceNode: 1, value: '04' }
  const body = { id: 1, text: 'TOTAL (04 items)', metadata: [field] }
  const data = { document: { body }, index: { context: { rows: [row] }, facets: [{ node: 1, key: row.role, metadata: 0 }] } }
  assert.deepEqual([...paymentSources(data)], [7])
  field.value = '4'
  assert.equal(paymentSources(data).size, 0)
})

test('one selected amount must agree with the reference', () => {
  const total = { role: 'total', selected: true, amount: '20.00' }
  const wrong = { ...total, amount: '19.00' }
  assert(matches([total, { ...wrong, selected: false }], 'total', '20.00'))
  assert(!matches([total, wrong], 'total', '20.00'))
  assert(!matches([wrong], 'total', '20.00'))
  assert(!matches([], 'total', '20.00'))
  assert.equal(reason([total, wrong], 'total', '20.00'), 'duplicate')
  assert.equal(reason([{ ...wrong, alternatives: [{ ...total, selected: false }] }], 'total', '20.00'), 'alternative')
  assert.equal(reason([total], 'cash', '20.00'), 'otherRole')
  assert.equal(reason([wrong], 'total', '20.00'), 'wrong')
  assert.equal(reason([], 'total', '20.00'), 'missing')
})

test('visible amounts come from body text, including standalone grouped amounts', () => {
  const body = { children: [
    { text: 'cash Rp10,000' }, { text: '1 500' }, { text: '-500' },
    { text: 'ref200', metadata: [{ amount: '99.00' }] }
  ] }
  assert.deepEqual([...bodyAmounts(body)], ['10000.00', '1500.00', '-500.00'])
})

test('payment scoring requires an indexed source with text', () => {
  const field = { kind: 'field', fieldId: 7, key: 'cash', sourceNode: 1, value: '50.000', amount: '50000.00' }
  const body = { id: 0, children: [{ id: 1, text: '50,000', metadata: [field] }] }
  const row = { selected: true, fieldId: 7, role: 'cash', value: '50.000', amount: '50000.00' }
  const data = { document: { body }, index: { context: { rows: [row] }, facets: [{ node: 1, key: 'cash', metadata: 0 }] } }
  assert.deepEqual([...paymentSources(data)], [7])
  for (const key of ['amount', 'role', 'value', 'selected']) {
    const old = row[key]
    row[key] = null
    assert.equal(paymentSources(data).size, 0, key)
    row[key] = old
  }
  field.binding = 'unbound'
  assert.equal(paymentSources(data).size, 0)
  delete field.binding
  field.sourceNode = 0
  assert.equal(paymentSources(data).size, 0)
  field.sourceNode = 1
  data.index.facets[0].metadata = 1
  assert.equal(paymentSources(data).size, 0)
})

function receipt() {
  const items = ['Tea', '10.000'].map((value, i) => ({
    kind: 'cell', key: i ? 'line_total' : 'description', tableId: 0, row: 0,
    value, valueWord: i, valueEnd: i + 1
  }))
  const cells = items.map((m, i) => ({ id: i + 3, kind: 'cell', metadata: [m], text: m.value }))
  const table = { id: 1, kind: 'table', metadata: [{ kind: 'table', key: 'line_items', tableId: 0 }],
    children: [{ id: 2, kind: 'row', children: cells }] }
  const body = { id: 0, kind: 'document', children: [table] }
  const rows = [{ cells: items.map(m => ({ ...m, column: m.key })) }]
  const index = {
    context: { sections: [{ tables: [{ annotations: { role: 'line_items' }, rows }] }] },
    facets: [{ key: 'line_items', node: 1, metadata: 0 }]
  }
  const document = { body, pages: [{}] }
  const base = structuredClone(document)
  const run = (menu = [{ nm: 'TEA', price: '10000' }]) => audit(base, { document, index }, menu)
  return { cells, table, body, document, index, rows, run }
}

test('a resolved pair needs distinct cells, even when the index points at a table', () => {
  const { cells, run } = receipt()
  assert.equal(run().complete, 1)
  assert.equal(run().inText, 1)
  cells[0].metadata.push(...cells.pop().metadata)
  const r = run()
  assert.equal(r.together, 1)
  assert.equal(r.tokensChanged, 1)
  assert.equal(r.collapsed, 1)
  assert.equal(r.strict, 0)
  assert.equal(r.preserved, 0)
  assert.equal(r.changed, 1)
})

test('aligned price-first paragraphs are candidates only', () => {
  const { body, table, cells, index, run } = receipt()
  body.children = [...cells].reverse()
  body.metadata = table.metadata
  index.facets[0].node = 0
  cells.forEach((c, i) => {
    c.kind = 'paragraph'
    c.at = [[1, 40 * i, 5, 40 * i + 20, 10]]
  })
  assert.equal(run().textChanged, 1)
  assert.equal(run().tokensChanged, 0)
  assert.equal(run().goldPriceFirst, 1)
  assert.equal(run().preserved, 0)
  cells[1].at[0][0] = 2
  assert.equal(run().adjacent, 0)
})

test('a furniture target resolves, but is outside the grid', () => {
  const { document, cells, index, run } = receipt()
  const footer = cells.pop()
  delete footer.kind
  document.furniture = [footer]
  index.facets.push({ key: 'line_total', node: footer.id, metadata: 0 })
  assert.equal(run().broken, 0)
  assert.equal(run().furnitureRows, 1)
  assert.equal(run().outside, 1)
  index.facets.at(-1).metadata = 1
  assert.equal(run().broken, 1)
})

test('grid-derived ledgers can exist without context sections', () => {
  const { table, index, run } = receipt()
  table.metadata[0].key = index.facets[0].key = 'transactions'
  table.metadata[0].balanceMatches = 5
  index.context.sections = []
  assert.equal(run().ledgers, 1)
  assert.equal(run().strict, 1)
})

test('missing cell metadata cannot silently improve the rates', () => {
  const { cells, run } = receipt()
  cells.pop()
  assert.throws(run, /cell mismatch/)
})

test('a semantic key requires a matching physical term and definition in order', () => {
  const { body, run } = receipt()
  const label = { id: 5, kind: 'paragraph', text: 'Ward' }
  const value = { id: 6, kind: 'paragraph', text: 'ICU', metadata: [
    { kind: 'field', key: 'ward', label: 'Ward', labelNode: 5 }
  ] }
  body.children.push({ id: 7, kind: 'deflist', children: [label, value] })
  assert.equal(run().paragraphFields, 1)
  label.kind = 'term'
  value.kind = 'definition'
  assert.equal(run().definitionPairs, 1)
  body.children.at(-1).children.reverse()
  assert.equal(run().definitionPairs, 0)
})

test('a header label above a body value is distinct from a broken horizontal pair', () => {
  const { table, cells, run } = receipt()
  const header = { id: 5, kind: 'rowgroup', role: 'head', children: [
    { id: 6, kind: 'row', children: [{ id: 7, kind: 'cell', text: 'Amount' }] }
  ] }
  table.children = [header, { id: 8, kind: 'rowgroup', role: 'body', children: table.children }]
  cells[1].metadata.push({ kind: 'field', key: 'amount', label: 'Amount', labelNode: 7 })
  assert.equal(run().splitField, 1)
  assert.equal(run().headerField, 1)
  header.role = 'body'
  assert.equal(run().headerField, 0)
})

test('separate payment words in the same cell count once even with matching labels', () => {
  const { cells, run } = receipt()
  const price = { kind: 'field', key: 'subtotal', amount: '10.00', valueWord: 0,
    label: 'Subtotal', labelNode: cells[0].id }
  const fields = cells[1].metadata
  fields.push(price, { ...price, key: 'total' }, { ...price, kind: 'alternative', valueWord: 2 })
  assert.equal(run().sharedAmountCells, 0)
  fields.push({ ...price, key: 'tax', valueWord: 2 }, { ...price, key: 'cash', valueWord: 3 })
  assert.equal(run().sameRowFields, 4)
  assert.equal(run().sharedAmountCells, 1)
})

test('wrapped descriptions must point to a surviving continuation cell', () => {
  const { cells, table, run } = receipt()
  table.children.push({ id: 5, kind: 'row', children: [{ id: 6, kind: 'cell', text: 'Green' }] })
  cells[0].metadata[0].continuationNode = 6
  assert.equal(run().badLinks, 0)
  cells[0].metadata[0].continuationNode = cells[1].id
  assert.equal(run().badLinks, 1)
  cells[0].metadata[0].continuationNode = -1
  assert.equal(run().badLinks, 1)
})

test('a continuation in prose must target the following sibling paragraph', () => {
  const { body, cells, run } = receipt()
  const head = cells.shift()
  head.kind = 'paragraph'
  head.metadata[0].continuationNode = 6
  body.children.push(head, { id: 6, kind: 'paragraph', text: 'Green' })
  assert.equal(run().badLinks, 0)
  body.children.splice(-1, 0, { id: 7, kind: 'paragraph', text: 'Coffee' })
  assert.equal(run().badLinks, 1)
})

test('a coded purchase spans exactly two adjacent rows without inflating same-row coverage', () => {
  const { cells, table, rows, run } = receipt()
  const lower = { id: 5, kind: 'row', children: [cells.pop()] }
  table.children.push(lower)
  function add(id, key, value, target) {
    const m = { kind: 'cell', key, tableId: 0, row: 0, value, valueWord: id, valueEnd: id + 1 }
    rows[0].cells.push({ ...m, column: key })
    target.push({ id, kind: 'cell', metadata: [m], text: value })
  }
  add(6, 'quantity', '2', cells)
  add(7, 'unit_price', '5.000', cells)
  add(8, 'item_code', '123456', lower.children)
  const result = run()
  assert.equal(result.codedPairs, 1)
  assert.equal(result.goldCodedPairs, 1)
  assert.equal(result.intact, 0)
  assert.equal(result.preserved, 0)
  assert.equal(result.goldSplit, 1)
  lower.children[1].text = '654321'
  assert.equal(run().codedPairs, 0)
  lower.children[1].text = '123456'
  table.children.splice(1, 0, { id: 9, kind: 'row', children: [] })
  assert.equal(run().codedPairs, 0)
})

test('a quantity needs a third cell on the same physical row', () => {
  const { cells, rows, table, run } = receipt()
  assert.equal(run().countedPairs, 0)
  const m = { kind: 'cell', key: 'quantity', tableId: 0, row: 0, value: '2', valueWord: 2, valueEnd: 3 }
  rows[0].cells.push({ ...m, column: 'quantity' })
  cells[0].metadata.push(m)
  assert.equal(run().countedPairs, 1)
  assert.equal(run().inlineCounts, 1)
  assert.equal(run().sameRowCounts, 1)
  assert.equal(run().intact, 1)
  assert.equal(run().separateCounts, 0)
  cells.push({ id: 5, kind: 'cell', metadata: [cells[0].metadata.pop()], text: '2' })
  assert.equal(run().separateCounts, 1)
  const tea = { nm: 'Tea', price: '10,000', cnt: '2' }
  const other = { ...tea, cnt: '3' }
  assert.equal(run([tea]).referenceCounts, 1)
  assert.equal(run([tea]).correctCounts, 1)
  assert.equal(run([tea]).separateCorrectCounts, 1)
  assert.equal(run([tea]).alignedCorrectCounts, 1)
  assert.equal(run().inlineCounts, 0)
  assert.equal(run([other]).wrongCounts, 1)
  assert.equal(run([tea, other]).referenceCounts, 0)
  table.children.push({ id: 6, kind: 'row', children: [cells.pop()] })
  assert.equal(run().separateCounts, 0)
  assert.equal(run().displacedCounts, 1)
  assert.equal(run([tea]).correctCounts, 1)
  assert.equal(run([tea]).alignedCorrectCounts, 0)
  m.binding = 'unbound'
  assert.equal(run().unplacedCounts, 1)
  assert.equal(run().displacedCounts, 0)
})

test('inferred quantities must reach the description and never count as printed cells', () => {
  const { cells, rows, run } = receipt()
  const tea = { nm: 'Tea', price: '10000', cnt: '1' }
  rows[0].annotations = { inferredQuantity: 1, quantityInference: 'balanced-item-count' }
  assert.equal(run([tea]).missingInferenceBindings, 1)
  Object.assign(cells[0].metadata[0], rows[0].annotations)
  const result = run([tea])
  assert.equal(result.missingInferenceBindings, 0)
  assert.equal(result.correctInferredCounts, 1)
  assert.equal(result.correctCounts, 0)
  assert.equal(result.countedPairs, 0)
  assert.equal(run([{ ...tea, cnt: '2' }]).wrongInferredCounts, 1)
  rows[0].annotations.inferredQuantity = 0
  assert.throws(() => run(), /invalid quantity inference/)
})

test('a CORD discount is compared without its sign', () => {
  const row = { selected: true, role: 'discount', amount: '-5000.00' }
  assert(matches([row], 'discount', '5000.00'))
  assert(matches([{ ...row, amount: '5000.00' }], 'discount', '5000.00'))
  assert(!matches([{ ...row, role: 'total' }], 'total', '5000.00'))
})

test('an amount due stands for the CORD total only when no total is selected', () => {
  const due = { selected: true, role: 'amount_due', amount: '23000.00' }
  assert(matches([due], 'total', '23000.00'))
  assert(!matches([due, { selected: true, role: 'total', amount: '20000.00' }], 'total', '23000.00'))
  assert(!matches([due], 'subtotal', '23000.00'))
})
