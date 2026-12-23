// Offline audit of paired native driver outputs. See STRUCTURE.md.
// Only counts and case IDs leave the input directory. No document text.
import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { quantity } from './score-cord-payments.mjs'

const read = path => JSON.parse(readFileSync(path, 'utf8'))
const distinct = xs => new Set(xs).size
const norm = s => String(s ?? '').normalize('NFKC').toLowerCase().replace(/[^\p{L}\p{N}]/gu, '')
const price = s => String(s ?? '').replace(/[^0-9-]/g, '')
const summary = new Set(['subtotal', 'amount_due', 'total', 'tax', 'tip', 'change', 'card_payment', 'cash_payment'])

// A diagnostic for the simplest paragraph-repair candidates. Treat
// right-before-left as a separate case. Do not assume either is safe.
function adjacent(a, b) {
  if (a.n.kind !== 'paragraph' || b.n.kind !== 'paragraph' ||
      a.parent !== b.parent || Math.abs(a.order - b.order) !== 1 ||
      a.n.at?.length !== 1 || b.n.at?.length !== 1) return false
  const [p, , y, right, end] = a.n.at[0]
  const [q, left, z, , bottom] = b.n.at[0]
  const overlap = Math.min(end, bottom) - Math.max(y, z)
  return p === q && right < left && overlap > 0 && 2 * overlap >= Math.min(end - y, bottom - z)
}

// Some receipts print a quantity and unit price beside the name, then a
// code and extended price below. Track this separately from same-row pairs.
function codedPair(cells, a, b, nodes, owners) {
  const first = nodes.get(a.row), second = nodes.get(b.row)
  if (!first || !second || first.parent !== second.parent || second.position !== first.position + 1 ||
      owners.get(a.row).size !== 1 || owners.get(b.row).size !== 1) return false
  const code = cells.find(c => c.m.key === 'item_code')
  const rate = cells.find(c => c.m.key === 'unit_price')
  const quantity = cells.find(c => c.m.key === 'quantity')
  if (code?.row !== b.row || rate?.row !== a.row || quantity?.row !== a.row ||
      code.cell === b.cell || rate.cell === a.cell || rate.cell === quantity.cell) return false
  return cells.every(c => c.cell != null && c.m.binding !== 'unbound' &&
    (c.row === a.row || c.row === b.row) && c.table === a.table &&
    norm(c.m.value) && (c === rate || c === b
      ? price(c.n.text) === price(c.m.value)
      : c === code ? norm(c.n.text) === norm(c.m.value) : norm(c.n.text).includes(norm(c.m.value))))
}

function text(n) {
  return [n.text ?? '', ...(n.children ?? []).map(text)].join(' ').replace(/\s+/gu, ' ').trim()
}

function shape(n) {
  return [n.kind, n.role, n.columns, n.colspan, n.rowspan, n.children?.map(shape)]
}

