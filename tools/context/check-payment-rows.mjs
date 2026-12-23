// Offline regression against resolved issue outputs from the structure audit.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { paymentSources, rupiah } from './score-cord-payments.mjs'

const root = process.argv[2]
assert(root, 'Pass the structure audit directory')
const payment = { subtotal: 15909, tax: 1591, total: 17500, cash: 20000, change: 2500 }
const displaced = { total: 'cash', cash: 'change' }
summary('issue_49-cord-072-single-mlkit', payment, 'table', displaced)
summary('cordtest_72', payment, 'list', displaced)

function collectNodes(document) {
  const nodes = new Map()
  function collect(node, row, parent) {
    if (node.kind === 'row') row = node.id
    nodes.set(node.id, { node, row, parent })
    node.children?.forEach(child => collect(child, row, node))
  }
  collect(document.body)
  return nodes
}

// Keep physical text intact even when a second OCR reading wins the field.
function summary(id, expected, layout, rivals) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const used = new Set()
  for (const [key, price] of Object.entries(expected)) {
    const hits = index.facets.filter(f => f.key === key)
    const context = id + ' ' + key
    assert.equal(hits.length, 1, context)
    const { node, row, parent } = nodes.get(hits[0].node)
    const field = node.metadata[hits[0].metadata]
    assert.equal(field.kind, 'field', context)
    assert.equal(field.key, key, context)
    assert.equal(field.amount, price.toFixed(2), context)
    assert.equal(field.sourceNode, node.id, context)
    const selected = index.context.rows.find(r => r.fieldId === field.fieldId && r.selected)
    assert.equal(selected.value, field.value, context)
    assert.equal(selected.label, field.label, context)
    const label = nodes.get(field.labelNode)
    if (layout === 'table') {
      assert(row != null && !used.has(row), context)
      used.add(row)
      assert.equal(label.row, row, context)
    } else if (layout === 'list') {
      assert.equal(node.kind, 'definition', context)
      assert.equal(label.node.kind, 'term', context)
      assert.equal(parent.kind, 'deflist', context)
      assert.equal(parent.children[parent.children.indexOf(node) - 1]?.id, label.node.id, context)
    }
    if (rivals) {
      assert.equal(node.text, field.value, context)
      assert.equal(label.node.text, field.label, context)
      if (key === 'tax') assert.equal(field.edits, layout === 'table' ? 1 : 0)
      if (rivals[key]) assert(node.metadata.some(m => m.kind === 'alternative' &&
        m.fieldId === field.fieldId && m.key === rivals[key] && m.amount === field.amount), context)
    } else if (id === 'cordvalidation_4' && key === 'cash') {
      assert.equal(node.text, 'Pay Cash 50,000')
      assert.equal(field.value, '50.000')
    } else if (key === 'change' && node.text.startsWith(':')) {
      assert.equal(node.text, ':' + field.value, context)
    } else if (id === 'cordvalidation_11' && key === 'tax') {
      assert.equal(node.text, '8.100')
      assert.equal(field.value, '8,100')
    } else if (id === 'cordtest_85' && key === 'tax') {
      assert.equal(node.text, '17 1. 950')
      assert.equal(field.value, '17.950')
    } else {
      assert.equal(node.text.replaceAll(' ', ''), field.value.replaceAll(' ', ''), context)
    }
  }
  console.log(id, 'verified', Object.keys(expected).join(', '))
}

summary('cordtest_36', { total: 40000 }, 'table')
summary('cordtest_36', { cash: 100000, change: 60000 }, 'list')
summary('cordtest_96', { total: 41000 }, 'table')
summary('cordtest_96', { cash: 50000, change: 9000 }, 'list')
summary('cordvalidation_4', { total: 41000 }, 'table')
summary('cordvalidation_4', { cash: 50000, change: 9000 })
summary('cordtest_80', { subtotal: 25000, total: 25000, cash: 25000, change: 0 }, 'list')
summary('cordvalidation_20', { total: 16500, cash: 20000, change: 3500 }, 'list')
summary('cordvalidation_75', { total: 66500, cash: 100000, change: 33500 }, 'table')
summary('cordtest_85', { subtotal: 179500, tax: 17950 }, 'table')
summary('cordtest_85', { total: 197450 })
summary('cordvalidation_2', { subtotal: 18181, total: 20000, cash: 100000, change: 80000 }, 'table')
summary('cordvalidation_50', { total: 26000, cash: 26000, change: 0 }, 'table')
summary('issue_30-pp', { total: 174600 }, 'table')
summary('issue_58-sg-044-pp', { subtotal: 77 }, 'table')

