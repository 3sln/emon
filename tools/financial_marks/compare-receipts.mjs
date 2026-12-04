import { readFile } from 'node:fs/promises';

const FORMAT = 'emon-financial-candidate-report/1';
const fields = ['positive', 'eligible', 'exact', 'wrong', 'unjudged'];
const flags = ['positive', 'eligible', 'exact', 'knownWrongAccepted', 'absentAccepted', 'unjudgedAccepted'];

function index(report) {
  if (report.format !== FORMAT || report.rankOnly || !Array.isArray(report.evaluations)
      || !report.evaluations.length) {
    throw new TypeError('Expected a financial candidate report with actual marks');
  }
  const rows = new Map();
  for (const row of report.evaluations) {
    const key = JSON.stringify([row.variant, row.locale, row.suite, row.id, row.tag]);
    if (!flags.every(field => typeof row.summary?.[field] === 'boolean')) {
      throw new TypeError(`Missing receipt outcomes: ${key}`);
    }
    if (rows.has(key)) throw new Error(`Duplicate receipt test: ${key}`);
    rows.set(key, row);
  }
  return rows;
}

function counts() {
  return Object.fromEntries(fields.map(field => [field, 0]));
}

function add(totals, { summary }) {
  for (const field of ['positive', 'eligible', 'exact']) totals[field] += Number(summary[field]);
  totals.wrong += Number(summary.knownWrongAccepted || summary.absentAccepted);
  totals.unjudged += Number(summary.unjudgedAccepted);
}

function compare(reference, candidate) {
  if (reference.datasetSha256 !== candidate.datasetSha256
      || !/^[a-f0-9]{64}$/u.test(reference.datasetSha256)) {
    throw new Error('Reports must refer to the same frozen receipt suite');
  }
  const baseline = index(reference);
  const tested = index(candidate);
  if (baseline.size !== tested.size) throw new Error('Reports cover a different set of receipt tests');
  const cohorts = new Map();
  for (const [key, before] of baseline.entries()) {
    const after = tested.get(key);
    if (!after || before.query !== after.query || before.summary.positive !== after.summary.positive
        || before.summary.eligible !== after.summary.eligible) {
      throw new Error(`Mismatched receipt test: ${key}`);
    }
    for (const locale of ['all', before.locale]) {
      const cohort = JSON.stringify([before.variant, locale, before.tag]);
      if (!cohorts.has(cohort)) {
        cohorts.set(cohort, { variant: before.variant, locale, tag: before.tag, reference: counts(), candidate: counts() });
      }
      const group = cohorts.get(cohort);
      add(group.reference, before);
      add(group.candidate, after);
    }
  }
  return [...cohorts.values()];
}

const [baseline, tested] = process.argv.slice(2);
if (!baseline || !tested) throw new Error('Usage: compare-receipts.mjs REFERENCE.json CANDIDATE.json');
const reports = await Promise.all([baseline, tested].map(async path => JSON.parse(await readFile(path, 'utf8'))));
console.log(JSON.stringify(compare(...reports), null, 2));
