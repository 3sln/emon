// Offline, document-disjoint transaction audit. No gold data reaches the SDK.
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {readFileSync, readdirSync} from 'node:fs';
import assert from 'node:assert/strict';

const [root, pack, split, driver = '.cache/emon-rs/target/release/emon-rs'] = process.argv.slice(2);
assert(['dev','holdout'].includes(split));
const base = root+'/agami-indian-bank-statements/train';
const layouts = readdirSync(base).filter(d=>d.includes('Digital')).sort();
assert.equal(layouts.length, 2);
const seen = new Set();
const cents = x => Math.round(Number(x)*100);
function printed(cell) {
  const picked = cell?.metadata?.find(m=>m.kind==='cell' && m.amount!=null);
  if (picked) return cents(picked.amount);
  const s = cell?.text?.trim() ?? '';
  if (!/^(?:(?:Rs\.|INR|₹)\s*)?[-−]?\s*[\d,]+\.\d\d\s*[-−]?$/iu.test(s)) return null;
  return cents(s.replace(/^Rs\./iu,'').replace(/[^.\d]/g,'')) * (/[-−]/u.test(s) ? -1 : 1);
}

// Compare reconstructed cell text against the two printed Agami formats.
// These are benchmark adapters only. No reference or format reaches Emon.
function datesMatch(ref, row) {
  if (ref.txn_posted_date != null)
    return row.posted === ref.txn_posted_date && row.valueDate === ref.value_date;
  const txn = /^(\d{2})-(\d{2})-(\d{4}) (\d{2}:\d{2}:\d{2})$/.exec(row.posted);
  const value = /^(\d{2}) ([A-Za-z]{3}) (\d{4})$/.exec(row.valueDate);
  if (!txn || !value) return false;
  const month = 'jan feb mar apr may jun jul aug sep oct nov dec'.split(' ').indexOf(value[2].toLowerCase()) + 1;
  return month > 0 && ref.date === `${txn[3]}-${txn[2]}-${txn[1]} ${txn[4]}` &&
    ref.value_date === `${value[3]}-${String(month).padStart(2,'0')}-${value[1]}`;
}
const compact = s => s?.replace(/\s+/gu, '');

