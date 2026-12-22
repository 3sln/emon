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

export function rupiah(raw) {
  if (typeof raw !== 'string') return null
  const value = raw.trim().replace(/^(?:Rp\.?|[:*])\s*/i, '')
  const parts = /^(-?)(\d+|\d{1,3}(?:[., ]\d{3})+)(?:[.,](\d\d))?$/.exec(value)
  if (!parts) return null
  return parts[1] + Number(parts[2].replace(/[., ]/g, '')) + '.' + (parts[3] ?? '00')
}

export function matches(rows, role, amount) {
  const hits = rows.filter(r => r.selected && r.role === role)
  return hits.length === 1 && hits[0].amount === amount
}

// A matching amount under a different role is a lead for review. Cash
// and total often have the same amount, so this cannot prove a mix-up.
export function reason(rows, role, amount) {
  const selected = rows.filter(r => r.selected)
  if (selected.some(r => r.role === role && r.amount === amount)) return 'duplicate'
  if (selected.some(r => r.alternatives?.some(a => a.role === role && a.amount === amount))) return 'alternative'
  if (selected.some(r => r.role !== role && r.amount === amount)) return 'otherRole'
  return selected.some(r => r.role === role) ? 'wrong' : 'missing'
}

function compare(labels, current, baseline) {
  const read = path => JSON.parse(readFileSync(path, 'utf8'))
  const stats = {}, misses = {}
  const gains = [], losses = []
  const receipts = { scored: 0, complete: 0, ...(baseline && { previous: 0 }) }
  for (const split of ['test', 'validation']) {
    for (let i = 0; i < 100; i++) {
      const name = 'cord' + split + '_' + i
      const label = read(join(labels, split, 'cord_' + String(i).padStart(5, '0') + '.json'))
      const truth = JSON.parse(label.ground_truth).gt_parse
      const load = dir => read(join(dir, name + '.resolved.json')).index.context.rows
      const rows = load(current), old = baseline && load(baseline)
      let scored = 0, correct = 0, previous = 0
      for (const [role, [group, key]] of Object.entries(roles)) {
        const raw = truth[group]?.[key]
        if (raw == null) continue
        const stat = stats[role] ??= { numeric: 0, skipped: 0, correct: 0, ...(old && { previous: 0 }) }
        const amount = rupiah(raw)
        if (amount === null) {
          stat.skipped++
          continue
        }
        stat.numeric++
        scored++
        const hit = matches(rows, role, amount)
        if (hit) {
          stat.correct++
          correct++
        } else {
          const counts = misses[role] ??= { duplicate: 0, alternative: 0, otherRole: 0, wrong: 0, missing: 0 }
          counts[reason(rows, role, amount)]++
        }
        if (old) {
          const before = matches(old, role, amount)
          if (before) {
            stat.previous++
            previous++
          }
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
  if (baseline) console.log({ gains, losses })
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [, , labels, current, baseline] = process.argv
  if (!current) throw new Error('Pass CORD_ROOT AUDIT_DIR [BASELINE_DIR]')
  compare(labels, current, baseline)
}
