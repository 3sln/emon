import assert from 'node:assert/strict'
import test from 'node:test'
import { audit } from './structure-audit.mjs'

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
  const run = () => audit(base, { document, index }, [{ nm: 'TEA', price: '10000' }])
  return { cells, table, body, document, index, rows, run }
}

test('a resolved pair needs distinct cells, even when the index points at a table', () => {
  const { cells, run } = receipt()
  assert.equal(run().complete, 1)
  assert.equal(run().inText, 1)
  cells[0].metadata.push(...cells.pop().metadata)
  const r = run()
  assert.equal(r.together, 1)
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
