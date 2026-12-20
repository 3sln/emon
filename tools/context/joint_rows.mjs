// Local experiment only. Never edit or export the source reading as a repaired document.
// Input JSON lines name an image and its matching single-page Vision reading.
import { execFileSync } from 'node:child_process'
import { resolve } from 'node:path'
import { mkdirSync, readFileSync, appendFileSync } from 'node:fs'
import { createInterface } from 'node:readline'

const [bridge, runner, lexicon] = process.argv.slice(2)
if (!lexicon) throw Error('usage: joint_rows.mjs vision-crops receipt-runner pack.lex < manifest.jsonl')
const labels = new Map()
for (const entry of readFileSync(lexicon, 'utf8').split('\n')) {
  const [tag, text] = entry.split('\t')
  if (!text) continue
  const key = text.trim().toLowerCase()
  const role = tag.slice(0, 2)
  labels.set(key, labels.has(key) && labels.get(key) !== role ? null : role)
}

function plan(words) {
  const tokens = words.map((x,id) => ({...x,id})).filter(x => x.run === 0 && x.page === 1).map(x => {
    const [l, t, r, b] = x.box.map(v => Math.floor(v / 24))
    return { id:x.id, text: x.text, l, t, r, b, h: b-t, mid: (t+b)/2 }
  })
  if (tokens.length > 4096) return
  const heights = tokens.filter(x => x.text.length >= 3 && x.h > 0).map(x => x.h).sort((a,b) => a-b)
  const unit = heights[Math.floor(heights.length/3)]
  if (heights.length < 5 || unit < 6 || unit > 256) return
  const edge = Math.max(...tokens.map(x => x.r))
  const tall = tokens.filter(x => x.h >= 1.45*unit && x.h <= 3*unit)
  const numeric = tall.filter(x => x.r > .65*edge && /^[\d.,:]{3,11}$/.test(x.text))
  if (numeric.length > 64) return
  // Combine horizontally fragmented digits on the same tall baseline.
  const bands = []
  for (const x of numeric.sort((a,b) => a.l-b.l || a.mid-b.mid)) {
    const prev = bands.find(y => Math.abs(x.mid-y.mid) < unit/2 && x.l <= y.r+unit)
    if (prev) {
      prev.r = Math.max(prev.r, x.r)
      prev.text += x.text
    } else bands.push({...x})
  }
  const candidates = []
  for (const price of bands) {
    if (!/[.,:]/.test(price.text)) continue
    const below = bands.filter(x => x.mid > price.mid+price.h && x.mid < price.mid+3*price.h &&
      Math.abs(x.r-price.r) < 1.5*unit && /[.,:]/.test(x.text))
    if (below.length !== 1) continue
    const summary = below[0]
    const names = tall.filter(x => x.r < price.l-2*unit && Math.abs(x.mid-price.mid) < unit &&
      /\p{L}/u.test(x.text)).sort((a,b) => a.l-b.l)
    if (!names.length) continue
    const sub = tokens.filter(x => x.r < summary.l && Math.abs(x.mid-summary.mid) < summary.h &&
      labels.get(x.text.toLowerCase()) === '02')
    if (sub.length !== 1) continue
    const codes = tokens.filter(x => x.r <= names[0].l+unit/3 && Math.abs(x.mid-price.mid) < 1.25*unit &&
      /^\d{6,16}$/.test(x.text)).sort((a,b) => a.t-b.t)
    if (codes.length) {
      codes[0] = {...codes[0]}
      for (const x of tokens) {
        if (/^\d{1,3}$/.test(x.text) && x.l >= codes[0].r-unit/3 && x.l <= codes[0].r+unit/3 &&
            x.r < names[0].l && Math.abs(x.mid-price.mid) < unit) codes[0].r = Math.max(codes[0].r,x.r)
      }
    }
    candidates.push({price, summary, names, code: codes[0], subtotal: sub[0]})
  }
  if (candidates.length === 1) return candidates[0]
}

function crops({price, summary, names, code, subtotal}) {
  const result = []
  function pair(left, right, mid, height, pad) {
    for (const side of [-1, 1]) {
      const y = Math.round(mid+side*height/4)
      const half = Math.round(height/4)+pad
      result.push([Math.round(left), y-half, Math.round(right), y+half])
    }
  }
  // A code may occupy the first row or span both. Interpolate the baseline
  // towards the numeric column to allow a slight camera angle.
  const u = price.h/2
  const left = code ? code.r+Math.floor(u/4) : names[0].l-u/3
  const mid = code ? code.t+(code.h > 1.5*u ? code.h/2 : code.h) : names[0].mid
  pair(left, Math.min(price.l-u, Math.max(...names.map(x => x.r))+u),
       mid+(price.mid-mid)/3, price.h, Math.round(u/24))
  for (const x of [price, summary]) {
    pair(x.l-.4*x.h, x.r+.4*x.h, x.mid, x.h, x === price ? 0 : Math.round(x.h/24))
  }
  // Test the shorter label directly under the subtotal. Never supply its text.
  const {l, b, r, h} = subtotal
  const top = b-Math.floor(h/5)
  const inset = Math.round(h/14)
  result.push([l-Math.round(h*.3), top+inset, l+Math.round((r-l)*5/6), top+h-inset])
  return result
}

