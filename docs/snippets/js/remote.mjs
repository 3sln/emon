import { readFile } from 'node:fs/promises';
import http from 'node:http';
import { Emon } from '@3sln/emon';

// a fake OCR service on the loopback, standing in for the cloud
const service = http.createServer((request, response) => {
  request.resume();
  request.on('end', () => response.end(JSON.stringify({ lines: [[{ text: 'Hello', box: [2, 4, 20, 8], conf: 900 }, { text: 'remote', box: [24, 4, 20, 8], conf: 880 }]] })));
});
await new Promise((resolve) => service.listen(0, '127.0.0.1', resolve));
const url = `http://127.0.0.1:${service.address().port}/ocr`;

// A remote adapter: app code that posts the pixels to a service and reads its words back. emon does no HTTP of its own.
const cloudOcr = {
  name: 'tesseract',
  engine: 1, // answers as the Tesseract role of kin's engine table
  flags: 1 | 2, // async, and remote: the pixels leave the device
  // the transcript records who read the page, so a replay is the same bytes with no network
  producer: { engine: 'cloud-ocr', service: 'cloud-ocr 2.1', observed: 'cloud-ocr 2.1' },
  // `signal` aborts at the timeout (engines.setTimeout) or on engines.cancel(), and so does the fetch
  async read(request, { signal }) {
    const response = await fetch(url, { method: 'POST', body: request.bitmap(), signal });
    if (!response.ok) throw new Error(`remote-status-${response.status}`); // a rejection: the page is unread, never blank
    const { lines } = await response.json();
    const words = lines.flatMap((line, i) => line.map((w) => ({ box: w.box, conf: w.conf, line: i, block: 0, text: w.text })));
    return {
      blocks: [{ box: [0, 0, 48, 36] }],
      lines: lines.map((line) => {
        const [first, last] = [line[0].box, line.at(-1).box];
        return { box: [first[0], first[1], last[0] + last[2] - first[0], first[3]], baseline: [first[0], first[1] + first[3], last[0] + last[2], first[1] + first[3]], block: 0, paragraph: 0, type: 0 };
      }),
      words,
    };
  },
};

const emon = await Emon.load(await readFile(new URL(import.meta.resolve('@3sln/emon/emon.wasm'))));
const engines = emon.engines();
engines.allowRemote(true); // pixels leave the device: the app says so first
engines.setTimeout(10000); // kin's ocr.timeout-ms
await engines.add(cloudOcr);

const page = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAADAAAAAkCAAAAADqLubWAAAAHElEQVR42mP4TyJgGNUwqmFUw6iGUQ2jGoaGBgCg6bmb04n7TwAAAABJRU5ErkJggg==', 'base64');
const model = await emon.convert(new Uint8Array(page), { ocr: 'always', record: true, ports: { ocr: engines.port() } });
if (!model.json().includes('Hello remote')) throw new Error('the service was not read');
const json = model.json();
const transcript = model.transcript();
model.dispose();

// the transcript names the service; a replay needs no adapter and no network
await new Promise((resolve) => service.close(resolve));
const replayed = await emon.convert(new Uint8Array(page), { ocr: 'always', transcript });
if (replayed.json() !== json) throw new Error('the replay differs');
replayed.dispose();
console.log('read by', engines.producer(), 'and replayed with the service down');
await engines.close();