// Repeated captures can have identical totals on distinct pages.
for (const [id, role, pages, winner, other] of [
  ['issue_30-pp', 'total', [1], '174600.00', '19400.00'],
  ['issue_31-pp', 'total', [2, 3], '174600.00', '19400.00'],
  ['issue_58-sg-044-pp', 'subtotal', [1], '77.00', '24.00']
]) {
  const { index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const rows = index.context.rows.filter(r => r.selected && r.role === role)
  assert.deepEqual(rows.map(r => r.page), pages, id)
  assert(rows.every(r => r.amount === winner), id)
  assert(rows.some(r => r.alternatives?.some(a => !a.selected && a.amount === other)), id)
}

// The reconstruction may omit a word that is still present in the OCR.
// Check recovered values and their original word evidence independently.
for (const [id, total, change] of [
  ['cordtest_36', '40000.00', '60000.00'],
  ['cordtest_96', '41000.00', '9000.00'],
  ['cordvalidation_4', '41000.00', '9000.00'],
  ['cordvalidation_47', '42000.00', '8000.00']
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  for (const [key, amount] of [['total', total], ['change', change]]) {
    const rows = index.context.rows.filter(r => r.selected && r.role === key)
    assert.deepEqual(rows.map(r => r.amount), [amount], id)
    const row = rows[0]
    const facets = index.facets.filter(f => f.key === key)
    assert.equal(facets.length, 1, id)
    const field = nodes.get(facets[0].node).node.metadata[facets[0].metadata]
    assert.equal(field.fieldId, row.fieldId, id)
    assert.equal(field.amount, amount, id)
    if (key === 'change') {
      assert.equal(row.valueStartScalar, 1, id)
      assert(row.sources.some(s => s.word === row.valueWord && s.run === row.run &&
        s.page === row.page && s.box[2] > s.box[0] && s.box[3] > s.box[1]), id)
    }
  }
}

for (const [id, key, value, printed] of [
  ['cordtest_42', 'tax', '1.500', '1,500'],
  ['cordtest_66', 'change', '10.000', '10,000'],
  ['cordvalidation_17', 'subtotal', '20.000', '20,000'],
  ['cordvalidation_17', 'change', '80.000', '80,000']
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const facets = index.facets.filter(f => f.key === key)
  assert.equal(facets.length, 1, id)
  const { node, row } = nodes.get(facets[0].node)
  const field = node.metadata[facets[0].metadata]
  assert.equal(node.text, printed, id)
  assert.equal(field.value, value, id)
  assert.equal(field.sourceNode, node.id, id)
  assert(row != null && row === nodes.get(field.labelNode).row, id)
}

// An unlabelled subtotal must have its own price in the item-count row.
// Equal amounts alone never justify sharing a source with the total.
for (const [id, expected] of [
  ['cordtest_36', '40000.00'],
  ['cordtest_96', '41000.00'],
  ['cordvalidation_4', '41000.00'],
  ['cordvalidation_47', '42000.00']
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  function source(key) {
    const hits = index.facets.filter(f => f.key === key)
    assert.equal(hits.length, 1, id + ' ' + key)
    const { node, row } = nodes.get(hits[0].node)
    const field = node.metadata[hits[0].metadata]
    assert.equal(field.sourceNode, node.id, id)
    assert(row != null, id)
    return { node, row, field }
  }
  const count = source('item_count'), sub = source('subtotal'), total = source('total')
  assert.equal(count.row, sub.row, id)
  assert.notEqual(sub.row, total.row, id)
  assert.equal(total.row, nodes.get(total.field.labelNode).row, id)
  assert.equal(sub.field.amount, expected, id)
  assert.equal(total.field.amount, expected, id)
  assert.notEqual(sub.field.valueWord, total.field.valueWord, id)
  assert.notEqual(sub.node.id, total.node.id, id)
  assert.equal(sub.field.labelNode, undefined, id)
  if (id === 'cordtest_36') {
    const { sourceIds, observations } = index.priceRows
    for (const [part, kind] of [[sub, 'upper'], [total, 'lower']]) {
      const observation = observations.find(o => o.id === sourceIds[part.field.valueWord])
      assert.equal(observation.kind, kind)
      assert.equal(part.node.text, observation.text)
      assert.deepEqual(part.node.at, [[observation.page, ...observation.box.map(n => n / 100)]])
    }
    assert(sub.node.at[0][2] < total.node.at[0][2])
  }
}
summary('cordvalidation_47', { cash: 50000, change: 8000 }, 'list')

// Keep a viable two-crop plan intact even if the first band looks tall.
summary('cordtest_35', { total: 54000, cash: 104000 }, 'table')
{
  const { index, document } = JSON.parse(readFileSync(join(root, 'cordtest_35.resolved.json')))
  const nodes = collectNodes(document)
  for (const [role, amount, kind] of [['total', '54000.00', 'upper'], ['cash', '104000.00', 'lower']]) {
    const rows = index.context.rows.filter(r => r.selected && r.role === role)
    assert.deepEqual(rows.map(r => r.amount), [amount], role)
    const source = index.priceRows.sourceIds[rows[0].valueWord]
    const reading = index.priceRows.observations.find(o => o.id === source)
    assert.equal(reading.kind, kind)
    const { node } = nodes.get(index.facets.find(f => f.key === role).node)
    assert.equal(node.text, reading.text)
    assert.deepEqual(node.at, [[reading.page, ...reading.box.map(n => n / 100)]])
    assert(index.priceRows.observations.some(o => o.region === reading.region && o.kind === 'merged'))
    assert(index.priceRows.observations.some(o => o.region === reading.region && o.kind === 'alternative'))
  }
}

// These pairs were each represented by a single row with two strings per cell.
summary('cordtest_8', { tax: 4545, rounding: 0 }, 'table')
summary('cordvalidation_9', { cash: 20000, change: 0 }, 'table')
summary('cordvalidation_11', { card_payment: 89100, change: 0 }, 'table')
summary('cordvalidation_85', { subtotal: 13636, tax: 1364 }, 'table')
summary('cordvalidation_91', { subtotal: 40000, tax: 4000 }, 'table')
summary('cordvalidation_25', { tax: 18900 }, 'list')
summary('cordvalidation_37', { tax: 6364 }, 'table')
summary('cordvalidation_11', { tax: 8100 }, 'table')

// A clipped price or a misread percentage is a competing interpretation
// of one occurrence. Keep it visible from the winning document field.
for (const [id, key, amount, rival] of [
  ['cordtest_5', 'cash', '31000.00', '31.00'],
  ['cordtest_88', 'total', '47000.00', '47.00'],
  ['cordvalidation_80', 'total', '25000.00', '25.00'],
  ['cordtest_94', 'tax', '12733.00', '10096.00'],
  ['cordtest_95', 'tax', '5618.00', '10.00'],
  ['cordvalidation_48', 'tax', '5592.00', '10.00']
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const rows = index.context.rows.filter(r => r.role === key && r.selected)
  assert.deepEqual(rows.map(r => r.amount), [amount], id)
  assert(rows[0].alternatives.some(a => a.role === key && a.amount === rival), id)
  const facets = index.facets.filter(f => f.key === key)
  assert.equal(facets.length, 1, id)
  const { node } = collectNodes(document).get(facets[0].node)
  const field = node.metadata[facets[0].metadata]
  assert.equal(field.fieldId, rows[0].fieldId, id)
  assert.equal(field.sourceNode, node.id, id)
  assert.equal(field.amount, amount, id)
  assert(node.metadata.some(m => m.kind === 'alternative' && m.key === key &&
    m.fieldId === field.fieldId && m.amount === rival), id)
}

// A printed total before a tax line and a grand total is the subtotal.
// The two roles have their own fields and their own physical source cells.
for (const [id, net, tax, gross] of [
  ['cordtest_95', 56181, 5618, 61799],
  ['cordvalidation_63', 51636, 5164, 56800],
  ['cordvalidation_65', 49636, 4964, 54600]
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const used = new Set()
  for (const [key, amount] of [['subtotal', net], ['tax', tax], ['total', gross]]) {
    const rows = index.context.rows.filter(r => r.selected && r.role === key)
    assert.deepEqual(rows.map(r => r.amount), [amount.toFixed(2)], id + ' ' + key)
    const facets = index.facets.filter(f => f.key === key)
    assert.equal(facets.length, 1, id)
    const { node, row } = nodes.get(facets[0].node)
    const field = node.metadata[facets[0].metadata]
    assert.equal(field.fieldId, rows[0].fieldId, id)
    assert.equal(field.amount, rows[0].amount, id)
    assert.equal(field.sourceNode, node.id, id)
    assert(row != null && !used.has(row), id)
    used.add(row)
    if (key !== 'tax') assert.equal(field.label, key === 'subtotal' ? 'TOTAL' : 'GRAND TOTAL', id)
    assert.equal(nodes.get(field.labelNode)?.row, row, id)
  }
}

// A competing OCR pass locates the source cell without rewriting its text.
for (const [id, key, picked, printed] of [
  ['cordtest_49', 'cash', '50,000', '80,000'],
  ['cordvalidation_27', 'tax', '1,636', '1,635'],
  ['cordvalidation_27', 'total', '17,999', '17,979'],
  ['cordvalidation_63', 'subtotal', '51,636', '51,536']
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const facets = index.facets.filter(f => f.key === key)
  assert.equal(facets.length, 1, id)
  const { node, row } = nodes.get(facets[0].node)
  const field = node.metadata[facets[0].metadata]
  assert.equal(node.text.split(' ')[0], printed, id)
  assert.equal(field.value, picked, id)
  assert.equal(field.sourceNode, node.id, id)
  assert(row != null && nodes.get(field.labelNode).row === row, id)
  assert(node.metadata.some(m => m.kind === 'alternative' && m.key === key &&
    m.fieldId === field.fieldId && m.value === printed && m.sourceNode === node.id), id)
}
summary('cordvalidation_62', { change: 38000 }, 'table')

// The score tie stays visible, including the formerly selected reading.
summary('cordtest_49', { change: 27000 }, 'table')
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordtest_49.resolved.json')))
  const change = index.context.rows.find(r => r.selected && r.role === 'change')
  assert.equal(change.conflict, true)
  assert.equal(change.scoreMargin, 0)
  assert.equal(change.value, '27,000')
  assert(change.alternatives.some(a => a.value === '27,00' && a.amount === '27.00'))
  const { node } = collectNodes(document).get(index.facets.find(f => f.key === 'change').node)
  assert(node.metadata.some(m => m.kind === 'alternative' && m.fieldId === change.fieldId &&
    m.value === '27,00' && m.amount === '27.00'))
}

// A printed minus denotes money returned. Keep it on both public surfaces.
summary('cordvalidation_13', { change: -4500 }, 'table')
summary('cordvalidation_61', { tax: 750 }, 'table')
for (const [n, key, amount] of [[13, 'change', '-4500.00'], [61, 'amount_due', '8250.00']]) {
  const { index } = JSON.parse(readFileSync(join(root, 'cordvalidation_' + n + '.resolved.json')))
  const selected = index.context.rows.filter(r => r.selected && r.role === key)
  assert.deepEqual(selected.map(r => r.amount), [amount])
  if (n === 61) assert(!index.context.rows.some(r => r.selected && r.role === 'total'))
}

// Both caption and price differ across readings. Bind the pair together.
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordvalidation_63.resolved.json')))
  const nodes = collectNodes(document)
  const facets = index.facets.filter(f => f.key === 'change')
  assert.equal(facets.length, 1)
  const { node, row } = nodes.get(facets[0].node)
  const field = node.metadata[facets[0].metadata]
  assert.equal(field.amount, '53200.00')
  assert.equal(field.value, '53,200')
  assert.equal(field.sourceNode, node.id)
  assert.equal(node.text, '55,200')
  assert(row != null && nodes.get(field.labelNode).row === row)
  assert(node.metadata.some(m => m.kind === 'alternative' && m.fieldId === field.fieldId &&
    m.amount === '55200.00' && m.sourceNode === node.id && m.labelNode === field.labelNode))
  const selected = index.context.rows.filter(r => r.selected)
  const change = selected.find(r => r.role === 'change')
  assert.equal(change.conflict, true)
  assert.equal(change.amount, field.amount)
  for (const role of ['total', 'cash']) assert.equal(selected.find(r => r.role === role).run, change.run)
}

// The equation alone cannot repair a damaged digit. Allow future OCR
// improvements when the selected price is present in the reading.
for (const n of [4, 35, 40]) {
  const { index } = JSON.parse(readFileSync(join(root, 'cordtest_' + n + '.resolved.json')))
  const selected = index.context.rows.filter(r => r.selected)
  const change = selected.find(r => r.role === 'change')
  assert(change?.amount && change.sources?.length)
  assert.equal(change.amount, rupiah(change.value))
  const total = selected.find(r => r.role === 'total')
  const cash = selected.find(r => r.role === 'cash')
  if (+cash.amount - Math.abs(+change.amount) !== +total.amount) {
    assert.notEqual(total.check, 'cash-change')
  }
}

// Printed cash plus a separate adjustment. Preserve the change as given.
summary('cordvalidation_61', { cash: 10000, change: 1800 }, 'table')
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordvalidation_61.resolved.json')))
  const nodes = collectNodes(document)
  assert([...nodes.values()].some(({ node }) => node.text === '50'))
  assert(!index.context.rows.some(r => r.selected && r.check === 'cash-change'))
}

// A tall tender caption overlaps the next price. Keep the losing assignment.
summary('cordvalidation_82', { cash: 100000 }, 'table')
summary('cordvalidation_82', { change: 65000 }, 'list')
{
  const { index } = JSON.parse(readFileSync(join(root, 'cordvalidation_82.resolved.json')))
  const change = index.context.rows.find(r => r.selected && r.role === 'change')
  assert.equal(change.label, 'Kemba 11')
  assert.equal(change.edits, 2)
  assert(change.alternatives.some(a => a.role === 'cash' && a.amount === '65000.00'))
}

// Local currency can be a separate OCR word even when the physical node
// includes it. Keep the original spelling and order each label before its price.
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordtest_43.resolved.json')))
  const nodes = collectNodes(document)
  for (const [key, printed, amount] of [
    ['subtotal', 'Rp 165000.00', '165000.00'], ['tax', 'Rp15000.00', '15000.00'],
    ['total', 'Rp165000.00', '165000.00'], ['cash', 'Rp200000.00', '200000.00'],
    ['change', 'Rp 35000.00', '35000.00']
  ]) {
    const facets = index.facets.filter(f => f.key === key)
    assert.equal(facets.length, 1, key)
    const { node, parent } = nodes.get(facets[0].node)
    const field = node.metadata[facets[0].metadata]
    assert.equal(node.kind, 'definition', key)
    assert.equal(node.text, printed, key)
    assert.equal(field.amount, amount, key)
    assert.equal(field.currency, 'IDR', key)
    assert.equal(parent.children[parent.children.indexOf(node) - 1]?.id, field.labelNode, key)
    assert.equal(field.sourceNode, node.id, key)
    if (key === 'tax') assert(node.metadata.some(m =>
      m.kind === 'alternative' && m.fieldId === field.fieldId && m.amount === '15069.00'))
  }
}

// A damaged currency abbreviation masks both sides of a cash settlement.
// Preserve the winning source slice and the earlier printed alternative.
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordvalidation_77.resolved.json')))
  const nodes = collectNodes(document)
  for (const [key, picked, printed] of [
    ['total', '58000.00', 'Rp68000.00'], ['change', '42000.00', '1042000,00']
  ]) {
    const facets = index.facets.filter(f => f.key === key)
    assert.equal(facets.length, 1, key)
    const { node, parent } = nodes.get(facets[0].node)
    const field = node.metadata[facets[0].metadata]
    assert.equal(node.kind, 'definition')
    assert.equal(node.text, printed)
    assert.equal(field.amount, picked)
    assert.equal(field.currency, 'IDR')
    assert.equal(field.valueStartScalar, 2)
    assert.equal(field.sourceNode, node.id)
    assert.equal(parent.children[parent.children.indexOf(node) - 1].id, field.labelNode)
    assert(node.metadata.some(m => m.kind === 'alternative' && m.fieldId === field.fieldId &&
      m.sourceNode === node.id && m.value === printed))
    const row = index.context.rows.find(r => r.selected && r.fieldId === field.fieldId)
    assert.equal(row.conflict, true)
    assert.equal(row.valueStartScalar, 2)
    assert.equal(row.check, 'cash-change')
    assert.equal(rupiah(row.value), picked)
  }
}

// A quantity in the total caption and a separate card amount are distinct
// fields even when the source text has the wrong opening parenthesis.
summary('cordtest_12', { total: 120000, card_payment: 120000, change: 0 }, 'list')
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordtest_12.resolved.json')))
  const nodes = collectNodes(document)
  const counts = index.facets.filter(f => f.key === 'item_count')
  assert.equal(counts.length, 1)
  const { node } = nodes.get(counts[0].node)
  const field = node.metadata[counts[0].metadata]
  assert.equal(field.value, '2')
  assert.equal(field.valueStartScalar, 1)
  assert.equal(field.sourceNode, node.id)
  assert.equal(node.kind, 'term')
  const total = index.facets.find(f => f.key === 'total')
  assert.equal(nodes.get(total.node).node.metadata[total.metadata].labelNode, node.id)
  assert(node.metadata.some(m => m.kind === 'alternative' && m.key === 'total' && m.value === '12'))
  const change = index.context.rows.find(r => r.selected && r.role === 'change')
  assert.equal(change.value, '0')
  assert(change.sources?.length && change.alternatives.some(a => a.run !== change.run && a.value === '0'))
}

{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordvalidation_77.resolved.json')))
  const { node, metadata } = index.facets.find(f => f.key === 'subtotal')
  const { node: price, parent } = collectNodes(document).get(node)
  const field = price.metadata[metadata]
  assert.equal(price.kind, 'definition')
  assert.equal(price.text, 'R058000,00')
  assert.equal(field.amount, '58000.00')
  assert.equal(field.sourceNode, node)
  assert.equal(parent.children[parent.children.indexOf(price) - 1].id, field.labelNode)
}

// Two scans of the same purchase. No printed subtotal caption exists.
for (const id of ['cordtest_38', 'cordvalidation_59']) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const facets = index.facets.filter(f => f.key === 'subtotal')
  assert.equal(facets.length, 1, id)
  const { node } = nodes.get(facets[0].node)
  const field = node.metadata[facets[0].metadata]
  assert.equal(field.amount, '561800.00', id)
  assert.equal(field.sourceNode, node.id, id)
  assert.equal(node.text, '561,800', id)
  assert.equal(field.label, '', id)
  const selected = index.context.rows.find(r => r.selected && r.fieldId === field.fieldId)
  assert.equal(selected.check, 'subtotal-plus-charges', id)
  assert.equal(selected.inference, undefined, id)
  const count = index.facets.find(f => f.key === 'item_count')
  assert.notEqual(count.node, node.id, id)
  assert.equal(nodes.get(count.node).node.metadata[count.metadata].value, '13', id)
}

