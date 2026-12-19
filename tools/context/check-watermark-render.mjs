// Offline pixel regression using the pinned PDFium Wasm and a real browser.
// Run from the repository root with CHROME set to a Chromium executable.
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import assert from 'node:assert/strict';

const [wasm, lib, sdk = 'host/js/src'] = process.argv.slice(2);
const require = createRequire(new URL('../../host/js/package.json', import.meta.url));
const browser = await require('puppeteer-core').launch({executablePath:process.env.CHROME, headless:true});
try {
  const page = await browser.newPage();
  await page.setRequestInterception(true);
  page.on('request', req => {
    const path = new URL(req.url()).pathname;
    if (path === '/') return req.respond({contentType:'text/html', body:'<!doctype html>'});
    const file = path === '/emon.wasm' ? wasm :
      path === '/pdfium.mjs' || path === '/pdfium.wasm' ? lib+path :
      /^\/[\w-]+\.js$/.test(path) ? sdk+path : null;
    if (!file) return req.abort();
    return req.respond({contentType:path.endsWith('.wasm') ? 'application/wasm' : 'text/javascript', body:readFileSync(file)});
  });
  await page.goto('https://local.invalid/');
  const results = await page.evaluate(async raw => {
    const {Emon} = await import('/index.js');
    const {pdfiumRenderer} = await import('/pdfium.js');
    const emon = await Emon.load('/emon.wasm');
    const pdfium = pdfiumRenderer({module:()=>import('/pdfium.mjs'), wasm:'/pdfium.wasm'});
    const text = String.fromCharCode(...raw);
    const begin = text.indexOf('/OC /Layer BDC'), end = text.indexOf('EMC', begin)+3;
    if (begin < 0 || end <= begin) throw Error('missing test layer');
    const results = {};
    // The fixture also references a Form XObject with the same group.
    for (const mode of ['clean','front','form','ordinary']) {
      const bytes = Uint8Array.from(raw);
      if (mode === 'clean' || mode === 'form') bytes.fill(32, begin, end);
      if (mode === 'form') bytes.set(new TextEncoder().encode('/Fm Do'), begin);
      if (mode === 'ordinary') bytes.set(new TextEncoder().encode('Inventory'), text.indexOf('Watermark'));
      const digest = async b => Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',b))).join('.');
      const before = await digest(bytes);
      const pixels = {};
      const render = {...pdfium, async open(...args) {
        const doc = await pdfium.open(...args);
        return {...doc, async render(req, sink) {
          const result = await doc.render(req,sink);
          pixels[req.layer] = await digest(result.rgb);
          return result;
        }};
      }};
      const ocr = async req => { pixels['ocr'+req.id] = await digest(req.bitmap()); return null; };
      const model = await emon.convert(bytes,{ocr:4, lazy:mode==='form', ports:{render,ocr}});
      model.free?.();
      if (await digest(bytes) !== before) throw Error('source was modified');
      results[mode]=pixels;
    }
    await pdfium.terminate();
    return results;
  }, [...readFileSync('test/render/watermark.pdf')]);
  assert(results.clean[0] && results.clean[1] && Object.keys(results.clean).some(k=>k.startsWith('ocr')));
  assert.deepEqual(results.front,results.clean);
  assert.deepEqual(results.form,results.clean);
  assert(results.ordinary[0] && results.ordinary[0] !== results.clean[0]);
  console.log('Watermark render checks passed', Object.keys(results.clean));
  // Dedicated workers can satisfy PDFium's synchronous file callbacks. Leave
  // 32 MiB unreferenced before xref so a whole-file render is easy to detect.
  const ranges = await page.evaluate(async raw => {
    const gap = 32 * 1024 * 1024;
    const data = Uint8Array.from(raw);
    const text = String.fromCharCode(...data);
    const at = text.indexOf('xref');
    const tail = text.slice(at).replace(/startxref\s+\d+/, 'startxref\n'+(at+gap));
    const blank = new Blob([new Uint8Array(1024 * 1024).fill(32)]);
    const file = new File([data.slice(0,at), ...Array(32).fill(blank), tail], 'sparse.pdf');
    const urls = [];
    const script = source => {
      const url = URL.createObjectURL(new Blob([source], {type:'text/javascript'}));
      urls.push(url);
      return url;
    };
    const modules = await Promise.all(['/sources.js','/pdfium.js','/pdfium.mjs'].map(async url =>
      script(await (await fetch(url)).text())));
    const wasm = await (await fetch('/pdfium.wasm')).arrayBuffer();
    const worker = new Worker(script(`
      import {blobSource} from '${modules[0]}';
      import {pdfiumRenderer} from '${modules[1]}';
      import factory from '${modules[2]}';
      onmessage = async ({data:{file,wasm}}) => {
        try {
          const source = blobSource(file);
          let total = 0, largest = 0;
          const renderer = pdfiumRenderer({module:factory, wasm});
          const doc = await renderer.open({
            size:file.size,
            read(){throw Error('unexpected whole-file fallback')},
            readSync(pos, length){
              total += length;
              largest = Math.max(largest, length);
              return source.readSync(pos, length);
            }
          });
          const result = await doc.render({page:0,dpi:72,layer:0});
          doc.close();
          await renderer.terminate();
          if (!result.rgb) throw Error(result.reason);
          const digest = Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', result.rgb))).join('.');
          postMessage({total, largest, size:file.size, digest});
        } catch(e) { postMessage({error:String(e)}) }
      };
    `), {type:'module'});
    try {
      const stats = await new Promise((resolve,reject) => {
        worker.onerror = e => reject(Error(e.message));
        worker.onmessage = e => resolve(e.data);
        worker.postMessage({file,wasm},[wasm]);
      });
      if (stats.error) throw Error(stats.error);
      const {pdfiumRenderer} = await import('/pdfium.js');
      const renderer = pdfiumRenderer({module:()=>import('/pdfium.mjs'), wasm:'/pdfium.wasm'});
      const doc = await renderer.open({size:data.length, read:async (p,n)=>data.slice(p,p+n)});
      const ref = await doc.render({page:0,dpi:72,layer:0});
      doc.close();
      const {Emon} = await import('/index.js');
      const emon = await Emon.load('/emon.wasm');
      let parser = 0, raster = 0;
      const input = {
        size: file.size,
        async read(p,n) {
          parser += n;
          return file.slice(p,p+n).arrayBuffer();
        },
        readSync(p,n) {
          raster += n;
          const bytes = new Uint8Array(n).fill(32);
          if (p < at) bytes.set(data.subarray(p,Math.min(at,p+n)));
          if (p+n > at+gap) {
            const start = Math.max(p,at+gap);
            bytes.set(new TextEncoder().encode(tail.slice(start-at-gap,p+n-at-gap)), start-p);
          }
          return bytes;
        },
      };
      const options = {ocr:4, ports:{render:renderer, ocr:async()=>null}};
      const observed = await emon.recognize(input, options);
      if (!observed.words.length || !raster || parser + raster >= file.size / 10)
        throw Error('unexpected sparse reads '+JSON.stringify({parser,raster}));
      const successful = {total:stats.total, largest:stats.largest, size:stats.size, parser, raster};
      let changed = false;
      try {
        await emon.recognize({...input, readSync:()=>new Uint8Array()}, options);
      } catch(e) { changed = e.code === 'source-changed' }
      if (!changed) throw Error('short synchronous read was not reported');
      await renderer.terminate();
      if (Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',ref.rgb))).join('.') !== stats.digest)
        throw Error('worker pixels differ from async source');
      return successful;
    } finally {
      worker.terminate();
      urls.forEach(url => URL.revokeObjectURL(url));
    }
  }, [...readFileSync('test/render/watermark.pdf')]);
  assert(ranges.largest > 0 && ranges.largest <= 65536 && ranges.total < ranges.size / 10);
  console.log('Worker PDFium range reads', ranges);
} finally {
  await browser.close();
}
