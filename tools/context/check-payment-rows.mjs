// Offline regression against resolved issue outputs from the structure audit.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

const root = process.argv[2]
assert(root, 'Pass the structure audit directory')
check('issue_49-cord-072-single-mlkit', true)
check('cordtest_72', false)

function check(id, table) {
  const { document, index } = JSON.parse(readFileSync(join(root, id + '.resolved.json')))
  const nodes = new Map()
  function collect(node, row, parent) {
    if (node.kind === 'row') row = node.id
    nodes.set(node.id, { node, row, parent })
    node.children?.forEach(child => collect(child, row, node))
  }
  collect(document.body)
  const rows = new Set()
  for (const [key, amount, displaced] of [
    ['subtotal', '15909.00'], ['tax', '1591.00'], ['total', '17500.00', 'cash'],
    ['cash', '20000.00', 'change'], ['change', '2500.00']
  ]) {
    const hits = index.facets.filter(f => f.key === key)
    assert.equal(hits.length, 1, key)
    const { node, row, parent } = nodes.get(hits[0].node)
    const field = node.metadata[hits[0].metadata]
    assert.equal(field.kind, 'field')
    assert.equal(field.key, key)
    assert.equal(field.amount, amount)
    assert.equal(field.sourceNode, node.id)
    assert.equal(node.text, field.value)
    const selected = index.context.rows.find(r => r.fieldId === field.fieldId && r.selected)
    assert.equal(selected.value, field.value)
    assert.equal(selected.label, field.label)
    const label = nodes.get(field.labelNode)
    assert.equal(label.node.text, field.label)
    if (table) {
      assert(row != null && !rows.has(row), key)
      rows.add(row)
      assert.equal(label.row, row)
    } else {
      assert.equal(node.kind, 'definition')
      assert.equal(label.node.kind, 'term')
      assert.equal(parent.kind, 'deflist')
      assert.equal(parent.children[parent.children.indexOf(node) - 1]?.id, label.node.id)
    }
    if (key === 'tax') assert.equal(field.edits, table ? 1 : 0)
    if (displaced) assert(node.metadata.some(m => m.kind === 'alternative' &&
      m.fieldId === field.fieldId && m.key === displaced && m.amount === amount))
  }
  console.log(id, 'five indexed payment rows and displaced alternatives verified')
}