// Equal counts still require the right source. A numeric comparison alone
// cannot distinguish the two occurrences in "TOTAL QTY 2 ITEM 2 PCS".
for (const [id, products, units, suffix] of [
  ['cordtest_49', '2', '2', true],
  ['cordtest_59', '9', '21'],
  ['cordtest_86', '2', '2', true],
  ['cordtest_90', '1', '1'],
  ['cordvalidation_76', '2', '11']
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const sources = new Set()
  for (const [role, expected] of [['product_count', products], ['item_count', units]]) {
    const facets = index.facets.filter(f => f.key === role)
    assert.equal(facets.length, 1, id)
    const { node } = nodes.get(facets[0].node)
    const field = node.metadata[facets[0].metadata]
    const row = index.context.rows.find(r => r.selected && r.fieldId === field.fieldId)
    assert.equal(field.sourceNode, node.id, id)
    sources.add(node.id)
    assert.equal(row.role, role, id)
    assert.equal(row.fieldKey, role, id)
    assert.equal(field.key, role, id)
    for (const value of [field, row]) {
      assert.equal(value.value, expected, id)
      assert.equal(value.amount, undefined, id)
      assert.equal(value.currency, undefined, id)
    }
    if (suffix) {
      const label = role === 'product_count' ? 'ITEM' : 'PCS'
      assert.equal(node.text, expected + ' ' + label, id)
      assert.equal(field.label, label, id)
    } else {
      assert.equal(node.text, expected, id)
    }
  }
  assert.equal(sources.size, 2, id)
}

// A separate crop can recover the quantity without owning the value.
// Check the printed words, including distinct source nodes for equal counts.
for (const [id, expected] of [['cordvalidation_25', '7'], ['cordvalidation_70', '3']]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const counts = index.facets.filter(f => f.key === 'item_count')
  assert.equal(counts.length, 1, id)
  const { node } = nodes.get(counts[0].node)
  const field = node.metadata[counts[0].metadata]
  assert.equal(field.value, expected, id)
  assert.equal(field.sourceNode, node.id, id)
  assert.equal(node.text, expected, id)
  assert.equal(node.kind, 'definition', id)
  assert.equal(nodes.get(field.labelNode).node.kind, 'term', id)
  const products = index.facets.filter(f => f.key === 'product_count')
  if (id === 'cordvalidation_25') {
    assert.equal(products.length, 0, 'do not copy the unit count into a missing product count')
    assert.equal(field.label, 'Total Oty')
    assert.equal(field.edits, 1)
  } else {
    assert.equal(field.label, 'Total Qty')
    assert.equal(products.length, 1)
    const product = nodes.get(products[0].node).node
    assert.notEqual(product.id, node.id)
    const picked = product.metadata[products[0].metadata]
    assert.equal(picked.value, '3')
    assert.equal(picked.sourceNode, product.id)
    assert.equal(nodes.get(picked.labelNode).node.text, 'Total iten')
    assert(product.metadata.some(m => m.kind === 'alternative' && m.value === '121'))
    assert(!index.context.rows.some(r => r.selected && r.role === 'item_count' && r.value === '121'))
  }
}

for (const id of ['cordtest_39', 'cordtest_96']) {
  const { index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  assert(!index.facets.some(f => f.key === 'product_count'), id)
}

// The OCR engine read down each column. A tall rival and an intervening count
// must neither swallow a charge nor enter the two-piece payable amount.
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordvalidation_70.resolved.json')))
  const nodes = collectNodes(document)
  const rows = new Set()
  for (const [key, amount, caption, printed] of [
    ['subtotal', '103000.00', 'SUBTOTAL', '103,000'],
    ['service_charge', '7725.00', 'Service', '7,725'],
    ['tax', '11073.00', 'P$1', '11,073'],
    ['total', '121798.00', 'TOTAL', '198']
  ]) {
    const facets = index.facets.filter(f => f.key === key)
    assert.equal(facets.length, 1, key)
    const { node, row } = nodes.get(facets[0].node)
    const field = node.metadata[facets[0].metadata]
    const selected = index.context.rows.find(r => r.selected && r.fieldId === field.fieldId)
    assert.equal(selected.role, key)
    assert.equal(selected.check, 'subtotal-plus-charges')
    assert.equal(selected.amount, amount)
    assert.equal(field.amount, amount)
    assert.equal(field.value, selected.value)
    assert.equal(field.sourceNode, node.id)
    assert.equal(node.kind, 'cell')
    assert.equal(node.text, printed)
    assert.equal(nodes.get(field.labelNode).node.text, caption)
    assert.equal(nodes.get(field.labelNode).row, row)
    assert.equal(nodes.get(row).node.children.length, 2)
    rows.add(row)
    if (key !== 'total') continue
    assert.equal(field.value, '121798')
    assert(field.continuationWord > field.valueEnd)
    assert.equal(field.continuationEnd, field.continuationWord + 1)
    assert.deepEqual(selected.sources.map(s => s.word), [field.valueWord, field.continuationWord])
    for (const source of selected.sources)
      assert.deepEqual(index.sources.find(s => s.word === source.word), source)
  }
  assert.equal(rows.size, 4)
}

// Two disjoint scalar ranges in one OCR word share a definition.
{
  const { index, document } = JSON.parse(readFileSync(join(root, 'cordtest_92.resolved.json')))
  const nodes = collectNodes(document)
  const fields = ['item_count', 'total'].map(key => {
    const hits = index.facets.filter(f => f.key === key)
    assert.equal(hits.length, 1, key)
    const { node } = nodes.get(hits[0].node)
    const field = node.metadata[hits[0].metadata]
    const selected = index.context.rows.find(r => r.selected && r.fieldId === field.fieldId)
    assert.equal(node.text, '(Qty=4.00)240.000')
    assert.equal(node.kind, 'definition')
    assert.equal(field.sourceNode, node.id)
    assert.equal(selected.valueStartScalar, field.valueStartScalar)
    assert.equal(selected.valueEndScalar, field.valueEndScalar)
    assert.equal([...node.text].slice(field.valueStartScalar, field.valueEndScalar).join(''), field.value)
    return field
  })
  const [count, total] = fields
  assert.equal(count.valueWord, total.valueWord)
  assert.equal(count.sourceNode, total.sourceNode)
  assert.equal(count.label, 'Qty')
  assert.equal(count.value, '4.00')
  assert.equal(total.amount, '240000.00')
  assert.equal(nodes.get(total.labelNode).node.text, 'TOTAL')
  assert(count.valueEndScalar <= total.valueStartScalar)
}

// A count and a tax line misread as merchandise extend the table by two
// rows. Require a quantity sum, a matching subtotal and the printed tax.
{
  const { index, document } = JSON.parse(readFileSync(join(root, 'cordtest_51.resolved.json')))
  const nodes = collectNodes(document)
  const purchases = index.context.sections.flatMap(s => s.tables ?? [])
    .filter(t => t.annotations.role === 'line_items')
  assert.equal(purchases.length, 1)
  const facet = index.facets.find(f => f.key === 'line_items')
  const table = nodes.get(facet.node).node
  assert.equal(table.kind, 'table')
  assert.equal(table.metadata[facet.metadata].key, 'line_items')
  const printed = [...nodes.values()].find(({ node }) => node.text === '(14) NASI GORENG')
  assert.equal(printed.node.kind, 'cell')
  assert(printed.node.metadata.some(m => m.kind === 'cell' && m.key === 'description' &&
    m.value === '(TA; NASI GORENG' && m.row === 3))
  const items = purchases[0].rows
  const suffixes = ['MEDAN', 'SEAFOOD', 'SIRAM']
  for (const [row, item] of items.entries()) {
    const description = item.cells.find(c => c.column === 'description')
    if (row === 3) {
      assert.equal(description.continuationWord, undefined)
      continue
    }
    const quantity = item.cells.find(c => c.column === 'quantity')
    assert.equal(description.continuationWord, quantity.valueEnd)
    assert.equal(description.continuationEnd, description.continuationWord + 1)
    assert.equal(description.sources.at(-1).word, description.continuationWord)
    assert(!description.sources.some(s => s.word === quantity.valueWord))
    assert(description.value.endsWith(' ' + suffixes[row]))
    const head = [...nodes.values()].find(({ node }) => node.metadata?.some(m =>
      m.kind === 'cell' && m.key === 'description' && m.row === row && m.tableId === 0))
    assert.equal(head.node.kind, 'cell')
    const meta = head.node.metadata.find(m => m.key === 'description')
    assert.equal(meta.value, description.value)
    assert.equal(meta.continuationWord, description.continuationWord)
    assert.equal(meta.continuationEnd, description.continuationEnd)
    const tail = nodes.get(meta.continuationNode)
    assert.equal(tail.node.text, suffixes[row])
    assert.equal(tail.node.kind, 'cell')
    assert.equal(nodes.get(head.row).parent, nodes.get(tail.row).parent)
  }
  assert.deepEqual(items.map(r => r.cells.find(c => c.column === 'quantity').value), ['4', '1', '1', '2'])
  assert.deepEqual(items.map(r => r.cells.find(c => c.column === 'line_total').value),
    ['165,460', '40,456', '42,274', '55,456'])
  for (const [key, value] of Object.entries({
    item_count: '8', subtotal: '303,646', tax: '30,365', total_before_rounding: '334,011',
    rounding: '11', total: '334,000', card_payment: '334,000'
  })) {
    const facets = index.facets.filter(f => f.key === key)
    assert.equal(facets.length, 1, key)
    const { node } = nodes.get(facets[0].node)
    const field = node.metadata[facets[0].metadata]
    assert.equal(field.value, value, key)
    assert.equal(field.sourceNode, node.id, key)
    assert.equal(node.kind, 'cell', key)
    if (key === 'item_count') {
      assert.equal(field.edits, 1)
      assert.equal(node.text, 'ITEM5:8')
      assert.equal(field.valueStartScalar, 6)
    } else assert.equal(node.text, value)
  }
}

{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordtest_60.resolved.json')))
  const items = index.context.sections.flatMap(s => s.tables ?? [])
    .filter(t => t.annotations.role === 'line_items').flatMap(t => t.rows)
  assert.equal(items.length, 2, 'a second OCR reading of the package size is not a purchase')
  const first = items[0].cells.find(c => c.column === 'description')
  assert.equal(first.value, 'Topping Milo Sparkle (untuk 1 Po rsi)')
  assert.deepEqual(first.sources.map(s => s.word), [0, 1, 2, 3, 4, 5, 6])
  const owners = [...collectNodes(document).values()].filter(({ node }) => node.text?.includes('rsi)'))
  assert.equal(owners.length, 1)
  const { node } = owners[0]
  assert.equal(node.kind, 'paragraph')
  assert.equal(node.text, first.value)
  assert.equal(node.at.length, 2)
  assert.deepEqual(node.at[1].slice(1), first.sources.at(-1).box.map(n => n / 100))
  assert(node.metadata.some(m => m.key === 'description' && m.row === 0 && m.value === first.value))
  assert.equal(items[1].cells.find(c => c.column === 'description').value, 'Bola Ubi Mini Original (14 Pcs')
  let sum = 0
  for (const [i, item] of items.entries()) {
    const get = key => item.cells.find(c => c.column === key).value
    const count = Number(get('quantity').replace(/x$/, ''))
    const price = Number(rupiah(get('line_total')))
    assert.equal(count, i + 1)
    assert.equal(count * Number(rupiah(get('unit_price'))), price)
    sum += price
  }
  assert.equal(sum, 26250)
  assert(index.context.rows.some(r => r.selected && r.role === 'subtotal' && Number(r.amount) === sum))
}

{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordvalidation_94.resolved.json')))
  const items = index.context.sections.flatMap(s => s.tables ?? [])
    .filter(t => t.annotations.role === 'line_items').flatMap(t => t.rows)
  assert.equal(items.length, 1)
  const description = items[0].cells.find(c => c.column === 'description')
  assert.equal(description.value, "Emily's Shrimp Scampi Fettucine")
  assert.deepEqual(description.sources.map(s => s.word), [76, 77, 78, 79])
  assert.equal(description.continuationWord, description.valueEnd)
  assert.equal(description.continuationEnd, 80)
  const nodes = collectNodes(document)
  const { node, parent } = [...nodes.values()].find(({ node }) => node.text === "1 Emily's Shrimp Scampi")
  const cell = node.metadata.find(m => m.key === 'description')
  assert.equal(cell.value, description.value)
  const tail = nodes.get(cell.continuationNode)
  assert.equal(tail.node.text, 'Fettucine')
  assert.equal(tail.node.kind, 'paragraph')
  assert.equal(tail.parent, parent)
  assert.equal(parent.children.indexOf(tail.node), parent.children.indexOf(node) + 1)
  assert.equal(items[0].cells.find(c => c.column === 'line_total').value, '69.000')
}

// One printed item may span two physical rows. Resolve each cell back to
// its own node while sharing the logical row across those two rows.
for (const id of ['cordtest_47', 'cordtest_97', 'cordtest_41', 'cordvalidation_41']) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = [...collectNodes(document).values()]
  const items = index.context.sections.flatMap(s => s.tables ?? [])
    .filter(t => t.annotations.role === 'line_items').flatMap(t => t.rows)
    .map(r => Object.fromEntries(r.cells.map(c => [c.column, c])))
  if (id === 'cordtest_41') {
    const drinks = items.filter(r => r.description.value === 'Mineral Water')
    assert.equal(drinks.length, 2, 'two equal drinks on separate lines')
    assert.notEqual(drinks[0].description.valueWord, drinks[1].description.valueWord)
    continue
  }
  if (id === 'cordvalidation_41') {
    const pork = items.filter(r => r.description.value === 'U SAM GYEOP')
    assert.deepEqual(pork.map(r => r.line_total.value), ['290,000'])
    assert(nodes.some(({ node }) => node.text === '390,000'))
    continue
  }
  assert.equal(items.length, 3, id)
  const owner = (i, key) => {
    const c = items[i][key]
    const hits = nodes.filter(({ node }) => node.metadata?.some(m =>
      m.kind === 'cell' && m.row === i && m.key === key && m.value === c.value &&
      m.valueWord === c.valueWord && m.valueEnd === c.valueEnd && m.binding !== 'unbound'))
    assert.equal(hits.length, 1, id + ' ' + i + ' ' + key)
    assert.equal(hits[0].node.kind, 'cell')
    return hits[0]
  }
  for (const [i, item] of items.entries()) {
    for (const key of Object.keys(item)) owner(i, key)
    if (item.unit_price) assert.equal(Number(item.quantity.value) * Number(rupiah(item.unit_price.value)),
      Number(rupiah(item.line_total.value)))
  }
  if (id === 'cordtest_47') {
    assert.deepEqual(items.map(r => r.item_code.value), ['2100252000358', '9100544260074', '2100252000358'])
    assert.deepEqual(items.map(r => r.line_total.value), ['45,000.00', '0.00', '18,000.00'])
    assert.equal(owner(2, 'unit_price').node.text, '18, 000.00')
    for (const i of items.keys()) {
      assert.equal(owner(i, 'description').row, owner(i, 'unit_price').row)
      assert.equal(owner(i, 'item_code').row, owner(i, 'line_total').row)
      assert.notEqual(owner(i, 'description').row, owner(i, 'line_total').row)
    }
  } else {
    assert.deepEqual(items.map(r => r.line_total.value), ['40.000', '6.000', '9.000'])
    assert.deepEqual(items.map(r => r.quantity?.value), ['2', undefined, '3'])
    assert.deepEqual(items.map(r => r.unit_price?.value), ['20.000', undefined, '3.000'])
  }
}

