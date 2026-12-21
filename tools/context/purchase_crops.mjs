// Offline OCR experiment. Reference rectangles locate AND score
// each item. This deliberately measures recognition apart from detection.
import { execFileSync } from 'node:child_process'
import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'

const [bridge, dir] = process.argv.slice(2)
if (!dir) throw Error('usage: purchase_crops.mjs vision-crops cord-v2/{validation,test}')
const norm = s => s.normalize('NFKC').toUpperCase().replace(/[^\p{L}\p{N}]/gu,'')
const union = boxes => [Math.min(...boxes.map(b=>b[0])), Math.min(...boxes.map(b=>b[1])),
  Math.max(...boxes.map(b=>b[2])), Math.max(...boxes.map(b=>b[3]))]

function items(lines) {
  const groups = new Map()
  for (const {category,group_id,words} of lines) {
    if (!['menu.nm','menu.price'].includes(category)) continue
    if (!groups.has(group_id)) groups.set(group_id, {nm:[], price:[]})
    groups.get(group_id)[category.slice(5)].push(...words.filter(w=>!w.is_key))
  }
  function cell(words) {
    const box = union(words.map(({quad:q}) => union([1,2,3,4].map(i =>
      [q['x'+i], q['y'+i], q['x'+i], q['y'+i]]))))
    return {box, value:norm(words.map(w=>w.text).join(''))}
  }
  return [...groups.values()].map(g=>[cell(g.nm),cell(g.price)]).filter(([a,b]) =>
    a.value && /^\d+$/.test(b.value) && a.box[2]<b.box[0] &&
    Math.max(a.box[1],b.box[1]) < Math.min(a.box[3],b.box[3]))
}

function probe(file, truth) {
  const {width:w,height:h} = truth.meta.image_size
  const rows = items(truth.valid_line)
  if (rows.length<2 || rows.length>8 || w>8192 || h>8192 || w*h>32000000) return
  const jobs = []
  function request([x,y,r,b], pad, scale) {
    const l = Math.max(0,Math.floor(x-pad)), t = Math.max(0,Math.floor(y-pad))
    const width = (Math.min(w,Math.ceil(r+pad))-l)*scale
    const height = (Math.min(h,Math.ceil(b+pad))-t)*scale
    if (width<1 || height<1 || width>8192 || height>8192 || width*height>32000000)
      throw Error('invalid crop')
    if (scale===1 && !pad) {
      jobs.push(Buffer.from(width+' '+height+'\n'),gray)
    } else {
      const pixels = Buffer.alloc(width*height)
      for (let j=0;j<height;j++) {
        const start=(t+Math.floor(j/scale))*w+l
        for (let i=0;i<width;i++) pixels[j*width+i]=gray[start+Math.floor(i/scale)]
      }
      jobs.push(Buffer.from(width+' '+height+'\n'),pixels)
    }
    return line => line.split('\t').filter(Boolean).map(word=>{
      const [cx,cy,text]=word.split(' ')
      return {x:l+cx/scale,y:t+cy/scale,text}
    })
  }
  const boxes = rows.map(row=>union(row.map(c=>c.box)))
  const band = union(boxes)
  const pad = Math.ceil(Math.max(...boxes.map(b=>b[3]-b[1]))/4)
  if (4*(band[2]-band[0]+2*pad)*(band[3]-band[1]+2*pad)>1048576) return
  const stripPad = boxes.map(b=>Math.ceil((b[3]-b[1])/4))
  const stripPixels = boxes.reduce((sum,[l,t,r,b],i)=>
    sum+4*(r-l+2*stripPad[i])*(b-t+2*stripPad[i]),0)
  if (stripPixels>1048576) return
  const gray = execFileSync('magick',[file,'-depth','8','gray:-'],{maxBuffer:32000000})
  if (gray.length!==w*h) throw Error('unexpected raster size')
  const decoders = [request([0,0,w,h],0,1),request(band,pad,2),
    ...boxes.map((b,i)=>request(b,stripPad[i],2)),
    ...rows.flatMap(row=>row.map(({box})=>request(box,(box[3]-box[1])/8,1)))]
  const lines = execFileSync(bridge,['--words'],{input:Buffer.concat(jobs),encoding:'utf8'}).split('\n')
  if (lines.length!==decoders.length+1) throw Error('missing OCR output')
  const answers = decoders.map((decode,i)=>decode(lines[i]))
  return rows.map((row,i) => {
    function scoreText(words, {box:[l,t,r,b]}) {
      const inside = words.filter(({x,y}) => x>=l && x<r && y>=t && y<b)
      return norm(inside.sort((a,b)=>a.x-b.x).map(v=>v.text).join(''))
    }
    const readings = [answers[0],answers[1],answers[i+2]].map(words =>
      row.map(cell=>scoreText(words,cell)))
    const [page,band,strip] = readings
    const cells = row.map((cell,k) => scoreText(answers[2+rows.length+2*i+k],cell))
    // Choose without consulting the expected strings. A disagreement or
    // two empty results cannot replace a primary observation.
    const agreed = page.map((v,k) => band[k] && band[k]===strip[k] ? band[k] : v)
    const fill = page.map((v,k) => v || agreed[k])
    const confirmed = agreed.map((v,k) => v===cells[k] ? v : page[k])
    return [...readings,agreed,fill,cells,confirmed].map(pair => pair.map((v,k) => v===row[k].value))
  })
}

const scans = readdirSync(dir).filter(x=>/^cord_.*\.png$/.test(x)).sort()
const docs = []
for (const scan of scans) {
  const record = JSON.parse(readFileSync(join(dir,scan.replace(/\.png$/,'.json'))))
  const rows = probe(join(dir,scan),JSON.parse(record.ground_truth))
  if (rows) docs.push(rows)
}
const rows = docs.flat()
const pair = answer => answer.every(Boolean)
console.log({scans:scans.length,documents:docs.length,rows:rows.length})
for (const [i,mode] of ['page','band','strip','agreed','fill','cells','confirmed'].entries()) {
  console.log(mode,{names:rows.filter(r=>r[i][0]).length,prices:rows.filter(r=>r[i][1]).length,
    pairs:rows.filter(r=>pair(r[i])).length,gains:rows.filter(r=>!pair(r[0])&&pair(r[i])).length,
    losses:rows.filter(r=>pair(r[0])&&!pair(r[i])).length,
    lostCells:rows.reduce((n,r)=>n+r[0].filter((ok,k)=>ok&&!r[i][k]).length,0),
    complete:docs.filter(d=>d.every(r=>pair(r[i]))).length})
}