for (const layout of layouts) {
  const files = readdirSync(base+'/'+layout).filter(f=>/^\d.*\.pdf$/.test(f)).sort();
  assert.equal(files.length, 100);
  const stats = {documents:0, statements:0, withLedger:0, ledgers:0, references:0,
    predictions:0, missingValue:0, differentPair:0, oppositeBalanceSign:0, incompleteRefs:0,
    amountAndBalance:0, signedMatches:0, complete:0, unbound:0,
    failedReferences:0, failedPredictions:0, failedMatches:0, verifiedUnchanged:0,
    pairOrFailure:0, completeWithFailures:0, samePosition:0, exactSequence:0,
    dates:0, descriptions:0, ellipsizedPrefixes:0, fullRows:0, fullSequences:0};
  for (const [i,file] of files.entries()) {
    const path = base+'/'+layout+'/'+file;
    const hash = createHash('sha256').update(readFileSync(path)).digest('hex');
    assert(!seen.has(hash));
    seen.add(hash);
    if ((i<10) !== (split==='dev')) continue;
    const {index,document} = JSON.parse(execFileSync(driver,
      ['--out=resolved','--ocr=0','--lexicon='+pack,path],{maxBuffer:64*1024*1024}));
    const refs = JSON.parse(readFileSync(path.replace(/\.pdf$/,'.json'))).transactions;
    const nodes = new Map();
    function walk(n) {
      nodes.set(n.id, n);
      n.children?.forEach(walk);
    }
    walk(document.body);
    document.furniture.forEach(walk);
    stats.documents++;
    stats.statements += Number(index.context.genre==='statement');
    stats.references += refs.length;
    const rows = [];
    let tables = 0;
    for (const [j,f] of index.facets.entries()) {
      const node = nodes.get(f.node), record = node.metadata[f.metadata];
      assert.equal(record.key, f.key);
      if (f.parent !== undefined) assert(f.parent < j);
      if (record.binding==='unbound') stats.unbound++;
      if (f.key!=='transactions' || node.kind!=='table') continue;
      tables++;
      const cols = node.metadata.filter(m=>m.kind==='column' && m.tableId===record.tableId &&
        Number.isInteger(m.physicalColumn));
      const header = node.children.find(g=>g.role==='head')?.children[0]?.children ?? [];
      const column = (...labels) => header.findIndex(c=>labels.includes(c.text));
      const posted = column('Txn Date', 'Txn Posted Date');
      const valueDate = column('Value Date'), description = column('Description');
      for (const group of node.children.filter(g=>g.role==='body')) {
        for (const row of group.children) {
          const val = key=>printed(row.children[cols.find(c=>c.key===key)?.physicalColumn]);
          const debit = val('debit'), credit = val('credit');
          const amount = debit ?? credit ?? val('amount');
          const direction = cols.find(c=>c.key==='direction');
          const token = row.children[direction?.physicalColumn]?.text;
          const sign = debit!==null ? -1 : credit!==null ? 1 :
            token && token===direction?.positiveToken ? 1 : token && token===direction?.negativeToken ? -1 : 0;
          const status = row.metadata?.find(m=>m.kind==='transaction_status' && m.key==='failed');
          if (status) {
            assert.equal(amount,null);
            stats.failedPredictions++;
            if (status.netChange==='0.00') stats.verifiedUnchanged++;
          }
          rows.push({amount, balance:val('balance'), sign, status,
            posted:row.children[posted]?.text, valueDate:row.children[valueDate]?.text,
            description:row.children[description]?.text});
        }
      }
    }
    stats.ledgers += tables;
    stats.withLedger += Number(tables>0);
    stats.predictions += rows.length;
    // Strict sequence check. One dropped row can shift the rest of the
    // statement, so keep the unordered audit below for diagnosis.
    function financialMatch(ref, row) {
      const balance = ref.balance ?? ref.available_balance;
      if (!row || balance == null || row.balance !== cents(balance)) return false;
      const amount = ref.debit ?? ref.credit ?? ref.transaction_amount;
      if (ref.failed && (amount == null || cents(amount) === 0)) return !!row.status;
      if (row.status || amount == null || row.amount == null) return false;
      const sign = ref.debit != null || ref.cr_dr === 'DR' ? -1 :
        ref.credit != null || ref.cr_dr === 'CR' ? 1 : 0;
      return sign !== 0 && row.sign === sign && Math.abs(row.amount) === Math.abs(cents(amount));
    }
    let aligned = 0, full = 0;
    refs.forEach((ref, position) => {
      const row = rows[position];
      if (!row) return;
      const money = financialMatch(ref, row);
      const dates = datesMatch(ref, row);
      const printed = compact(row.description), expected = compact(ref.description);
      const description = !!expected && expected === printed;
      // Count visible truncation for diagnosis only. Never grant full credit.
      if (!description && printed?.endsWith('...') && printed.length > 3 &&
          expected?.startsWith(printed.slice(0,-3))) stats.ellipsizedPrefixes++;
      stats.dates += Number(dates);
      stats.descriptions += Number(description);
      aligned += Number(money);
      full += Number(money && dates && description);
    });
    stats.fullRows += full;
    stats.fullSequences += Number(full === refs.length && rows.length === refs.length);
    stats.samePosition += aligned;
    stats.exactSequence += Number(aligned === refs.length && rows.length === refs.length);
    // One-to-one within this document. Missing direction on a mixed column
    // gets no signed credit. Order and description accuracy are separate tasks.
    const remaining = new Map(), failures = new Map(), missingAmounts = new Map();
    const add = (bag,k)=>bag.set(k,(bag.get(k)??0)+1);
    for (const ref of refs) {
      const amountText = ref.debit ?? ref.credit ?? ref.transaction_amount;
      const balanceText = ref.balance ?? ref.available_balance;
      if (ref.failed && (amountText==null || cents(amountText)===0)) {
        stats.failedReferences++;
        if (balanceText!=null) {
          add(failures,cents(balanceText));
          if (amountText==null) add(missingAmounts,cents(balanceText));
        }
      }
      if (amountText==null || balanceText==null) { stats.incompleteRefs++; continue; }
      const amount = cents(amountText);
      const balance = cents(balanceText);
      const key = Math.abs(amount)+'/'+balance;
      const sign = ref.debit!=null || ref.cr_dr==='DR' ? -1 : 1;
      if (!remaining.has(key)) remaining.set(key, []);
      remaining.get(key).push(sign);
    }
    let matched = 0;
    const unsigned = [];
    for (const {amount,balance,sign} of rows) {
      if (amount===null || balance===null) { stats.missingValue++; continue; }
      const bag = remaining.get(Math.abs(amount)+'/'+balance);
      const at = bag?.indexOf(sign) ?? -1;
      if (at<0) { unsigned.push({amount,balance}); continue; }
      stats.signedMatches++;
      bag.splice(at,1);
      matched++;
    }
    for (const {amount,balance} of unsigned) {
      const bag = remaining.get(Math.abs(amount)+'/'+balance);
      if (bag?.length) { bag.pop(); matched++; }
      else {
        stats.differentPair++;
        if (remaining.has(Math.abs(amount)+'/'+(-balance))) stats.oppositeBalanceSign++;
      }
    }
    // Failed rows are scored separately by signed balance. Cap each bag at
    // the remaining zero/null references so no numeric pair gets counted twice.
    for (const [b,count] of failures)
      failures.set(b,Math.min(count,(missingAmounts.get(b)??0)+(remaining.get('0/'+b)?.length??0)));
    let failed = 0;
    for (const {status,balance} of rows) {
      if (!status || !failures.get(balance)) continue;
      failures.set(balance,failures.get(balance)-1);
      failed++;
    }
    stats.failedMatches += failed;
    stats.pairOrFailure += matched+failed;
    stats.completeWithFailures += Number(matched+failed===refs.length && refs.length===rows.length);
    stats.amountAndBalance += matched;
    stats.complete += Number(matched===refs.length && matched===rows.length);
  }
  console.log(layout,stats);
}