export function audit(before, { document, index }, menu = []) {
  const original = text(before.body), resolved = text(document.body)
  const inventory = s => s.split(' ').sort().join(' ')
  const out = {
    pages: document.pages.length, changed: +(JSON.stringify(shape(before.body)) !== JSON.stringify(shape(document.body))),
    textChanged: +(original !== resolved), tokensChanged: +(original !== resolved && inventory(original) !== inventory(resolved)),
    textNodes: 0, grids: 0, gridRows: 0, facets: 0, broken: 0, badLinks: 0, limited: +!!(index.context.bindingLimited || index.context.limited),
    definitions: 0, definitionPairs: 0, sameRowFields: 0, sharedAmountCells: 0, paragraphFields: 0, bodyGroups: 0,
    fields: 0, unbound: 0, multipart: 0, labelled: 0, missingLabel: 0, splitField: 0, headerField: 0, summaryConflict: 0,
    tables: 0, rooted: 0, transactions: 0, ledgers: 0, furnitureRows: 0, bodyRows: 0, columns: 0, mapped: 0, wrongColumn: 0, complete: 0, fragmented: 0,
    rows: 0, missing: 0, outside: 0, split: 0, together: 0, collapsed: 0, shared: 0, reversed: 0, strict: 0,
    countedPairs: 0, separateCounts: 0, inlineCounts: 0, sameRowCounts: 0, displacedCounts: 0, unplacedCounts: 0,
    alignedCorrectCounts: 0, referenceCounts: 0, correctCounts: 0, wrongCounts: 0, separateCorrectCounts: 0,
    inferredCounts: 0, missingInferenceBindings: 0, correctInferredCounts: 0, wrongInferredCounts: 0,
    modifiers: 0, detached: 0, pairs: 0, codedPairs: 0, goldCodedPairs: 0, intact: 0, reversedPairs: 0, adjacent: 0, priceFirst: 0, goldAdjacent: 0, goldPriceFirst: 0, gold: menu.length, matched: 0, preserved: 0, goldMissing: 0, goldOutside: 0, goldSplit: 0, goldMerged: 0, inText: 0, uniqueGold: 0
  }
  const nodes = new Map(), meta = [], tables = new Map(), owners = new Map(), summaries = new Set()
  const amountWords = new Map()
  function walk(n, table, row, cell, parent, position) {
    if (n.kind === 'table') { table = n.id; row = cell = undefined; out.grids++ }
    if (n.kind === 'row') { row = n.id; cell = undefined; out.gridRows++ }
    if (n.kind === 'cell') cell = n.id
    if (n.kind === 'definition') out.definitions++
    if (n.kind === 'rowgroup' && n.role === 'body') out.bodyGroups++
    if (n.text?.trim()) out.textNodes++
    const loc = { n, table, row, cell, parent, position, order: nodes.size }
    if (nodes.has(n.id)) throw Error('duplicate node')
    nodes.set(n.id, loc)
    for (const m of n.metadata ?? []) {
      meta.push({ ...loc, m })
      if (m.kind === 'table' && m.key !== 'table') {
        if (tables.has(m.tableId)) throw Error('duplicate semantic table')
        tables.set(m.tableId, { ...loc, m, rows: new Map(), columns: new Map() })
      }
    }
    let offset = 0
    for (const c of n.children ?? []) {
      walk(c, table, row, cell, n.id, offset)
      offset += c.colspan ?? 1
    }
  }
  walk(document.body)
  for (const f of document.furniture ?? []) walk(f)
  for (const [i, f] of index.facets.entries()) {
    out.facets++
    if (nodes.get(f.node)?.n.metadata?.[f.metadata]?.key !== f.key ||
        (f.parent != null && !(Number.isInteger(f.parent) && f.parent >= 0 && f.parent < i))) out.broken++
  }
  for (const loc of meta) {
    const { m, row } = loc
    for (const key of ['sourceNode', 'nextNode', 'labelNode', 'headerNode']) {
      if (key in m && !nodes.has(m[key])) out.badLinks++
    }
    if ('continuationNode' in m) {
      const tail = nodes.get(m.continuationNode)
      const headRow = nodes.get(row), tailRow = nodes.get(tail?.row)
      const paragraphs = loc.n.kind === 'paragraph' && tail?.n.kind === 'paragraph' &&
        loc.parent === tail.parent && tail.position === loc.position + 1
      const cells = loc.n.kind === 'cell' && tail?.n.kind === 'cell' &&
        loc.position === 0 && tail.position === 0 && headRow && tailRow &&
        headRow.parent === tailRow.parent && tailRow.position === headRow.position + 1
      if (!paragraphs && !cells) out.badLinks++
    }
    if (m.kind === 'field') {
      out.fields++
      if (m.binding === 'unbound') out.unbound++
      if (m.binding === 'multipart') out.multipart++
      if (summary.has(m.key) && row != null) summaries.add(row)
      // Same-row labels can conceal several printed prices in a single cell.
      // Count the cell once, ignoring alternative roles for the same reading.
      if (loc.cell != null && m.amount != null && m.valueWord >= 0 && m.binding !== 'unbound') {
        const first = amountWords.get(loc.cell)
        if (first === undefined) amountWords.set(loc.cell, m.valueWord)
        else if (first !== null && first !== m.valueWord) {
          out.sharedAmountCells++
          amountWords.set(loc.cell, null)
        }
      }
      if (m.label) {
        out.labelled++
        const label = nodes.get(m.labelNode)
        if (!label) out.missingLabel++
        else if (row != null && label.row != null) {
          if (label.row === row && label.cell !== loc.cell) out.sameRowFields++
          if (label.row !== row) {
            out.splitField++
            const group = loc => nodes.get(nodes.get(loc.row)?.parent)?.n.role
            if (label.table === loc.table && group(label) === 'head' && group(loc) === 'body') out.headerField++
          }
        } else if (label.n.kind === 'term' && loc.n.kind === 'definition' &&
                   label.parent === loc.parent && label.position + 1 === loc.position) out.definitionPairs++
        else if (label.n.kind === 'paragraph' && loc.n.kind === 'paragraph') out.paragraphFields++
      }
    }
    if (m.kind === 'column' && tables.has(m.tableId)) {
      out.columns++
      if (m.physicalColumn != null) {
        out.mapped++
        tables.get(m.tableId).columns.set(m.key, m.physicalColumn)
      }
    }
    if (m.kind !== 'cell') continue
    const t = tables.get(m.tableId)
    if (!t) throw Error('orphan cell')
    if (!t.rows.has(m.row)) t.rows.set(m.row, { main: [], children: new Map() })
    const r = t.rows.get(m.row)
    if (m.child != null) {
      if (!r.children.has(m.child)) r.children.set(m.child, [])
      r.children.get(m.child).push(loc)
    } else {
      r.main.push(loc)
      if (row != null) {
        if (!owners.has(row)) owners.set(row, new Set())
        owners.get(row).add(r)
      }
    }
  }
  const expected = index.context.sections.flatMap(s => s.tables ?? [])
  if (expected.length !== [...tables.values()].filter(t => t.m.balanceMatches == null).length) throw Error('table count mismatch')
  const used = new Set()
  for (const [id, t] of tables) {
    const ref = t.m.balanceMatches == null ? expected[id] : undefined
    if (t.m.balanceMatches != null) out.ledgers++
    else {
      if (ref?.annotations.role !== t.m.key) throw Error('table mismatch')
      for (let j = 0; j < ref.rows.length; j++) {
        if (!t.rows.has(j)) throw Error('missing semantic row')
      }
    }
    out.tables++
    if (t.m.key === 'transactions') out.transactions++
    if (t.table == null) out.rooted++
    if (t.m.balanceMatches != null) {
      for (const g of t.n.children ?? []) {
        if (g.kind === 'rowgroup' && g.role === 'body') out.bodyRows += g.children.length
      }
    }
    const grids = new Set()
    let high = -1, complete = !!t.table && t.rows.size > 0 && (!ref || ref.rows.length === t.rows.size)
    for (const [i, r] of [...t.rows].sort(([a], [b]) => a - b)) {
      const cells = r.main, row = cells[0].row
      const check = (group, source) => {
        const signature = (key, x) => [key, x.valueWord, x.valueEnd].join('/')
        if (group.map(x => signature(x.m.key, x.m)).sort().join('|') !==
            source.cells.map(x => signature(x.column, x)).sort().join('|')) throw Error('cell mismatch')
      }
      if (ref) check(cells, ref.rows[i])
      if (ref && r.children.size !== (ref.rows[i].children?.length ?? 0)) throw Error('modifier mismatch')
      for (const [j, child] of r.children) {
        check(child, ref.rows[i].children[j])
        out.modifiers++
        if (cells[0].table == null || child.some(c => c.table !== cells[0].table)) out.detached++
      }
      out.rows++
      for (const c of cells) {
        if (c.table != null) grids.add(c.table)
        const pos = t.columns.get(c.m.key)
        if (pos != null && nodes.get(c.cell)?.position !== pos) out.wrongColumn++
      }
      if (cells.some(c => !c.n.kind)) out.furnitureRows++
      let strict = false
      if (cells.some(c => c.m.binding === 'unbound')) out.missing++
      else if (cells.some(c => c.cell == null || c.row == null)) out.outside++
      else if (cells.some(c => c.row !== row)) out.split++
      else {
        out.together++
        const collapsed = distinct(cells.map(c => c.cell)) < cells.length
        const shared = owners.get(row).size > 1
        const order = nodes.get(row).order
        if (collapsed) out.collapsed++
        if (shared) out.shared++
        if (order < high) out.reversed++
        if (summaries.has(row) && t.m.key === 'line_items') out.summaryConflict++
        strict = !collapsed && !shared && order >= high
        high = Math.max(high, order)
        if (strict) out.strict++
      }
      if (!strict || cells[0].table !== t.table) complete = false
      const a = cells.find(c => c.m.key === 'description'), b = cells.find(c => c.m.key === 'line_total')
      if (!a || !b) continue
      out.pairs++
      const intact = a.cell != null && b.cell != null && a.cell !== b.cell && a.row === b.row
      if (intact) out.intact++
      const count = cells.find(c => c.m.key === 'quantity')
      const annotation = ref?.rows[i].annotations
      const inferred = annotation?.inferredQuantity
      if (inferred != null) {
        if (count || !Number.isInteger(inferred) || inferred <= 0 || !annotation.quantityInference)
          throw Error('invalid quantity inference')
        out.inferredCounts++
      }
      if (inferred !== a.m.inferredQuantity || annotation?.quantityInference !== a.m.quantityInference)
        out.missingInferenceBindings++
      const separate = count && intact && count.row === a.row && count.cell != null &&
        count.cell !== a.cell && count.cell !== b.cell && count.m.binding !== 'unbound'
      // Measure placement against the description even when the price is split.
      const placed = count && count.cell != null && a.cell != null && count.row != null && a.row != null &&
        count.m.binding !== 'unbound' && a.m.binding !== 'unbound'
      const sameRow = placed && count.row === a.row
      if (count) {
        out.countedPairs++
        if (!placed) out.unplacedCounts++
        else if (!sameRow) out.displacedCounts++
        else {
          out.sameRowCounts++
          if (count.cell === a.cell) out.inlineCounts++
        }
      }
      if (separate) out.separateCounts++
      const coded = !intact && codedPair(cells, a, b, nodes, owners)
      if (coded) out.codedPairs++
      if (a.n.id && b.n.id && a.order > b.order) out.reversedPairs++
      const aligned = adjacent(a, b)
      if (aligned) {
        out.adjacent++
        if (a.order > b.order) out.priceFirst++
      }
      const k = menu.findIndex((x, j) => !used.has(j) && norm(x.nm) === norm(a.m.value) && price(x.price) === price(b.m.value))
      if (k < 0) continue
      used.add(k)
      out.matched++
      // Score quantities only after matching the name and price independently.
      // Duplicate labels with different counts have no unambiguous pairing.
      const expectedCount = quantity(menu[k].cnt)
      if (expectedCount !== null && !menu.some((x, j) => j !== k && norm(x.nm) === norm(menu[k].nm) &&
          price(x.price) === price(menu[k].price) && quantity(x.cnt) !== expectedCount)) {
        out.referenceCounts++
        if (count && quantity(count.m.value) === expectedCount) {
          out.correctCounts++
          if (sameRow) out.alignedCorrectCounts++
          if (separate) out.separateCorrectCounts++
        } else if (count) out.wrongCounts++
        else if (inferred != null) {
          if (String(inferred) === expectedCount) out.correctInferredCounts++
          else out.wrongInferredCounts++
        }
      }
      if (coded) out.goldCodedPairs++
      if (aligned) {
        out.goldAdjacent++
        if (a.order > b.order) out.goldPriceFirst++
      }
      if (!a.n.id || !b.n.id) out.goldMissing++
      else if (a.cell == null || b.cell == null) out.goldOutside++
      else if (a.row !== b.row) out.goldSplit++
      else if (a.cell === b.cell) out.goldMerged++
      else {
        out.preserved++
        if (norm(a.n.text).includes(norm(menu[k].nm)) && price(b.n.text) === price(menu[k].price)) {
          out.inText++
          if (owners.get(a.row).size === 1) out.uniqueGold++
        }
      }
    }
    if (complete) out.complete++
    if (grids.size > 1) out.fragmented++
  }
  return out
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [, , dir, cord] = process.argv
  for (const file of readdirSync(dir).filter(f => f.endsWith('.resolved.json')).sort()) {
    const id = file.slice(0, -'.resolved.json'.length)
    const m = /^cord(test|validation)_(\d+)$/.exec(id)
    let menu = []
    if (m && cord) {
      const label = read(join(cord, m[1], 'cord_' + m[2].padStart(5, '0') + '.json'))
      menu = [JSON.parse(label.ground_truth).gt_parse.menu].flat().filter(x => norm(x?.nm) && price(x?.price))
    }
    try {
      console.log(JSON.stringify({ id, ...audit(read(join(dir, id + '.reconstructed.json')), read(join(dir, file)), menu) }))
    } catch (e) {
      console.error(id, e.message)
      process.exitCode = 1
    }
  }
}
