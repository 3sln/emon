// Local-only Chrome replay. Fulfil all requests in memory, including the module.
import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { isDeepStrictEqual } from 'node:util';
import assert from 'node:assert/strict';

const [wasm, pack, cache, runner = '.cache/runner-bin'] = process.argv.slice(2);
const require = createRequire(new URL('../../host/js/package.json', import.meta.url));
const puppeteer = require('puppeteer-core');
const browser = await puppeteer.launch({executablePath: process.env.CHROME, headless: true});
try {
  const page = await browser.newPage();
  await page.setRequestInterception(true);
  page.on('request', req => {
    const path = new URL(req.url()).pathname;
    if (path === '/') return req.respond({contentType:'text/html', body:'<!doctype html>'});
    if (path === '/emon.wasm') return req.respond({contentType:'application/wasm', body:readFileSync(wasm)});
    if (/^\/[\w-]+\.js$/.test(path)) return req.respond({contentType:'text/javascript', body:readFileSync('host/js/src'+path)});
    return req.abort();
  });
  await page.goto('https://local.invalid/');
  const initial = await page.evaluate(async shard => {
    const {Emon} = await import('/index.js');
    const {interpretOcr, resolvePdf, resolveDocument} = await import('/interpret.js');
    const emon = await Emon.load('/emon.wasm');
    window.purchases = read => {
      const result = window.run(read);
      if ('lineItems' in result) throw Error('unexpected document-level items');
      const project = row => ({
        ...Object.fromEntries(row.cells.map(cell => [cell.column, cell])),
        modifiers: row.children?.map(project),
      });
      return result.sections.flatMap(s => s.tables.filter(t => t.annotations.role === 'line_items')
        .flatMap(t => t.rows.map(project)));
    };
    window.resolve = bytes => resolvePdf(emon, Uint8Array.from(bytes), [shard]);
    window.observe = async (bytes, transcript) => {
      const input = Uint8Array.from(bytes);
      const opts = transcript ? {transcript:{'transcript.edn':Uint8Array.from(transcript)}} : {lazy:true};
      return [await emon.recognize(input, opts), await resolveDocument(emon, input, shard, opts)];
    };
    window.run = read => interpretOcr(emon, read, [shard]);
    window.size = () => emon.w.x.memory.buffer.byteLength;
    return window.size();
  }, readFileSync(pack, 'utf8'));
  // Retained JS heap after collection is separate from Wasm capacity.
  const devtools = await page.createCDPSession();
  const retained = async () => {
    await devtools.send('HeapProfiler.collectGarbage');
    return (await devtools.send('Runtime.getHeapUsage')).usedSize;
  };
  const heap = [await retained()];
  const times = [];
  const footprints = [initial];
  for (let round = 0; round < 3; round++) {
    for (const engine of ['vision', 'ppocr']) {
      const reads = Array.from({length:100}, (_,i) => JSON.parse(readFileSync(
        cache+'/'+engine+'/test/cord_'+String(i).padStart(5,'0')+'.json')));
      const input = reads.map(({words,runs}) => [words.length,...words.map(w =>
        [w.page,w.line,...w.box,w.confidence,w.run,Number(runs.some(r=>r.id===w.run && r.pass==='seal-strip')),
          ...Array.from(w.text,c=>c.codePointAt(0))].join(' '))].join('\n')+'\n').join('');
      const expected = execFileSync(runner,[pack],{input,encoding:'utf8',maxBuffer:16*1024*1024}).trim().split('\n');
      for (const [i,read] of reads.entries()) {
        const [actual,ms] = await page.evaluate(r => {
          const start = performance.now();
          const result = window.run(r);
          return [result,performance.now()-start];
        }, read);
        assert.deepEqual(actual,JSON.parse(expected[i]),engine+' '+i);
        times.push(ms);
      }
    }
    footprints.push(await page.evaluate(()=>window.size()));
    heap.push(await retained());
  }
  times.sort((a,b)=>a-b);
  console.log({runs:times.length, footprints, heap, median:times[300], p95:times[569]});
  assert.equal(footprints[3], footprints[2], 'linear memory still growing');
  const nested = await page.evaluate(() => {
    const rows = [
      [[0,'Receipt']], [[0,'1'],[150,'Tea'],[800,'2.00']],
      [[170,'+Hot']], [[170,'+Mint']],
      [[0,'1'],[150,'Soup'],[800,'4.00']], [[300,'1'],[450,'Bread'],[800,'1.00']],
      [[0,'Subtotal'],[800,'7.00']], [[0,'Total'],[800,'7.00']],
    ];
    const words = rows.flatMap((row,line) => row.map(([x,text]) => ({
      text, page:1, run:0, line, box:[x,line*150,x+100,line*150+100], confidence:990,
    })));
    return window.purchases({words});
  });
  assert.equal(nested.length, 2);
  assert.deepEqual(nested[0].modifiers.map(x => x.description.value), ['+Hot','+Mint']);
  assert.equal(nested[0].modifiers[0].line_total, undefined);
  assert.equal(nested[1].modifiers[0].line_total.value, '1.00');
  assert.equal(nested[1].modifiers[0].quantity.sources[0].word, 9);
  // Two competing descriptions of one price cannot establish a receipt.
  const wrapped = await page.evaluate(() => ['Document', 'Receipt'].map(title => {
    const words = [[0,0,title], [0,1,'Green'], [0,2,'Tea'], [900,1,'2.00'], [0,4,'Total'], [900,4,'2.00']]
      .map(([x,line,text]) => ({text, page:1, run:0, line,
        box:[x,line*150,x+100,line*150+100], confidence:990}));
    return window.purchases({words}).map(item => item.description.value);
  }));
  assert.deepEqual(wrapped, [[], ['Green Tea']]);
  const stress = await page.evaluate(() => {
    function receipt(n) {
      const words = [];
      function row(line, fields) {
        for (const [x, text] of fields) {
          words.push({page:1, run:0, line, confidence:990, text,
            box:[x, line*150, x+100, line*150+100]});
        }
      }
      row(0, [[0,'Receipt']]);
      for (let i=1; i<=n; i++) row(i, [[0,'1'], [150,'Tea'], [800,'2.00']]);
      row(n+1, [[0,'Subtotal'], [800,n*2+'.00']]);
      row(n+2, [[0,'Total'], [800,n*2+'.00']]);
      return {words};
    }
    const sizes = [];
    for (const n of [128, 512, 2048, 2048, 2048]) {
      const read = receipt(n);
      const start = performance.now();
      const count = window.purchases(read).length;
      sizes.push({n, count, ms:performance.now()-start, bytes:window.size()});
    }
    return sizes;
  });
  console.log(stress, {retainedAfterStress:await retained()});
  for (const {n, count} of stress) assert.equal(count, n);
  assert.equal(stress.at(-1).bytes, stress.at(-2).bytes);
  const fixtures = ['receipt-europe', 'bank-statement', 'receipt-long', 'deflist-payment',
    'invoice', 'table-multipage-thead'].map(name => 'test/corpus/synth/pdf/'+name+'.pdf');
  for (const name of ['columns-two', 'furn-title-pagenum', 'h-plain']) {
    const path = 'test/corpus/synth/scan/'+name+'.pdf';
    const dir = 'test/ocr/scan/'+name;
    const expected = ['reading', 'resolved'].map(mode => JSON.parse(execFileSync(
      '.cache/emon-rs/target/release/emon-rs', ['--out='+mode, '--lexicon='+pack, '--replay='+dir, path],
      {maxBuffer:16*1024*1024})));
    const actual = await page.evaluate((bytes, tr) => window.observe(bytes, tr),
      Array.from(readFileSync(path)), Array.from(readFileSync(dir+'/transcript.edn')));
    assert(isDeepStrictEqual(actual, expected), 'scan '+name);
    console.log('scan '+name, {bytes:await page.evaluate(() => window.size())});
  }
  for (const path of [...fixtures, ...process.argv.slice(6)]) {
    const name = path.split('/').at(-1);
    const expected = JSON.parse(execFileSync('.cache/emon-rs/target/release/emon-rs',
      ['--out=resolved', '--lexicon='+pack, path], {maxBuffer:16*1024*1024}));
    const actual = await page.evaluate(bytes => window.resolve(bytes), Array.from(readFileSync(path)));
    assert(isDeepStrictEqual(actual, expected), name);
    const [raw, resolved] = await page.evaluate(bytes => window.observe(bytes), Array.from(readFileSync(path)));
    const reading = JSON.parse(execFileSync('.cache/emon-rs/target/release/emon-rs',
      ['--out=reading', path], {maxBuffer:16*1024*1024}));
    assert(isDeepStrictEqual(raw, reading), 'reading '+name);
    assert(isDeepStrictEqual(resolved, expected), 'resolution '+name);
    console.log(name, {bytes:await page.evaluate(() => window.size())});
  }
} finally {
  await browser.close();
}
