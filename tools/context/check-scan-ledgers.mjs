// Offline D1121 regression. Pass a directory of livebank_<hash>.resolved.json
// files produced by the structure audit. No document text leaves this process.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

const [, , outputs, root = 'corpus/financial/agami-indian-bank-statements/train'] = process.argv
assert(outputs, 'Pass the structure audit directory')
const cents = x => Math.round(Number(x) * 100)
const minimum = new Map([['010962604aa11b7e', { pairs: 149, signed: 138 }], ['027d5cab33544e65', { pairs: 98, signed: 0, preceding: 19, following: 51 }]])

const normalize = s => (s ?? '').normalize('NFKC').toLowerCase().replace(/[^\p{L}\p{N}]/gu, '')

function check(id, document, refs) {
  let start = 0, pairs = 0, signed = 0, incomplete = 0
  let preceding = 0, following = 0, ambiguous = 0
  const descriptions = refs.map(r => normalize(r.description))
  function walk(n) {
    const table = n.metadata?.find(m => m.kind === 'table' && m.key === 'transactions')
    if (n.kind !== 'table' || !table) {
      n.children?.forEach(walk)
      return
    }
    const direction = n.metadata.find(m => m.kind === 'column' &&
      m.tableId === table.tableId && m.key === 'direction')
    for (const group of n.children.filter(g => g.kind === 'rowgroup' && g.role === 'body')) {
      const anchors = new Map()
      for (const row of group.children) {
        const entries = row.children.flatMap(c => c.metadata ?? [])
          .filter(m => m.kind === 'cell' && m.tableId === table.tableId && m.amount != null)
        if (!entries.length) continue
        const balances = entries.filter(m => m.key === 'balance')
        const movements = entries.filter(m => ['credit', 'debit', 'amount'].includes(m.key))
        if (balances.length !== 1 || movements.length !== 1) {
          incomplete++
          continue
        }
        const amount = movements[0]
        const token = direction && row.children[direction.physicalColumn]?.text
        const sign = amount.key === 'debit' ? -1 : amount.key === 'credit' ? 1 :
          token && token === direction.negativeToken ? -1 : token && token === direction.positiveToken ? 1 : 0
        // Require a subsequence. Missing transactions do not shift every
        // subsequent prediction, and a reference can only be consumed once.
        const index = refs.findIndex((r, i) => {
          if (i < start) return false
          const value = r.debit ?? r.credit ?? r.transaction_amount
          const balance = r.balance ?? r.available_balance
          const expected = r.debit != null || r.cr_dr === 'DR' ? -1 :
            r.credit != null || r.cr_dr === 'CR' ? 1 : 0
          return value != null && balance != null && (!sign || sign === expected) &&
            Math.abs(cents(value)) === Math.abs(cents(amount.amount)) &&
            cents(balance) === cents(balances[0].amount)
        })
        assert(index >= 0, id + ' unmatched or out-of-order pair at row ' + row.id)
        anchors.set(row, index)
        start = index + 1
        pairs++
        if (sign) signed++
      }
      // Only a group with one transaction can express unique ownership.
      if (anchors.size !== 1 || group.children.length > 3) continue
      const [[anchor, index]] = anchors
      for (const row of group.children) {
        if (row === anchor || row.children[0].text || row.children.slice(-2).some(c => c.text)) continue
        const content = row.children.filter(c => c.text)
        if (content.length !== 1) continue
        const fragment = normalize(content[0].text)
        if (fragment.length < 6 || descriptions.filter(d => d.includes(fragment)).length !== 1) {
          ambiguous++
          continue
        }
        assert(descriptions[index].includes(fragment), id + ' wrong description owner at row ' + row.id)
        if (group.children.indexOf(anchor) < group.children.indexOf(row)) preceding++
        else following++
      }
    }
  }
  walk(document.body)
  console.log({ id, references: refs.length, pairs, signed, incomplete, preceding, following, ambiguous })
  assert(preceding >= (minimum.get(id).preceding ?? 0), id + ' lost preceding owners')
  assert(following >= (minimum.get(id).following ?? 0), id + ' lost following owners')
  assert(pairs >= minimum.get(id).pairs, id + ' lost amount and balance coverage')
  assert(signed >= minimum.get(id).signed, id + ' lost direction coverage')
}

for (const type of [1, 2]) {
  const scans = join(root, 'India_Bank_Statement_Scanned_Type' + type)
  const digital = join(root, 'India_Bank_Statement_Digital_Type' + type)
  for (const file of readdirSync(scans).filter(f => /^\d.*\.pdf$/.test(f))) {
    const id = createHash('sha256').update(readFileSync(join(scans, file))).digest('hex').slice(0, 16)
    if (!minimum.has(id)) continue
    const { document } = JSON.parse(readFileSync(join(outputs, 'livebank_' + id + '.resolved.json')))
    const { transactions } = JSON.parse(readFileSync(join(digital, file.replace(/\.pdf$/, '.json'))))
    check(id, document, transactions)
    minimum.delete(id)
    break
  }
}
assert.equal(minimum.size, 0, 'missing pinned scans')
