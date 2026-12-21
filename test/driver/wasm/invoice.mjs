// Issue 59. Exercise standard conversion without OCR or the interpretation pack.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { Emon } from '../../../host/js/src/index.js';

const emon = await Emon.load(await readFile(process.argv[2]));
for (const [file, due] of [['valid', '1 230,00 €'], ['BR-CO-15', '1 231,00 €']]) {
  const model = await emon.convert(await readFile(new URL('../../table/lintvoice/' + file + '.pdf', import.meta.url)), { ocr: 0 });
  try {
    const tables = [];
    function visit(node) {
      if (node.kind === 'table') {
        tables.push(node.children.flatMap(group => group.children ?? [])
          .filter(row => row.kind === 'row').map(row => row.children.map(cell => cell.text)));
      } else node.children?.forEach(visit);
    }
    visit(JSON.parse(model.json()).body);
    const items = tables.find(rows => rows[0]?.includes('Désignation'));
    assert.deepEqual(items, [
      ['Désignation', 'Qté', 'Prix unit. HT', 'TVA', 'Montant HT'],
      ['Atelier de formation', '2', '450,00 €', '20 %', '900,00 €'],
      ['Support de cours', '10', '12,50 €', '20 %', '125,00 €'],
    ]);
    assert.deepEqual(tables.find(rows => rows[0]?.includes('Taux')), [
      ['Taux', 'Base HT', 'TVA'], ['20 %', '1 025,00 €', '205,00 €'],
    ]);
    assert.deepEqual(tables.find(rows => rows[0]?.includes('Total des lignes HT')), [
      ['Total des lignes HT', '1 025,00 €'], ['Total HT', '1 025,00 €'],
      ['TVA', '205,00 €'], ['Total TTC', due], ['Net à payer', due],
    ]);
    const html = model.html();
    const itemTable = html.match(/<table\b[^>]*>[\s\S]*?<\/table>/g)?.find(t => t.includes('Désignation'));
    assert.ok(itemTable);
    assert.doesNotMatch(itemTable, /TVA PAR TAUX|Total des lignes HT/);
    assert.match(html, /<caption\b[^>]*>TVA PAR TAUX<\/caption>/);
    assert.doesNotMatch(html, />1<\/td>\s*<td[^>]*>025,00 €/);
  } finally {
    model.dispose();
  }
}
