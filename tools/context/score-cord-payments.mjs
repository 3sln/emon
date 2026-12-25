// Compare the five payment roles in a complete 200-image CORD structure audit.
// Only scalar, numeric reference fields enter the denominator. Count duplicate
// selections as failures even when one of the amounts matches the reference.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'

const roles = {
  subtotal: ['sub_total', 'subtotal_price'],
  tax: ['sub_total', 'tax_price'],
  total: ['total', 'total_price'],
  cash: ['total', 'cashprice'],
  change: ['total', 'changeprice']
}

const additionalRoles = {
  service_charge: ['sub_total', 'service_price'],
  discount: ['sub_total', 'discount_price'],
  card_payment: ['total', 'creditcardprice'],
  electronic_payment: ['total', 'emoneyprice'],
  item_count: ['total', 'menuqty_cnt']
}

// CORD sometimes includes the opening parenthesis or quantity caption.
// Only complete integer quantities qualify. Never treat a price as a count.
export function quantity(raw) {
  if (typeof raw !== 'string') return null
  const parts = /^(?:\((?:Qty=)?)?(\d+)(?:\.00)?(?:xITEMS)?\)?$/i.exec(raw.trim())
  return parts ? String(Number(parts[1])) : null
}

function isCount(role) {
  return role === 'item_count' || role === 'product_count'
}

// CORD writes a discount with or without its minus sign (`-5,000` and
// `5,000` both occur), and the engine may write it either way. Only the
// magnitude is compared for that role.
function unsigned(role, amount) {
  return role === 'discount' && typeof amount === 'string' ? amount.replace(/^-/, '') : amount
}

function comparable(row) {
  return isCount(row.role) ? quantity(row.value) : unsigned(row.role, row.amount)
}

export function rupiah(raw) {
  if (typeof raw !== 'string') return null
  const value = raw.trim().replace(/^(?:Rp\.?|[:*])\s*/i, '')
  const parts = /^(-?)(\d+|\d{1,3}(?:[., ]\d{3})+)(?:[.,](\d\d))?$/.exec(value)
  if (!parts) return null
  return parts[1] + Number(parts[2].replace(/[., ]/g, '')) + '.' + (parts[3] ?? '00')
}

// CORD's total is what the customer pays. A receipt that prints only
// `DUE` or `Total Bayar` states that amount as an amount due, and the
// engine encodes the concept written. With no total selected, the
// amount due stands for it.
export function payable(rows, role) {
  const hits = rows.filter(r => r.selected && r.role === role)
  return role === 'total' && !hits.length ? rows.filter(r => r.selected && r.role === 'amount_due') : hits
}

export function matches(rows, role, amount) {
  const hits = payable(rows, role)
  return hits.length === 1 && comparable(hits[0]) === amount
}

// A matching amount under a different role is a lead for review. Cash
// and total often have the same amount, so this cannot prove a mix-up.
export function reason(rows, role, amount) {
  const selected = rows.filter(r => r.selected)
  if (selected.some(r => r.role === role && comparable(r) === amount)) return 'duplicate'
  if (selected.some(r => r.alternatives?.some(a => a.role === role && comparable(a) === amount))) return 'alternative'
  if (selected.some(r => r.role !== role && !isCount(role) && !isCount(r.role) && comparable(r) === amount)) return 'otherRole'
  return selected.some(r => r.role === role) ? 'wrong' : 'missing'
}

// Require the same selected field to be reachable through the public index.
// A document-level fallback keeps the value usable but has no source leaf.
export function paymentSources({ document, index }) {
  const nodes = new Map(), ids = new Set()
  const selected = new Map(index.context.rows.filter(r => r.selected).map(r => [r.fieldId, r]))
  function walk(node) {
    nodes.set(node.id, node)
    node.children?.forEach(walk)
  }
  walk(document.body)
  document.furniture?.forEach(walk)
  // A split payment must resolve both printed fragments in both representations.
  let words
  function linked(row, field) {
    const keys = ['valueWord', 'valueEnd', 'continuationWord', 'continuationEnd']
    if (!keys.slice(2).some(k => k in row || k in field)) return true
    if (!keys.every(k => Number.isInteger(row[k]) && row[k] === field[k])) return false
    if (row.valueEnd !== row.valueWord + 1 || row.continuationWord <= row.valueEnd ||
        row.continuationEnd !== row.continuationWord + 1) return false
    words ??= new Set(index.sources?.map(s => s.word))
    return row.sources?.length === 2 && [row.valueWord, row.continuationWord]
      .every((word, i) => words.has(word) && row.sources[i].word === word)
  }
  for (const facet of index.facets) {
    const node = nodes.get(facet.node)
    const field = node?.metadata?.[facet.metadata]
    const row = selected.get(field?.fieldId)
    if (row && row.role === facet.key && comparable(row) != null && row.amount === field.amount &&
        row.value === field.value && node?.text?.trim() && field?.kind === 'field' && field.key === facet.key &&
        field.sourceNode === node.id && field.binding !== 'unbound' && linked(row, field)) ids.add(field.fieldId)
  }
  return ids
}