// A sloping receipt can put the next name in reading order ahead of
// the current price. Each selected pair must survive in one physical row.
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordtest_85.resolved.json')))
  const nodes = [...collectNodes(document).values()]
  const items = index.context.sections.flatMap(s => s.tables ?? [])
    .filter(t => t.annotations.role === 'line_items').flatMap(t => t.rows)
  const expected = [
    ['Nasi Putih', 30000], ['Nasi Tambah', 7000], ['Ayam Pop', 40000], ['Samabal SP', 11000],
    ['Sambal Gabus Asin Cb', 18000], ['Kerupuk Kuah', 15000], ['IKan Bawal Besa', 28500],
    ['Telur Dadar', 10000], ['Teh Es', 7000], ['Teh Manis', 9000], ['Es Batu', 4000]
  ]
  assert.equal(items.length, expected.length)
  const rows = new Set()
  let sum = 0
  for (const [i, item] of items.entries()) {
    const get = key => item.cells.find(c => c.column === key)
    const owner = key => {
      const hits = nodes.filter(({ node }) => node.metadata?.some(m => m.kind === 'cell' &&
        m.key === key && m.row === i && m.value === get(key).value &&
        m.valueWord === get(key).valueWord && m.valueEnd === get(key).valueEnd))
      assert.equal(hits.length, 1)
      assert.equal(hits[0].node.kind, 'cell')
      return hits[0]
    }
    const name = owner('description'), price = owner('line_total')
    assert.equal(get('description').value, expected[i][0])
    assert.equal(Number(rupiah(get('line_total').value)), expected[i][1])
    assert.equal(name.row, price.row)
    assert.notEqual(name.node.id, price.node.id)
    assert.equal(name.parent.children.length, 2)
    assert.equal(name.parent.children[0].id, name.node.id)
    assert(name.node.text.toLowerCase().endsWith(expected[i][0].toLowerCase()))
    if (get('quantity')) assert.equal(owner('quantity').row, name.row)
    rows.add(name.row)
    sum += expected[i][1]
  }
  assert.deepEqual(items.flatMap((item, i) => item.cells.filter(c => c.column === 'quantity')
    .map(c => [i, c.value])), Array.from('31211111111', (value, i) => [i, value]))
  assert.equal(rows.size, expected.length)
  assert(index.context.rows.some(r => r.selected && r.role === 'subtotal' && Number(r.amount) === sum))
}

// Complementary OCR rows can share a baseline even when the price
// was read first. Require the actual product and amount on one row.
for (const [id, caption, price] of [
  ['cordtest_41', 'Hot Chocolate Marshmallo', '30303.00'],
  ['cordtest_8', '1 NATA DE COCO', '0'],
  ['cordvalidation_75', 'KFC Winger HC', '40,000'],
  ['cordtest_38', 'LM Pork Belly', '88,000'],
  ['cordvalidation_59', 'LM Pork Belly', '88,000'],
]) {
  const { document } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const matches = [...collectNodes(document).values()].filter(({ node }) => node.text === caption)
  assert.equal(matches.length, 1, id)
  const { node, parent } = matches[0]
  const name = node.metadata.find(m => m.kind === 'cell' && m.key === 'description')
  assert.equal(parent.kind, 'row', id)
  assert(parent.children.some(c => c.text === price && c.metadata?.some(m =>
    m.kind === 'cell' && m.key === 'line_total' && m.row === name.row && m.tableId === name.tableId)), id)
}

// Collected values keep their original text. A later date must still
// resolve to the same characters when two physical rows become one.
for (const [id, expected] of [
  ['cordtest_4', ['CUbECHIKEN KATSU FE', '1', '51,000']],
  ['cordtest_38', ['1', 'Hotplate Tahu', '58,000']],
  ['cordvalidation_59', ['1', 'Hotplate Tahu', '58,000']],
  ['issue_49-portuguese-01-single-mlkit', ['2.00', '0 81 Arrancadores sl', '23%', '1.62']],
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const matches = [...nodes.values()].filter(({ node }) => node.kind === 'row' &&
    node.children.length === expected.length && node.children.every((c, i) => (c.text ?? '') === expected[i]))
  assert.equal(matches.length, 1, id)
  if (id.startsWith('issue_49-')) {
    const date = index.context.temporal.find(t => t.datetime === '2019-03-27')
    const text = nodes.get(date.node).node.text
    assert.equal(text.slice(date.start, date.start + date.text.length), '27.03.2019')
  }
}

// A feedback prompt overlaps the service charge without belonging to it.
{
  const { document } = JSON.parse(readFileSync(join(root, 'cordtest_98.resolved.json')))
  const nodes = [...collectNodes(document).values()]
  const row = text => nodes.find(({ node }) => node.text?.startsWith(text)).row
  assert.notEqual(row('Friendlin'), row('Service Charge'))
  assert.notEqual(row('Attentiv'), row('250,690'))
}

// A quantity between a wrapped caption and price is a column, even
// when one of its observed digits was absent from the first grid.
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordvalidation_40.resolved.json')))
  const rows = [...collectNodes(document).values()].filter(({ node }) => node.kind === 'row')
  const items = purchaseRows(index)
  assert.equal(rows.length, 3)
  for (const [i, { node }] of rows.entries()) {
    assert.equal(node.children.length, 3)
    const [name, count, price] = node.children
    const source = items[i].cells.find(c => c.column === 'quantity')
    assert.equal(count.text, '1')
    assert(count.metadata.some(m => m.key === 'quantity' && m.row === i && m.valueWord === source.valueWord))
    assert.equal(name.at.length, 2)
    assert(name.at.every(r => r[3] <= count.at[0][1]))
    assert(count.at[0][3] <= price.at[0][1])
  }
}

// Wrapped purchase descriptions retain both physical regions on the priced row.
for (const [file, expected] of [
  ['cordtest_17', [['Cheese Croquette', 14000], ['Plastik Putih Take Away', 0]]],
  ['cordvalidation_40', [['Gojek Chicken Chilli Sauce H', 95000],
    ['Gojek Chicken Soy Sauce F', 180000], ['Gojek French Fries', 70000]]],
  ['cordvalidation_41', [['CHULPAN CHEESE DAK GALBI', 230000]]]
]) {
  const { document } = JSON.parse(readFileSync(join(root, file + '.resolved.json')))
  const nodes = [...collectNodes(document).values()]
  for (const [description, amount] of expected) {
    const owners = nodes.filter(({ node }) => node.metadata?.some(m =>
      m.kind === 'cell' && m.key === 'description' && m.value === description))
    assert.equal(owners.length, 1, description)
    const { node, parent } = owners[0]
    assert.equal(node.kind, 'cell')
    assert.equal(node.text, description)
    assert.equal(node.at.length, 2)
    assert.equal(node.at[0][0], node.at[1][0])
    assert(node.at[1][2] > node.at[0][2])
    assert(parent.children.some(c => c.id !== node.id && c.metadata?.some(m =>
      m.kind === 'cell' && m.key === 'line_total' && Number(rupiah(m.value)) === amount)))
  }
}

