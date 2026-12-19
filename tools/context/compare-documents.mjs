// Replay the same frozen Models through the main label recognizer and two Kin builds.
// Pass "-" for main to compare two Kin runners without the retired Marks build.
// Line boxes survive in the archive. Word positions within a line are estimates.
import fs from 'node:fs';
import {createHash} from 'node:crypto';
import {execFileSync} from 'node:child_process';
import {resolve} from 'node:path';
import assert from 'node:assert/strict';

const [data, main, other, split = 'dev', candidate = '.cache'] = process.argv.slice(2);
assert(['dev','holdout'].includes(split));
const root = data + '/label-training/diverse-documents-v1';
const read = p => JSON.parse(fs.readFileSync(p));
const docs = read(root+'/frozen/benchmark-'+split+'.json').cases;
const training = new Set(read(root+'/frozen/benchmark-dev.json').cases.map(c=>c.modelSha256));
async function historicalRunner(dir) {
  const {loadEmbedding} = await import(resolve(dir,'release/pkg/financial-marks/embedding.js'));
  const {createFinancialEmbeddingRecognizer} = await import(resolve(dir,'release/pkg/financial-marks/embedding-recognizer.js'));
  const path = dir+'/release/financial-model/';
  const embed = await loadEmbedding(read(path+'manifest.json'),fs.readFileSync(path+'weights.i8'));
  return mark=>createFinancialEmbeddingRecognizer(embed,{mark}).initialize();
}
const historical = main==='-' ? null : await historicalRunner(main);
const queries = read(root+'/configs/queries-extended.json');
const {cutoffs} = read(root+'/configs/shipped-config.json');
const norm = x => x.normalize('NFKC').toLowerCase().replace(/[^\p{L}\p{N}]/gu,'');
const value = x => x.normalize('NFKC').toLowerCase().replace(/[\s\p{Sc}]/gu,'');
const alias = {payable_total:'total','balance:due':'balance_due','balance:previous':'balance_previous','balance:new':'balance_new'};
const tags = {total:['total'],amount_due:['total','balance_due'],issue_date:['document_date'],
  date:['document_date'],due_date:['due_date'],tax:['tax'],subtotal:['subtotal'],payment:['payment'],
  minimum_due:['minimum_due'],net_pay:['net_pay'],opening_balance:['balance_previous'],closing_balance:['balance_new']};
function observations(model) {
  const words = [];
  let line = 0;
  function walk(node) {
    const chars = Array.from(node.text??'');
    for(const [a,b,page,x,y,r,t] of node.lines??[]) {
      const text = chars.slice(a,b).join('');
      const at = i => Math.round(100*(x+(r-x)*i/text.length));
      for(const m of text.matchAll(/\S+/gu)) {
        words.push({id:node.id, data:[page,line,at(m.index),Math.round(100*y),at(m.index+m[0].length),
          Math.round(100*t),node.conf??900,0,0,...Array.from(m[0],c=>c.codePointAt(0))].join(' ')});
      }
      line++;
    }
    node.children?.forEach(walk);
  }
  walk(model.body);
  return words;
}
const seen = new Set();
const inputs = docs.map(c=>{
  const bytes = fs.readFileSync(resolve(data,'label-eval',c.modelFile));
  const digest = createHash('sha256').update(bytes).digest('hex');
  assert.equal(digest,c.modelSha256);
  assert(!seen.has(digest) && (split==='dev'||!training.has(digest)));
  seen.add(digest);
  return observations(JSON.parse(bytes));
});
const input = inputs.map(words=>[words.length,...words.map(w=>w.data)].join('\n')+'\n').join('');
function run(dir) {
  const result = execFileSync(dir+'/runner-bin',[dir+'/all.lex'],{input,encoding:'utf8',maxBuffer:64*1024*1024});
  const results=result.trim().split('\n').map(s=>JSON.parse(s));
  assert.equal(results.length,docs.length);
  return results;
}
const previous = run(other), current = run(candidate);
const stats = {};
for(const [i,c] of docs.entries()){
  const local = queries.localized[c.locale.split('-')[0]]??{};
  const mark = Object.fromEntries(Object.entries(queries.english).map(([tag,q])=>[tag,{
    include:[...new Set([q,local[tag]??[]].flat())].map(text=>({text,minCosine:cutoffs[tag]}))}]));
  const accept = historical?.(mark);
  const predictions = accept && c.candidates.flatMap(x=>accept(x).map(m=>({id:x.nodeId,text:x.text,tag:m.tag})));
  const fields = c.fields.flatMap(f=>f.roles.map(r=>[f,alias[r]??r])).filter(([,r])=>r in mark);
  const baseline=new Map();
  for(const [version,result] of [['main',null],['context',previous[i]],['candidate',current[i]]]){
    if (!result && !accept) continue;
    const picks = result ? [...result.rows.filter(x=>x.selected && x.labelWords[1]>x.labelWords[0]), ...(result.labels??[])].flatMap(x=>{
      let roles = tags[x.role]??[];
      if(x.role==='balance' && /opening|previous/i.test(x.label)) roles=['balance_previous'];
      if(x.role==='balance' && /closing|new/i.test(x.label)) roles=['balance_new'];
      return roles.map(tag=>({id:inputs[i][x.labelWords[0]]?.id,text:x.label,tag,value:x.value}));
    }) : predictions;
    const unique = new Map();
    for (const p of picks) {
      const key = JSON.stringify([p.id,norm(p.text),p.tag]);
      if (!unique.has(key)) unique.set(key,p);
    }
    const matches=(p,f,tag)=>p.tag===tag && f.anchors.some(a=>a.nodeId===p.id && norm(a.label)===norm(p.text));
    for(const group of ['all',c.documentKind]){
      const totals=(stats[group]??={})[version]??={targets:0,printed:0,labels:0,values:0,unmatched:0};
      if(result && totals.wrong===undefined) Object.assign(totals,{wrong:0,gained:0,lost:0});
      totals.targets+=fields.length; totals.printed+=fields.filter(([f])=>typeof f.value==="string").length;
      totals.unmatched+=[...unique.values()].filter(p=>!fields.some(([f,r])=>matches(p,f,r))).length;
      for(const [f,r] of fields){
        const hits=picks.filter(p=>matches(p,f,r));
        totals.labels+=Number(hits.length>0);
        if(result && typeof f.value==="string"){
          const printed=hits.filter(p=>typeof p.value==='string');
          const ok=printed.some(p=>value(p.value)===value(f.value));
          totals.values+=Number(ok);
          totals.wrong+=Number(printed.length>0 && !ok);
          if(version==='context'){
            if(!baseline.has(f)) baseline.set(f,new Set());
            if(ok) baseline.get(f).add(r);
          } else {
            const wasCorrect=baseline.get(f).has(r);
            totals.gained+=Number(ok && !wasCorrect);
            totals.lost+=Number(!ok && wasCorrect);
          }
        }
      }
      if(!result) totals.values=null;
    }
  }
}
console.log(JSON.stringify(stats,null,2));