// Review leads only. A number in the body can belong to a different field.
export function bodyAmounts(body) {
  const amounts = new Set()
  function walk(node) {
    if (node.text) {
      const whole = rupiah(node.text)
      if (whole != null) amounts.add(whole)
      else for (const token of node.text.split(/\s+/)) {
        const amount = rupiah(token)
        if (amount != null) amounts.add(amount)
      }
    }
    node.children?.forEach(walk)
  }
  walk(body)
  return amounts
}

function reading(path) {
  const data = JSON.parse(readFileSync(path, 'utf8'))
  return { rows: data.index.context.rows, sources: paymentSources(data), body: bodyAmounts(data.document.body) }
}

function sourced({ rows, sources }, role, amount) {
  return payable(rows, role).some(r => comparable(r) === amount && sources.has(r.fieldId))
}

function compare(labels, current, baseline, fields) {
  const read = path => JSON.parse(readFileSync(path, 'utf8'))
  const stats = {}, misses = {}
  const gains = [], losses = [], sourceGains = [], sourceLosses = [], visibleMisses = {}, unlinkedMatches = {}
  const receipts = { scored: 0, complete: 0, ...(baseline && { previous: 0 }) }
  for (const split of ['test', 'validation']) {
    for (let i = 0; i < 100; i++) {
      const name = 'cord' + split + '_' + i
      const label = read(join(labels, split, 'cord_' + String(i).padStart(5, '0') + '.json'))
      const truth = JSON.parse(label.ground_truth).gt_parse
      const load = dir => reading(join(dir, name + '.resolved.json'))
      const now = load(current), old = baseline && load(baseline)
      const { rows } = now
      let scored = 0, correct = 0, previous = 0
      for (const [role, [group, key]] of Object.entries(fields)) {
        const raw = truth[group]?.[key]
        if (raw == null) continue
        const stat = stats[role] ??= { numeric: 0, skipped: 0, correct: 0, sourced: 0, ...(old && { previous: 0, previousSourced: 0 }) }
        const amount = isCount(role) ? quantity(raw) : unsigned(role, rupiah(raw))
        if (amount === null) {
          stat.skipped++
          continue
        }
        stat.numeric++
        scored++
        const hit = matches(rows, role, amount)
        const linked = hit && sourced(now, role, amount)
        if (hit) {
          stat.correct++
          if (linked) stat.sourced++
          else (unlinkedMatches[role] ??= []).push(name)
          correct++
        } else {
          const counts = misses[role] ??= { duplicate: 0, alternative: 0, otherRole: 0, wrong: 0, missing: 0 }
          counts[reason(rows, role, amount)]++
          if (!isCount(role) && now.body.has(amount)) (visibleMisses[role] ??= []).push(name)
        }
        if (old) {
          const before = matches(old.rows, role, amount)
          if (before) {
            stat.previous++
            if (sourced(old, role, amount)) stat.previousSourced++
            previous++
          }
          const wasLinked = before && sourced(old, role, amount)
          if (linked !== wasLinked) (linked ? sourceGains : sourceLosses).push(name + '/' + role)
          if (hit !== before) (hit ? gains : losses).push(name + '/' + role)
        }
      }
      if (scored) {
        receipts.scored++
        if (correct === scored) receipts.complete++
        if (old && previous === scored) receipts.previous++
      }
    }
  }
  console.log({ receipts })
  console.table(stats)
  console.table(misses)
  if (baseline) console.log({ gains, losses, sourceGains, sourceLosses })
  console.log({ visibleMisses, unlinkedMatches })
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const args = process.argv.slice(2)
  let fields = roles
  if (args[0] === '--additional') fields = additionalRoles
  if (args[0] === '--products') fields = { product_count: ['total', 'menutype_cnt'] }
  if (fields !== roles) args.shift()
  const [labels, current, baseline] = args
  if (!current) throw new Error('Pass [--additional|--products] CORD_ROOT AUDIT_DIR [BASELINE_DIR]')
  compare(labels, current, baseline, fields)
}
