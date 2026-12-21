// Check binding and provenance against the supplied crop observations.
// These checks do not substitute for independent transcription accuracy.
import {readFileSync} from 'node:fs'
import {join} from 'node:path'
import assert from 'node:assert/strict'

const root = process.env.JOINT_DIR
const read = name => readFileSync(join(root, name), 'utf8')
const cases = read('cases').trimEnd().split('\n')
assert(cases.length > 0 && cases.length % 11 === 0)
let originals = 0, alternatives = 0
for (let i = 0; i < cases.length; i += 11) {
  const {words} = JSON.parse(readFileSync(cases[i+1]))
  const id = Number(cases[i+10])
  const {document,index} = JSON.parse(read(id+'.json'))
  const html = read(id+'.html')
  const {sourceIds, originalCount, observations} = index.priceRows
  assert.equal(originalCount, words.length)
  const displaced = observations.filter(o => o.kind === 'alternative')
  const crops = observations.filter(o => o.kind === 'crop')
  assert.equal(crops.length,7)
  originals += originalCount
  alternatives += displaced.length
  // Each source occurs exactly once in the projection or as displaced evidence.
  const ids = sourceIds.concat(displaced.map(o => o.id)).sort((a,b) => a-b)
  assert.equal(ids.length, words.length+7)
  assert(ids.every((v,j) => v === j))
  for (const o of displaced) {
    const source = words[o.id]
    assert(['text','run','line','confidence','page'].every(key => o[key] === source[key]))
    assert.deepEqual(o.box,source.box)
  }
  for (const [j,crop] of crops.entries()) {
    assert.equal(crop.id, originalCount+j)
    assert([...crop.box,crop.text].join(' ') === cases[i+3+j])
  }
  for (const source of index.sources) {
    const word = sourceIds[source.word]
    const raw = word < originalCount ? words[word] : crops[word-originalCount]
    assert.equal(source.run,raw.run)
    assert.deepEqual(source.box,raw.box)
  }
  // Layout groups prices with primary labels. Source links still name
  // the auxiliary run in the semantic rows and table cells.
  const cells = index.context.sections.flatMap(section =>
    section.tables.flatMap(table => table.rows.flatMap(row => row.cells)))
  const referenced = new Set()
  for (const record of [...index.context.rows, ...cells]) {
    const j = sourceIds[record.valueWord] - originalCount
    if (j < 0) continue
    const source = record.sources.find(s => s.word === record.valueWord)
    assert.equal(source.run, crops[j].run)
    if (record.role) assert.equal(record.run, source.run)
    referenced.add(j)
  }
  assert.equal(referenced.size, 6)
  const bound = new Set()
  function visit(node) {
    for (const m of node.metadata || []) {
      if (!['cell','field'].includes(m.kind)) continue
      const j = sourceIds[m.valueWord] - originalCount
      if (j < 0 || j === 5) continue
      assert.equal(m.key,['description','line_total','description','line_total','subtotal',null,'total'][j])
      const value = [1,3].includes(j) ? crops[j].text.replace(/[a-z]$/i,'') : crops[j].text
      assert(m.value === value && node.text?.includes(value))
      assert(index.sources.some(s => s.word === m.valueWord))
      if (j < 4) assert.equal(m.row, Math.floor(j/2))
      bound.add(j)
    }
    for (const child of node.children || []) visit(child)
  }
  visit(document.body)
  assert.equal(bound.size,6)
  for (const key of ['line_items','subtotal','total']) assert(index.facets.some(f => f.key === key))
  for (const j of [0,2]) {
    const pair = crops[j].text+' '+crops[j+1].text.replace(/[a-z]$/i,'')
    const escaped = pair.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;')
    assert(html.split(escaped).length === 2)
  }
}
console.log({documents:cases.length/11, originals, alternatives})