// A semantic span can cross separately priced rows. Preserve both purchases.
{
  const { document } = JSON.parse(readFileSync(join(root, 'issue_32-single.resolved.json')))
  const nodes = [...collectNodes(document).values()]
  const rows = ['Mike & Berry', 'Roti Keju Manis.'].map(text =>
    nodes.find(({ node }) => node.text === text).row)
  assert.notEqual(rows[0], rows[1])
}

// Two equal crops and an independently read zero belong to three
// different rows, even when the first pass put both prices in a note.
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordvalidation_46.resolved.json')))
  const nodes = collectNodes(document)
  const rows = new Set()
  const words = new Set()
  for (const [key, label, value] of [
    ['total', 'TOTAL', '22,000'], ['cash', 'CASH', '22,000'], ['change', 'CHANGE', '0']
  ]) {
    const facets = index.facets.filter(f => f.key === key)
    assert.equal(facets.length, 1)
    const { node, row } = nodes.get(facets[0].node)
    const m = node.metadata[facets[0].metadata]
    assert.equal(node.kind, 'cell')
    assert.equal(node.text, value)
    assert.equal(m.key, key)
    assert.equal(m.value, value)
    assert.equal(nodes.get(m.labelNode).node.text, label)
    assert.equal(nodes.get(m.labelNode).row, row)
    assert.equal(Number(m.amount), key === 'change' ? 0 : 22000)
    assert.equal(index.context.rows.find(r => r.selected && r.role === key).valueWord, m.valueWord)
    const source = index.sources.find(s => s.word === m.valueWord)
    assert.equal(source.kind, 'ocr')
    assert.deepEqual(node.at, [[source.page, ...source.box.map(v => v / 100)]])
    const original = index.priceRows.sourceIds[m.valueWord]
    if (key === 'change') {
      assert(original < index.priceRows.originalCount)
    } else {
      const reading = index.priceRows.observations.find(o => o.id === original)
      assert.equal(reading.kind, key === 'total' ? 'upper' : 'lower')
      assert.deepEqual(reading.box, source.box)
    }
    words.add(m.valueWord)
    rows.add(row)
  }
  assert.equal(words.size, 3)
  assert.equal(rows.size, 3)
  assert.equal([...nodes.values()].filter(({ node }) => node.text === '22,000').length, 4)
}

// Crop readings must point at different physical rows even when both
// values are equal or the original grid had only one nonempty price.
for (const [id, expected] of [
  [60, [['total', '180,000'], ['card_payment', '180,000']]],
  [62, [['total', '62.000'], ['cash', '100,000']]]
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, `cordvalidation_${id}.resolved.json`)))
  const nodes = collectNodes(document)
  const rows = new Set()
  for (const [i, [key, price]] of expected.entries()) {
    const facet = index.facets.find(f => f.key === key)
    const { node, row, parent } = nodes.get(facet.node)
    assert.equal(node.kind, 'cell')
    assert.equal(node.text, price)
    assert.equal(parent.children[1].id, node.id)
    const m = node.metadata[facet.metadata]
    assert.equal(m.key, key)
    assert.equal(m.value, price)
    assert.equal(m.labelNode, parent.children[0].id)
    const reading = index.priceRows.observations.find(o => o.id === index.priceRows.sourceIds[m.valueWord])
    assert.equal(reading.kind, i === 0 ? 'upper' : 'lower')
    assert.deepEqual(node.at, [[reading.page, ...reading.box.map(v => v / 100)]])
    rows.add(row)
  }
  assert.equal(rows.size, 2)
  if (id === 62) {
    const sub = index.facets.find(f => f.key === 'subtotal')
    const { node, parent } = nodes.get(sub.node)
    assert.equal(node.text, '56. 364')
    const m = node.metadata[sub.metadata]
    assert.equal(m.valueEnd - m.valueWord, 2)
    assert.equal(m.labelNode, parent.children[0].id)
    assert.equal(Number(m.amount), 56364)
    assert(index.priceRows.observations.some(o => o.text === '62,00,000'))
    assert(![...nodes.values()].some(({ node }) => node.text === '62,00,000'))
  }
}

// A cash caption was unreadable. Recover only the amount between
// independently labelled total and change, leaving its caption empty.
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordtest_69.resolved.json')))
  const nodes = collectNodes(document)
  const payments = ['total', 'cash', 'change'].map(key => {
    const facet = index.facets.find(f => f.key === key)
    const { node, parent } = nodes.get(facet.node)
    const m = node.metadata[facet.metadata]
    assert.equal(m.key, key)
    assert.equal(m.valueWord, index.context.rows.find(r => r.role === key && r.selected).valueWord)
    if (key === 'cash') {
      assert.equal(parent.children[0].empty, true)
      assert.equal(node.text, '100.000')
      assert(!m.labelNode)
    }
    return Number(m.amount)
  })
  assert.deepEqual(payments, [74000, 100000, 26000])
  assert.equal(payments[1] - payments[2], payments[0])
  assert(index.priceRows.observations.some(o => o.text === '74,0.00'))
}

// The last two prices occupy one block in the first pass. Keep the
// original name spelling on the page and its alternate in metadata.
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordvalidation_70.resolved.json')))
  const nodes = [...collectNodes(document).values()]
  const expected = [['KaraageCurryTeishoku', 69000], ['Leson Plate', 19000], ['Ocha Hot', 15000]]
  const rows = new Set()
  for (const [i, [description, price]] of expected.entries()) {
    const owner = key => {
      const hits = nodes.filter(({ node }) => node.metadata?.some(m =>
        m.kind === 'cell' && m.key === key && m.row === i))
      assert.equal(hits.length, 1)
      assert.equal(hits[0].node.kind, 'cell')
      return hits[0]
    }
    const name = owner('description'), value = owner('line_total')
    assert.equal(name.row, value.row)
    assert.equal(owner('quantity').row, value.row)
    assert(name.node.metadata.some(m => m.key === 'description' && m.value === description))
    assert.equal(Number(rupiah(value.node.text)), price)
    if (i === 2) assert.equal(name.node.text, '1 Octa Hot')
    rows.add(name.row)
  }
  assert.equal(rows.size, 3)
  assert(index.priceRows.observations.some(o => o.text === '13,000'))
  assert(index.context.rows.some(r => r.selected && r.role === 'subtotal' && Number(r.amount) === 103000))
  for (const key of ['subtotal', 'service_charge', 'tax', 'total', 'product_count', 'item_count']) {
    assert(index.facets.some(f => f.key === key && f.node > 0), key)
  }
}