function read(image, boxes, align = true) {
  const [width, height] = execFileSync('magick', ['identify', '-format', '%w %h', image],
    {encoding:'utf8'}).split(' ').map(Number)
  if (width*height > 32000000 || boxes.some(([l,t,r,b]) =>
    l < 0 || t < 0 || r > width || b > height || r-l < 10 || r-l > 4096 || b-t < 4 || b-t > 512)) return
  const pixels = boxes.reduce((n,[l,t,r,b]) => n+(r-l)*(b-t),0)
  if (pixels > 350000) return
  const gray = execFileSync('magick', [image, '-depth','8','gray:-'], {maxBuffer:32000000})
  if (gray.length !== width*height) throw Error('expected one gray frame')
  // Ignore sparse pen strokes above the first description. Shift both crops together.
  if (align) alignNames(gray,width,height,boxes)
  const chunks = []
  for (const [l,t,r,b] of boxes) {
    chunks.push(Buffer.from((r-l)+' '+(b-t)+'\n'))
    for (let y=t;y<b;y++) chunks.push(gray.subarray(y*width+l,y*width+r))
  }
  const text = execFileSync(bridge, [], {input:Buffer.concat(chunks), encoding:'utf8'}).split('\n')
  if (text.length !== boxes.length+1) throw Error('incomplete crop output')
  return text.slice(0,-1)
}

function alignNames(gray,width,height,boxes) {
  const [l,t,r,b] = boxes[0]
  const pad = Math.floor((b-t)/6)
  for (let y=t; y<t+2*pad; y++) {
    let ink = 0
    for (let x=l;x<r;x++) if (gray[y*width+x]<130) ink++
    if (ink < (r-l)/12) continue
    const shift = y-t-pad
    if (t+shift>=0 && boxes[1][3]+shift<=height) {
      for (const rect of boxes.slice(0,2)) {
        rect[1]+=shift
        rect[3]+=shift
      }
    }
    break
  }

}

function amount(text) {
  const match = /^(\d{1,7})[.,](\d{2})[a-z]?$/i.exec(text)
  return match ? Number(match[1])*100 + Number(match[2]) : -1
}

function replay(candidate, boxes, text) {
  const [a,b,s,g] = text.slice(2,6).map(amount)
  if (a <= 0 || b <= 0 || a+b !== s || s !== g || labels.get(text[6].toLowerCase()) !== '01' ||
      !text.slice(0,2).every(x => /\p{L}{2}/u.test(x))) return
  // Replay a separate four-row section. These are crop extents, not word
  // boxes. The runner uses a local line index and no measured confidence.
  const sub = candidate.subtotal
  const values = [...text,sub.text]
  const rects = [...boxes,[sub.l,sub.t,sub.r,sub.b]]
  const input = [0,2,1,3,7,4,6,5].map((id,i) => {
    const value = id >= 2 && id <= 5 ? values[id].replace(/[a-z]$/i,'') : values[id]
    return [1,Math.floor(i/2),...rects[id].map(v => 24*v),0,0,0,
      ...Array.from(value,c => c.codePointAt(0))].join(' ')
  })
  const result = JSON.parse(execFileSync(runner,[lexicon],{input:'8\n'+input.join('\n')+'\n'}))
  const items = result.sections.flatMap(s => s.tables.filter(t => t.annotations.role === 'line_items')
    .flatMap(t => t.rows.map(r => Object.fromEntries(r.cells.map(c => [c.column,c.value])))))
  const fields = result.rows.map(r => [r.role,r.value])
  return {items,fields}
}

// Write only explicitly requested, trusted local test cases. The probe checks
// the full reading again before using any of these source IDs.
const directory = process.env.JOINT_DIR
if (directory) mkdirSync(directory,{mode:0o700})
let scans = 0, planned = 0, requests = 0, balanced = 0
for await (const line of createInterface({input:process.stdin})) {
  const {image,reading} = JSON.parse(line)
  const {words} = JSON.parse(readFileSync(reading))
  const index = scans++
  if (words.some(w => w.page !== 1)) continue
  const candidate = plan(words)
  if (!candidate) continue
  planned++
  const boxes = crops(candidate)
  const text = read(image, boxes)
  if (!text) continue
  requests += text.length
  // A number missing its separator is ambiguous. Reread it with more
  // margin once instead of synthesizing a decimal from the basket sum.
  const misses = [2,3,4,5].filter(i => amount(text[i]) < 0)
  let retry
  if (misses.length === 1 && /^\d{3,9}[a-z]?$/i.test(text[misses[0]])) {
    const i = misses[0]
    const [l,t,r,b] = boxes[i]
    const pad = Math.max(1,Math.round((b-t)/12))
    const region = [l,t-pad,r,b+pad]
    const second = read(image,[region],false)
    if (second) {
      requests++
      retry = {index:i, original:text[i], box:boxes[i]}
      text[i] = second[0]
      boxes[i] = region
    }
  }
  const result = replay(candidate,boxes,text)
  if (!result) continue
  balanced++
  if (directory && result.items.length === 2 && result.fields.some(([k]) => k === 'total') &&
      result.fields.some(([k]) => k === 'subtotal')) {
    const rows = [0,2,1,3,4,6,5].map(i => [...boxes[i].map(x => x*24),text[i]].join(' '))
    const fields = [resolve(image),resolve(reading),candidate.subtotal.id,...rows,index]
    if (fields.some(x => /[\r\n]/.test(x))) throw Error('invalid case record')
    appendFileSync(resolve(directory,'cases'),fields.join('\n')+'\n',{mode:0o600})
  }
  if (process.env.SHOW_LOCAL === '1') console.log(JSON.stringify({index,boxes,text,retry,...result}))
}
console.log(JSON.stringify({scans,planned,requests,balanced}))