// Bind punctuation variants without rewriting either observation.
for (const [id, key, selected, printed] of [
  ['cordtest_14', 'total', '281,435', '281: 435'],
  ['cordtest_33', 'total', '148.127', '148,127'],
  ['cordtest_39', 'discount', '790.000', '790,000'],
  ['cordtest_39', 'discount', '777.600', '777,600'],
  ['cordvalidation_41', 'tax', '212,460', '212 460'],
  ['cordvalidation_53', 'cash', '40.000', '40 . 000'],
  ['issue_21-tess', 'subtotal', '24,05', '24.05'],
  ['issue_40-expressexpense-003-split-2', 'total', '26,67', '26.67'],
  ['issue_58-neyt-1513-mlkit', 'tax', '2.242', '2,242']
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const row = index.context.rows.find(r => r.selected && r.role === key && r.value === selected)
  const hits = index.facets.filter(f => f.key === key && f.node > 0).map(f => {
    const { node } = nodes.get(f.node)
    return { node, m: node.metadata[f.metadata] }
  }).filter(({ m }) => m.valueWord === row.valueWord)
  assert.equal(hits.length, 1, id)
  const [{ node, m }] = hits
  assert.equal(node.text, printed)
  assert.equal(m.value, selected)
  assert.equal(m.valueEnd, row.valueEnd)
  assert.equal(m.amount, row.amount)
  for (const { page, box: [x, y, right, bottom] } of row.sources) {
    assert(node.at.some(([p, l, t, r, b]) => p === page &&
      l * 200 <= x + right && x + right < r * 200 &&
      t * 200 <= y + bottom && y + bottom < b * 200), id)
  }
}

// The alternate OCR pass drops decimal points in all three amounts.
// Keep those readings as alternatives and bind the selected amounts
// to separate nodes with their own captions.
{
  const id = 'issue_49-english-03-single-mlkit'
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const owners = new Set()
  for (const [key, label, printed, amount, rival] of [
    ['tax', 'TAX 8.25%', '.17', '0.17', '17.00'],
    ['amount_due', 'Amount Due', '$2.17', '2.17', '217.00'],
    ['cash', 'Cash Tender', '$3.00', '3.00', '300.00'],
    ['change', 'Change', '$.83', '0.83']
  ]) {
    const matches = index.context.rows.filter(r => r.selected && r.role === key)
    assert.equal(matches.length, 1, key)
    const [r] = matches
    assert.equal(r.label, label)
    assert.equal(r.amount, amount)
    if (key !== 'tax') assert.equal(r.check, 'cash-change')
    if (rival) assert(r.alternatives.some(a => !a.selected && a.amount === rival && a.run !== r.run), key)
    const facets = index.facets.filter(f => f.key === key)
    assert.equal(facets.length, 1, key)
    const [f] = facets
    const { node } = nodes.get(f.node)
    const m = node.metadata[f.metadata]
    assert.equal(node.text, printed)
    assert.equal(m.sourceNode, f.node)
    assert.equal(m.valueWord, r.valueWord)
    assert.equal(m.amount, amount)
    assert.equal(nodes.get(m.labelNode).node.text, label)
    owners.add(f.node)
  }
  assert.equal(owners.size, 4)
}

for (const engine of ['mlkit', 'pp']) {
  const id = 'issue_58-rb-1-purchaseticket-675-' + engine
  const { index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  assert(!index.context.rows.some(r => r.role === 'tax' && /^(?:\d{11}|016)$/.test(r.value)), id)
  const products = purchaseRows(index)
  assert(products.length >= 5, id)
  assert(!products.some(r => r.cells.some(c => /^(?:TEL|P,IVA|TOTALE\b)/i.test(c.value))), id)
  assert(!index.context.rows.some(r => r.role === 'organization' && r.value === 'COPERT0'), id)
}

// A one-digit dispute can still have a definite source. Linking a
// source must not silently break ties or discard the visible reading.
for (const [id, key, printed] of [
  ['cordtest_24', 'card_payment', '112,000'],
  ['cordtest_35', 'change', '56,000'],
  ['cordtest_59', 'subtotal', '618,490'],
  ['cordtest_59', 'tax', '61,349'],
  ['cordtest_61', 'total', '24,510'],
  ['cordvalidation_25', 'subtotal', '100,000'],
  ['issue_47-cord059-mlkit', 'subtotal', '618,490'],
  ['issue_58-sroie-x51005806720-pp', 'total', '18.87']
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const matches = index.facets.filter(f => f.key === key && f.node > 0 && nodes.get(f.node).node.text === printed)
  assert.equal(matches.length, 1, id)
  const [facet] = matches
  const { node } = nodes.get(facet.node)
  const m = node.metadata[facet.metadata]
  const r = index.context.rows.find(r => r.fieldId === m.fieldId && r.selected)
  assert.equal(node.text, printed)
  assert.equal(m.value, r.value)
  assert.equal(m.amount, r.amount)
  assert.equal(m.conflict, 1)
  assert.equal(m.scoreMargin, r.scoreMargin)
  assert(r.alternatives.some(a => a.run !== r.run && a.role === key &&
    a.label === r.label && rupiah(a.value) === rupiah(printed)), id)
}

function purchaseRows(index) {
  return index.context.sections.flatMap(s => s.tables
    .filter(t => t.annotations.role === 'line_items').flatMap(t => t.rows))
}

// A repeated OCR amount can fill an empty spot beside its label.
// Require the actual word box, including when two rows both say zero.
for (const [id, key, label, value] of [
  ['cordtest_9', 'cash', 'Tunai', '50000'],
  ['cordtest_82', 'change', 'CHANGE', '0'],
  ['cordtest_99', 'cash', 'TUNAI', '0'],
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const row = index.context.rows.find(r => r.selected && r.role === key)
  assert.equal(row.value, value, id)
  const matches = [...nodes.values()].filter(({ node }) => node.metadata?.some(m =>
    m.kind === 'field' && m.key === key && m.sourceNode === node.id &&
    m.valueWord === row.valueWord && nodes.get(m.labelNode)?.node.text === label))
  assert.equal(matches.length, 1, id)
  const { node, parent } = matches[0]
  assert.equal(node.kind, 'definition', id)
  assert.equal(node.text, value, id)
  const term = parent.children[parent.children.indexOf(node) - 1]
  assert.equal(term.kind, 'term', id)
  assert.equal(term.text, label, id)
  assert.deepEqual(node.at, [[row.page, ...row.box.map(x => x / 100)]], id)
  assert(paymentSources({ document, index }).has(row.fieldId), id)
}

// A different OCR spelling can still name the adjacent printed block.
// Verify the selected reading, printed text and physical ownership together.
for (const [id, key, label, printed, value] of [
  ['cordtest_10', 'cash', 'CASHIDR', 'CASH IDR', '20,000'],
  ['cordtest_2', 'subtotal', 'SUB TOTA', 'SUB TUTA', '28,000'],
  ['cordtest_24', 'total', 'Total,', 'Total.', 'Rp.118.000'],
  ['cordtest_46', 'change', 'CHANGE /', 'CHANGE', '0'],
  ['cordtest_65', 'total', 'Total', 'iotal', '13.000'],
  ['cordvalidation_48', 'change', 'Kemball', 'Kembal', '8,500'],
  ['cordvalidation_69', 'tax', 'FaJaK RESTO 10%', 'Fajak. RESTO 10/', '15.908'],
  ['cordvalidation_92', 'change', 'Kembal I', 'Kemball', '2,000'],
  ['issue_13-mlkit', 'change', 'CHANGE', 'CHANC E', '4,000'],
  ['issue_31-pp', 'total', 'TOTAL', 'TOTAN', '174,600'],
  ['issue_33-split', 'subtotal', 'SUBTOTAL', 'SUETOTAL', '238,000'],
  ['issue_47-cord059-mlkit', 'total', 'Total', 'Totai', '680,500'],
  ['issue_58-rb-1-purchaseticket-1063-pp', 'total', 'Net Totals', 'Net Total:', '173.64€'],
  ['issue_58-sg-014-pp', 'card_payment', 'Master Card', 'MASTER CARD', '$96.47'],
  ['pdf_b64cf04f41a8ea2a', 'person_name', 'Account holder', 'Account holder', 'J. Rivera'],
]) {
  const { document } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const matches = []
  for (const { node, parent } of nodes.values()) {
    for (const field of node.metadata ?? []) {
      if (field.kind !== 'field' || field.key !== key || field.label !== label) continue
      const heading = nodes.get(field.labelNode)?.node
      if (heading?.text !== printed) continue
      matches.push(field)
      assert.equal(field.sourceNode, node.id, id)
      assert.equal(parent.children[parent.children.indexOf(node) - 1], heading, id)
      assert.equal(heading.at[0][0], node.at[0][0], id)
      assert(node.text.startsWith(value), id)
    }
  }
  assert.equal(matches.length, 1, id)
}

// The printed copy is in the dropped-row ledger. Only the logical
// header cell survives in the body of the continued statement table.
{
  const id = 'pdf_b64cf04f41a8ea2a'
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const copies = document.dropped.filter(d => d.reason === 'duplicate-header-row')
  assert.deepEqual(copies.map(d => d.page), [2, 3])
  const byWord = new Map(index.context.rows.map(r => [r.valueWord, r]))
  const groupOf = row => nodes.get(row.id).parent
  const tableOf = row => nodes.get(groupOf(row).id).parent
  const bounds = node => [node.at[0][1], node.at[0][3]]
  let continued = 0
  for (const { node, parent } of nodes.values()) {
    for (const m of node.metadata ?? []) {
      if (m.kind !== 'field' || !['credit', 'debit', 'balance'].includes(m.key)) continue
      const row = byWord.get(m.valueWord)
      if (row.page === 1) continue
      const header = nodes.get(m.labelNode)
      assert.equal(header.node.text, row.label)
      assert.equal(header.node.at[0][0], 1)
      assert.equal(groupOf(header.parent).role, 'head')
      assert.equal(tableOf(header.parent).id, tableOf(parent).id)
      assert.equal(m.sourceNode, node.id)
      assert.equal(node.at[0][0], row.page)
      const [left, right] = bounds(header.node)
      const [start, end] = bounds(node)
      assert(left === start || right === end)
      assert(Math.abs((right - left) - (end - start)) <= 9)
      continued++
    }
  }
  assert.equal(continued, 152)
}

// Label and value can occupy separate cells or share one printed line.
for (const [id, key, label, value, printedLabel, printedValue] of [
  ['financial_095c96753df890b4', 'issue_date', '账单⽇期', '2026-09-01', '账单日期', '2026-09-01'],
  ['financial_fed6364ed5946078', 'date', '⽇付', '2026年05⽉20⽇', '日付 2026年05月20日', '日付 2026年05月20日'],
  ['financial_fed6364ed5946078', 'subtotal', '⼩計', '¥1,650', '小計', '¥1,650'],
  ['financial_a18a8784e9025222', 'address', '', 'Calle del Ejemplo 14, Villaﬁcticia', '', 'Calle del Ejemplo 14, Villaficticia'],
]) {
  const { document } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = collectNodes(document)
  const fields = [...nodes.values()].flatMap(({ node }) => node.metadata ?? [])
    .filter(m => m.key === key && (m.label ?? '') === label && m.value === value)
  assert.equal(fields.length, 1, id)
  if (label) assert.equal(nodes.get(fields[0].labelNode).node.text, printedLabel, id)
  assert.equal(nodes.get(fields[0].sourceNode).node.text, printedValue, id)
}

// PDFs may encode the same printed character as a ligature or a radical.
// Preserve the original reading, source range and reconstructed spelling.
for (const [id, captions] of [
  ['financial_55cf121c1e9a3bbd', [['矿泉⽔', '矿泉水'], ['⽅便⾯', '方便面'], ['苹果 1 ⽄', '苹果 1 斤']]],
  ['financial_2061ae0faa7e9d7c', [['サーバー費⽤', 'サーバー費用']]],
  ['financial_7d154929d29b620d', [['Blueberry mufﬁn', 'Blueberry muffin']]],
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const products = purchaseRows(index)
  const nodes = [...collectNodes(document).values()]
  checkProductLinks(document, products)
  for (const [reading, printed] of captions) {
    const cells = products.flatMap(r => r.cells.filter(c => c.column === 'description' && c.value === reading))
    assert.equal(cells.length, 1, id)
    const [cell] = cells
    const matches = nodes.filter(({ node }) => node.kind === 'cell' && node.text === printed &&
      node.metadata?.some(m => m.key === 'description' && m.value === reading &&
        m.valueWord === cell.valueWord && m.valueEnd === cell.valueEnd))
    assert.equal(matches.length, 1, id)
  }
}

// The phone field and the basket must agree about the last phone group.
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'financial_7d154929d29b620d.resolved.json')))
  assert(index.context.rows.some(r => r.selected && r.role === 'phone' && r.value === '0100 555 0142'))
  const products = purchaseRows(index)
  assert.equal(products.length, 4)
  assert.equal(products[0].cells.find(c => c.column === 'description').value, 'Flat white')
  assert(!products.some(r => r.cells.some(c => c.value === '0142')))
  checkProductLinks(document, products)
}

for (const part of ['single', 'split', 'overlap']) {
  const id = 'issue_43-' + part + '-pp'
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const names = ['PKLI Green Curry Scallops']
  if (part !== 'overlap') names.push('G1 Karma Cab Sauv')
  const products = purchaseRows(index)
  for (const name of names) {
    const matches = products.filter(r => r.cells.some(c => c.column === 'description' && c.value === name))
    assert.equal(matches.length, 1, id)
    checkProductLinks(document, matches)
  }
}

function checkProductLinks(document, products) {
  const nodes = [...collectNodes(document).values()]
  for (const product of products) {
    const pair = ['description', 'line_total'].map(key => {
      const cell = product.cells.find(c => c.column === key)
      const found = nodes.filter(({ node }) => node.metadata?.some(m =>
        m.key === key && m.valueWord === cell.valueWord && m.valueEnd === cell.valueEnd))
      assert.equal(found.length, 1, cell.value)
      return found[0]
    })
    assert(pair[0].row && pair[0].row === pair[1].row)
    assert.notEqual(pair[0].node.id, pair[1].node.id)
  }
}

// An extra number inside a caption or a second reading of the same price
// must remain inspectable without inflating the selected payment set.
for (const [id, key, value, rival, other] of [
  ['cordtest_2', 'item_count', '1', 'total', '111'],
  ['cordtest_74', 'subtotal', '278,000', 'subtotal', '3704'],
  ['cordvalidation_51', 'total', '57.200', 'subtotal', '57.200'],
  ['cordvalidation_95', 'tax', '2,700', 'change', '2,700'],
  ['cordvalidation_96', 'discount', '-2,045', 'subtotal', '-2,045'],
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const selected = index.context.rows.filter(r => r.selected)
  const hits = selected.filter(r => r.role === key)
  assert.deepEqual(hits.map(r => r.value), [value], id)
  assert.equal(selected.filter(r => r.role === rival).length, 1, id)
  assert(hits[0].alternatives.some(a => a.role === rival && a.value === other), id)
  const facet = index.facets.find(f => f.key === key)
  assert(facet.node > 0, id)
  const node = collectNodes(document).get(facet.node).node
  const field = node.metadata[facet.metadata]
  assert.equal(field.fieldId, hits[0].fieldId, id)
  assert(node.metadata.some(m => m.kind === 'alternative' && m.fieldId === field.fieldId &&
    m.key === rival && m.value === other), id)
}

for (const id of ['cordtest_70', 'cordtest_74']) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  assert(!index.facets.some(f => f.key === 'tip'), id)
  assert(index.facets.some(f => f.key === 'service_charge'), id)
  assert.equal(index.context.genre, 'receipt', id)
  const products = purchaseRows(index)
  assert.equal(products.length, id === 'cordtest_70' ? 8 : 4, id)
  const prices = products.map(r => r.cells.find(c => c.column === 'line_total'))
  if (id === 'cordtest_70') assert(prices.some(price => price.valueEnd - price.valueWord === 2))
  const sum = prices.reduce((acc, price) => acc + Number(rupiah(price.value)), 0)
  const subtotal = index.context.rows.find(r => r.selected && r.role === 'subtotal')
  assert.equal(sum.toFixed(2), subtotal.amount, id)
  assert(!products.some(r => r.cells.some(c => /^(FOOD|BEVERAGES?|OTHERS)$/.test(c.value))), id)
  assert([...collectNodes(document).values()].some(({ node }) => /\bFOOD\b/.test(node.text)), id)
}
summary('cordvalidation_95', { subtotal: 27272, tax: 2700, total: 30000, cash: 50000, change: 20000 }, 'table')
summary('cordvalidation_96', { subtotal: 13636, discount: 2045 }, 'list')

summary('cordvalidation_51', { subtotal: 57200, total: 57200 }, 'table')
{
  const { document, index } = JSON.parse(readFileSync(join(root, 'cordvalidation_51.resolved.json')))
  const nodes = [...collectNodes(document).values()]
  const rows = nodes.filter(({ node }) => node.kind === 'row').map(({ node }) => node)
  assert.deepEqual(rows.map(row => row.children.map(c => c.text)), [
    ['118 Round Wagyu (1gr)', '47.200'],
    ['1 Wagyu Rice Box', '10.000'],
    ['Subtotal', '57.200'],
    ['TOTAL', '57.200'],
    ['ВСА', '57.200'],
  ])
  const purchases = purchaseRows(index)
  assert.equal(purchases.length, 2)
  purchases.forEach((purchase, i) => {
    const name = purchase.cells.find(c => c.column === 'description')
    assert(rows[i].children[0].metadata.some(m => m.key === 'description' &&
      m.valueWord === name.valueWord && m.valueEnd === name.valueEnd))
    const price = purchase.cells.find(c => c.column === 'line_total')
    assert(rows[i].children[1].metadata.some(m => m.key === 'line_total' &&
      m.valueWord === price.valueWord && m.valueEnd === price.valueEnd))
  })
}

// The printed suggestion block begins with "158 tip is 7.57" in OCR.
// The three remaining percentages make the purpose of that block clear.
{
  const id = 'issue_49-blind2-en-00-single-mlkit'
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const printed = [...collectNodes(document).values()].map(({ node }) => node.text).join(' ')
  assert(printed.includes('7.57') && printed.includes('11.11'))
  const payments = index.context.rows.filter(r => r.selected)
  assert.deepEqual(payments.map(r => [r.role, r.amount]), [
    ['subtotal', '50.49'], ['tax', '2.74'], ['total', '53.23'], ['tip', '6.59'],
  ])
  const nodes = collectNodes(document)
  const tips = index.facets.filter(f => f.key === 'tip')
  assert.equal(tips.length, 1)
  const tip = nodes.get(tips[0].node).node
  assert.equal(tip.text, '6.59')
  assert.equal(nodes.get(tip.metadata[tips[0].metadata].labelNode).node.text, '1 Gratuity.')
  const products = purchaseRows(index)
  assert.deepEqual(products.map(r => ['description', 'line_total'].map(k =>
    r.cells.find(c => c.column === k).value)), [
    ['Bistec Palomilla Enc', '15.95'],
    ['Spaghetti Con Pollo', '14.95'],
    ['Copa Vino', '5.50'],
    ['Lemonada', '3.50'],
    ['Jugo de Chinola', '4.00'],
  ])
  checkProductLinks(document, products)
  const table = index.facets.filter(f => f.key === 'line_items')
  assert.equal(table.length, 1)
  assert.equal(nodes.get(table[0].node).node.kind, 'table')
  const definitions = ['subtotal', 'tax', 'total'].map(key => {
    const f = index.facets.find(f => f.key === key)
    const { node, parent } = nodes.get(f.node)
    const field = node.metadata[f.metadata]
    assert.equal(node.kind, 'definition')
    assert.equal(nodes.get(field.labelNode).node.kind, 'term')
    assert.equal(parent.kind, 'deflist')
    assert.equal(nodes.get(field.labelNode).parent.id, parent.id)
    return parent.id
  })
  assert.equal(new Set(definitions).size, 1)
  assert(printed.includes('Spaghetti Con Poli0'))
  assert(printed.includes('1 Jugo de Chinola'))
  assert(!payments.some(r => ['7.57', '9.09', '10.10', '11.11'].includes(r.value)))
}

// A count can arrive outside the product's OCR run or reading order.
// Keep both kinds of arithmetic hint available without creating source cells.
for (const [id, expected] of [
  ['cordvalidation_48', [1, null, 1]],
  ['cordvalidation_75', [null, null, 1, null, null]],
  ['cordvalidation_92', [1, null]],
  ['cordvalidation_2', [1]],
  ['cordtest_38', Array(9).fill(null)], // real digits, including a five
  ['cordtest_96', [null, null]], // fewer units than rows
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const rows = purchaseRows(index)
  assert.deepEqual(rows.map(r => r.annotations.inferredQuantity ?? null), expected, id)
  const metadata = [...collectNodes(document).values()].flatMap(({ node }) => node.metadata ?? [])
  for (const [i, row] of rows.entries()) {
    if (expected[i] == null) continue
    const reason = id === 'cordvalidation_2' ? 'line-total-divided-by-unit-price' : 'balanced-item-count'
    assert.equal(row.annotations.quantityInference, reason, id)
    assert(!row.cells.some(c => c.column === 'quantity'), id)
    const name = row.cells.find(c => c.column === 'description')
    const descriptions = metadata.filter(m => m.kind === 'cell' && m.key === 'description' &&
      m.valueWord === name.valueWord && m.valueEnd === name.valueEnd)
    assert.equal(descriptions.length, 1, id)
    assert.equal(descriptions[0].inferredQuantity, expected[i], id)
    assert.equal(descriptions[0].quantityInference, reason, id)
  }
}

// Each accepted quantity must still be attached to a physical cell.
for (const [id, expected] of [
  ['issue_49-blind2-en-00-single-mlkit', [null, '1', null, null, '1']],
  ['issue_26-pp', [null, '1', '2']],
  ['cordvalidation_47', ['1']],
  ['cordvalidation_75', ['2', '1', null, '1', '1']],
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = [...collectNodes(document).values()]
  const counts = purchaseRows(index).map(r => r.cells.find(c => c.column === 'quantity'))
  assert.deepEqual(counts.map(c => c?.value ?? null), expected, id)
  for (const c of counts.filter(Boolean)) {
    const source = nodes.filter(({ node }) => node.metadata?.some(m =>
      m.key === 'quantity' && m.valueWord === c.valueWord && m.valueEnd === c.valueEnd))
    assert.equal(source.length, 1, id)
    assert.equal(source[0].node.kind, 'cell', id)
    assert.equal(source[0].node.text.split(' ')[0], c.value, id)
  }
}

// A numeric name ending and a missing last price used to produce four
// purchases in the index but only two rows in the document.
{
  const id = 'issue_58-sg-018-pp'
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const products = purchaseRows(index)
  assert.equal(products.length, 3)
  checkProductLinks(document, products)
  const nodes = collectNodes(document)
  const tables = index.facets.filter(f => f.key === 'line_items')
  assert.equal(tables.length, 1)
  const table = nodes.get(tables[0].node).node
  assert.equal(table.columns, 3)
  const rows = table.children[0].children
  assert.deepEqual(rows.map(r => r.children.map(c => c.text)), [
    ['1', 'Blanc 1664', '21.90'],
    ['1.', 'Asahi', '18.90'],
    ['1', 'Parmesan Truffla Fries', '21.90'],
  ])
  rows.forEach((row, i) => {
    for (const [j, key] of ['quantity', 'description', 'line_total'].entries()) {
      const cell = row.children[j]
      const value = products[i].cells.find(c => c.column === key)
      assert.equal(value.value, j === 0 ? '1' : cell.text)
      assert(cell.at?.length)
      assert(cell.metadata.some(m => m.key === key && m.valueWord === value.valueWord &&
        m.valueEnd === value.valueEnd))
    }
  })
}

// Whole-caption matches can split. A category summary or a longer
// caption with more printed words must still span the original width.
for (const [id, count] of [['cordtest_74', 3], ['issue_33-split', 6], ['issue_7-pp', 2]]) {
  const { document } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const rows = [...collectNodes(document).values()].filter(({ node }) => node.kind === 'row')
    .map(({ node }) => node.children)
  const split = rows.filter(cells => cells.length === 3 &&
    ['quantity', 'description', 'line_total'].every((key, i) =>
      cells[i].metadata?.some(m => m.key === key)))
  assert.equal(split.length, count, id)
  for (const [q, name, price] of split) {
    assert.equal(q.text, q.metadata.find(m => m.key === 'quantity').value)
    assert.equal(name.text, name.metadata.find(m => m.key === 'description').value)
    assert(q.at[0][3] <= name.at[0][1])
    assert(price.at?.length)
  }
  if (id === 'cordtest_74') {
    for (const prefix of ['** BEVERAGE', '1 DINE FOR 2', '** FOOD', 'SUBTTL', 'Service Charge', 'TAX']) {
      const row = rows.find(cells => cells[0].text?.startsWith(prefix))
      assert.equal(row.length, 2, prefix)
      assert.equal(row[0].colspan, 2, prefix)
    }
  }
}

// Multiple OCR observations of a single glyph can be attached to
// different products. Keep the aligned owner. Only accept a replacement
// with a separate source on the second line.
for (const [id, owner, other, replacement] of [
  ['cordvalidation_20', 'JAMUR', 'TAHU', '1'],
  ['cordtest_14', 'Fish n Chips', 'Chicken Baked Rice', '1'],
  ['cordtest_15', 'Caramel Small', 'Lemon Tea (L)', '1'],
  ['issue_41-pp', 'Iced Tea', 'Chamomile', '1'],
  ['issue_58-rb-1-purchaseticket-1424-pp', 'Set Mussels', 'Set Pork Chop', '1'],
  ['issue_58-rb-1-purchaseticket-1424-pp', 'Set Dessert', 'Set Molten Cheesecake', '1'],
  ['issue_58-rb-1-purchaseticket-500-pp', '(T)curry chic.f/rice', '(T)a.sashiml rice', '1'],
]) {
  const { index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const count = name => {
    const rows = purchaseRows(index).filter(r =>
      r.cells.some(c => c.column === 'description' && c.value === name))
    assert.equal(rows.length, 1, id)
    return rows[0].cells.find(c => c.column === 'quantity')
  }
  const first = count(owner), second = count(other)
  assert.equal(first.value, owner === 'JAMUR' ? '2' : '1', id)
  assert.equal(second?.value, replacement, id)
  if (owner === 'JAMUR') {
    assert.notEqual(first.valueWord, second.valueWord)
    assert(first.box[3] <= second.box[1])
  }
}

// Both transcripts have four leading decimal quantities. Some OCR
// passes split the third one. The table number sits above the first.
for (const engine of ['pp', 'mlkit']) {
  const id = 'issue_58-sg-044-' + engine
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = [...collectNodes(document).values()]
  const items = purchaseRows(index)
  const words = new Set(), physical = new Set()
  assert.equal(index.context.sections.flatMap(s => s.tables.filter(t => t.annotations.role === 'line_items')).length, 1, id)
  assert.equal(items.length, 4, id)
  for (const [i, row] of items.entries()) {
    const get = key => row.cells.find(c => c.column === key)
    const name = get('description'), count = get('quantity'), amount = get('line_total')
    assert(name.value.includes(['Sotong', 'Cereal Prawn', 'Fried Rice', 'Prawn Paste Chicken'][i]), id)
    assert.equal(amount.value, ['20.00', '19.00', '14.00', '24.00'][i], id)
    assert.equal(count?.value, '1.00', id)
    assert.equal(get('unit_price'), undefined, id)
    assert(count.box[2] <= name.box[0], id)
    const center = (count.box[1] + count.box[3]) / 2
    assert(center >= name.box[1] && center < name.box[3], id)
    words.add(count.valueWord)
    const owner = cell => nodes.filter(({ node }) => node.metadata?.some(m =>
      m.kind === 'cell' && m.key === cell.column && m.valueWord === cell.valueWord && m.value === cell.value))
    const matches = owner(count)
    assert.equal(matches.length, 1, id)
    assert(matches[0].row, id)
    assert.equal(matches[0].row, owner(name)[0].row, id)
    assert.equal(matches[0].row, owner(amount)[0].row, id)
    assert(matches[0].node.text.startsWith('1.00'), id)
    physical.add(matches[0].row)
  }
  assert.equal(physical.size, 4, id)
  assert.equal(words.size, 4, id)
  assert(index.context.rows.some(r => r.selected && r.role === 'subtotal' && Number(r.amount) === 77), id)
}

// The selected field's source must not double as an item price.
// The cake receipt is the converse: a noisy address touches product
// names but has no claim on their prices.
for (const [id, roles, product] of [
  ['issue_20-mlkit', ['phone'], 'Egg McMuff'],
  ['issue_33-expressexpense-001-single', ['address']],
  ['issue_36-expressexpense-001-split-3-overlap', ['address'], 'Diet Coke'],
  ['issue_40-expressexpense-001-split-2', ['address'], 'Diet Coke'],
  ['issue_58-rb-3-taxiticket-769-mlkit', ['customer_id']],
  ['issue_58-sg-044-mlkit', ['address', 'phone'], 'Cereal Prawn'],
  ['issue_58-sg-044-pp', ['address', 'phone'], 'Cereal Prawn'],
  ['issue_58-sroie-x51005806720-pp', ['phone']],
  ['issue_58-sroie-x51006619697-mlkit', ['address'], 'FISH CAKE'],
  ['issue_58-sroie-x51006619697-pp', ['address'], 'FISH CAKE'],
  ['issue_7-pp', ['address'], 'Baja Shrimp'],
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const items = purchaseRows(index)
  if (product) assert(items.some(row => row.cells.some(c =>
    c.column === 'description' && c.value.includes(product))), id)
  const prices = items.flatMap(row => row.cells.filter(c => c.column === 'line_total'))
  const metadata = [...collectNodes(document).values()].flatMap(({ node }) => node.metadata ?? [])
  for (const role of roles) {
    const fields = index.context.rows.filter(r => r.selected && r.role === role)
    assert(fields.length, id)
    for (const field of fields) {
      const overlaps = c => c.valueWord < field.valueEnd && c.valueEnd > field.valueWord
      assert(!prices.some(overlaps), id)
      assert(!metadata.some(m => m.kind === 'cell' && m.key === 'line_total' && overlaps(m)), id)
      assert(metadata.some(m => m.kind === 'field' && m.key === role && overlaps(m)), id)
    }
  }
}

{
  const { index } = JSON.parse(readFileSync(join(root, 'cordtest_99.resolved.json')))
  assert.deepEqual(purchaseRows(index).map(row => row.cells.find(c => c.column === 'description').value),
    ['FL-Xmas 30 Off', 'FL Cake - French', 'PAKET SLICES', 'PAKET SLICES', '_FL Cake - Belgium'])
}

// Every recovered digit must have its own source. A cropped observation
// is addressed through the projection even if other tokens were skipped.
for (const [id, expected, fromStrip] of [
  ['cordtest_14', '111111', 4],
  ['cordtest_38', '111111511', 5],
  ['cordvalidation_59', '111111511', 6],
  ['cordtest_85', '31211111111', 7],
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const rows = purchaseRows(index)
  const evidence = index.priceRows
  const nodes = [...collectNodes(document).values()]
  assert.equal(rows.length, expected.length, id)
  let recovered = 0, last = -1
  for (const [i, row] of rows.entries()) {
    const name = row.cells.find(c => c.column === 'description')
    const count = row.cells.find(c => c.column === 'quantity')
    assert.equal(count?.value, expected[i], id)
    assert.equal(row.annotations.inferredQuantity, undefined, id)
    const mid = (count.box[1] + count.box[3]) / 2
    assert(mid > last && mid >= name.box[1] && mid < name.box[3], id)
    last = mid
    const source = evidence.sourceIds[count.valueWord]
    if (source >= evidence.originalCount) {
      const observed = evidence.observations.find(o => o.id === source)
      assert.equal(observed.kind, 'crop', id)
      assert.equal(observed.text, count.value, id)
      assert.deepEqual(observed.box, count.sources[0].box, id)
      assert.equal(observed.run, count.sources[0].run, id)
      recovered++
    }
    const matches = nodes.filter(({ node }) => node.metadata?.some(m => m.kind === 'cell' &&
      m.key === 'quantity' && m.valueWord === count.valueWord && m.value === count.value))
    assert.equal(matches.length, 1, id)
  }
  assert.equal(recovered, fromStrip, id)
}

// Neither scan has a receipt genre. The first product's "10x" cannot
// supply a count for either later product.
for (const id of ['cordtest_38', 'cordvalidation_59']) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const rows = purchaseRows(index)
  const nodes = [...collectNodes(document).values()]
  assert.equal(rows.length, 9, id)
  const caption = rows[2].cells.find(c => c.column === 'description')
  assert.equal(caption.value, 'Hotplate Tahu', id)
  assert(caption.sources.every(source => source.run === 0), id)
  for (const i of rows.keys()) {
    const pair = ['quantity', 'description'].map(key => {
      const cell = rows[i].cells.find(c => c.column === key)
      const matches = nodes.filter(({ node }) => node.metadata?.some(m =>
        m.key === key && m.valueWord === cell.valueWord && m.valueEnd === cell.valueEnd))
      assert.equal(matches.length, 1)
      assert.equal(matches[0].node.text, cell.value)
      return matches[0]
    })
    assert(pair[0].row && pair[0].row === pair[1].row)
    assert.notEqual(pair[0].node.id, pair[1].node.id)
  }
  assert.equal(rows[0].cells.find(c => c.column === 'description').value, 'XLB Org Pork 10x')
  assert.equal(rows[0].cells.find(c => c.column === 'quantity').value, '1')
  const counts = rows.slice(1, 3).map(r => r.cells.find(c => c.column === 'quantity'))
  for (const count of counts) {
    assert.equal(count.value, '1', id)
    const first = rows[0].cells.find(c => c.column === 'description')
    assert(count.box[2] < first.box[0], id)
    assert((count.box[1] + count.box[3]) / 2 > first.box[3], id)
  }
}

// The modifier and its parent both say one. The quantity must be
// sourced from the modifier itself, even though its value is unchanged.
{
  const { document } = JSON.parse(readFileSync(join(root, 'cordvalidation_53.resolved.json')))
  const cells = [...collectNodes(document).values()].filter(({ node }) => node.text === '1 *Rhum')
  assert.equal(cells.length, 1)
  const annotations = cells[0].node.metadata.filter(m => m.kind === 'cell' && m.child === 0)
  assert.equal(annotations.find(m => m.key === 'description').value, '*Rhum')
  assert.equal(annotations.find(m => m.key === 'quantity').value, '1')
}

// Reconstruct explicit counts even in single-item, multiline and
// header-bearing tables. The aligned crop in Singapore 066 supplies
// four counts the original two-column grid omitted.
for (const [id, expected] of [
  ['cordvalidation_47', ['Seaweed Chicken']],
  ['cordvalidation_80', ['Sate Padang']],
  ['cordtest_83', ['COOKIES AND CREAM']],
  ['issue_26-pp', ['FLAT WH OAT', 'CINNAMON BUN']],
  ['issue_49-blind2-en-00-single-mlkit', ['Spaghetti Con Pollo', 'Jugo de Chinola']],
  ['issue_58-sg-066-mlkit', ['Cold Tomato Soup Spanish Style', 'Spicy Chicken Quesadilla',
    'Seafood & Chicken Mixed Paella', 'Potatoes With Bravas Sauce & Aioli', 'Red Sangria By the Bottle']],
]) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = [...collectNodes(document).values()]
  const products = purchaseRows(index).filter(r => r.cells.some(c => c.column === 'quantity'))
  const table = nodes.find(({ node }) => node.kind === 'table' &&
    node.metadata?.some(m => m.key === 'line_items')).node
  assert.equal(table.columns, 3, id)
  assert.equal(table.metadata.find(m => m.key === 'quantity').physicalColumn, 0, id)
  assert.equal(table.metadata.find(m => m.key === 'line_total').physicalColumn, 2, id)
  for (const row of table.children.flatMap(group => group.children)) {
    assert.equal(row.children.reduce((n, c) => n + (c.colspan ?? 1), 0), 3, id)
  }
  assert.deepEqual(products.map(r => r.cells.find(c => c.column === 'description').value), expected, id)
  for (const product of products) {
    const row = ['quantity', 'description', 'line_total'].map(key => {
      const cell = product.cells.find(c => c.column === key)
      const found = nodes.filter(({ node }) => node.metadata?.some(m =>
        m.key === key && m.valueWord === cell.valueWord && m.valueEnd === cell.valueEnd))
      assert.equal(found.length, 1, id)
      assert.equal(found[0].node.kind, 'cell', id)
      if (key === 'quantity') assert.equal(found[0].node.text, cell.value, id)
      return found[0]
    })
    assert(row[0].row && row.every(x => x.row === row[0].row), id)
    assert.deepEqual(row.map(x => x.node.id), row[0].parent.children.map(c => c.id), id)
    assert(row[0].node.at[0][3] <= row[1].node.at[0][1], id)
    assert(table.at[0][1] <= row[0].node.at[0][1], id)
    if (id === 'issue_58-sg-066-mlkit') {
      const name = row[1].node
      assert.deepEqual(name.lines[0].slice(0, 2), [0, name.text.length])
      const count = product.cells.find(c => c.column === 'quantity')
      assert.equal(count.sources[0].kind, 'ocr')
      if (count.sources[0].run > 0) {
        assert.deepEqual(row[0].node.at[0].slice(1), count.box.map(n => n / 100))
      }
    }
  }
}

// Postal codes, phones and registration numbers are not purchases. A
// zero-padded integer never is; with cents on other products, neither
// is a bare integer far from all of them. Their removal can unblock
// the real basket, as on the synthetic invoice.
for (const [id, junk] of [
  ['financial_82016caf60550210', ['12345']],
  ['issue_20-mlkit', ['80249', '9100']],
  ['issue_58-rb-1-purchaseticket-1063-pp', ['06400']],
  ['issue_58-sg-066-pp', ['098585', '0010209']],
  ['issue_58-sg-050-pp', ['518070', '9620']],
  ['issue_33-portuguese-002-single', ['00744886']],
]) {
  const { index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const totals = purchaseRows(index).map(r => r.cells.find(c => c.column === 'line_total')?.value)
  for (const value of junk) assert(!totals.includes(value), id + ' ' + value)
}
{
  const { index } = JSON.parse(readFileSync(join(root, 'pdf_9c4f0a47f2e4a044.resolved.json')))
  assert(!index.context.rows.some(r => r.selected && r.role === 'item_count'), 'heading is not a count')
  assert.deepEqual(purchaseRows(index).map(r => r.cells.find(c => c.column === 'line_total').value),
    ['260.00', '102.00', '50.40', '27.00', '25.00'])
}
{
  const { index } = JSON.parse(readFileSync(join(root, 'agami-indian-bank-statements_32ba48632afb8999.resolved.json')))
  assert(!index.context.rows.some(r => r.role === 'service_charge'), 'merchant name is not a charge caption')
}

// A description ending in a colon is a caption of the value beside it.
// None of the 516 CORD gold products ends in one; every predicted item
// that did was a caption (Amount:, Tax Rate:, CLIENT ID:, Table A.2:).
for (const id of ['cordtest_1', 'cordtest_50', 'issue_39-expressexpense-004-split-2',
  'issue_58-rb-3-taxiticket-769-pp', 'icdar2013_eac39899ecd14a16']) {
  const { index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  for (const row of purchaseRows(index)) {
    const name = row.cells.find(c => c.column === 'description')?.value ?? ''
    assert(!/[:：]\s*$/.test(name), id + ' caption ' + name)
  }
}
