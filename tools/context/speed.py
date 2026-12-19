"""Export local benchmark inputs. Never commit the generated candidate files."""
from collections import Counter
import json
from pathlib import Path
import random
import sys

from packs import inventory, select, compile_pack
from vector_table import data, entries, extra, hints, clean


def export(root, out):
    out.mkdir(exist_ok=True, parents=True)
    fit, test = data(root)
    folder = root/'label-training/diverse-documents-v1/frozen'
    all_docs = [d for part in ('dev','holdout')
                for d in json.loads((folder/f'benchmark-{part}.json').read_text())['cases']]
    pred = list(zip(*hints(fit,all_docs)))
    with (out/'spans.tsv').open('w') as f:
        for i,(d,(genre,locale)) in enumerate(zip(all_docs,pred)):
            for c in d['candidates']:
                raw = c['text'].replace('\n',' ').replace('\t',' ')
                print(i,genre,locale,raw,clean(raw),sep='\t',file=f)

    selection = inventory(root)
    for name, packs, languages in [
        ('receipts-en',['receipts'],['en']),
        ('receipts',['receipts'],[]),
        ('statements',['statements'],[]),
        ('invoices',['invoices'],[]),
        ('finance',['finance'],[]),
    ]:
        senses = compile_pack(select(selection,packs,languages),out/f'{name}.bin')
        with (out/f'{name}.tsv').open('w') as f:
            for sense in sorted(senses):
                print(*sense,sep='\t',file=f)
    print(len(all_docs),'documents',sum(len(d['candidates']) for d in all_docs),'spans',
          max(len(d['candidates']) for d in all_docs),'largest')
    rows = entries(fit)+extra(root)
    entries0 = rows.copy()
    keys = sorted({t for t,_,_,_ in rows})
    rng = random.Random(1701)
    by_key = set(keys)
    # More phrases with shared prefixes, same alphabet and role inventory.
    for size in (len(keys),10000):
        while len(by_key)<size:
            a,r,g,l = rng.choice(entries0)
            b = rng.choice(keys)
            if len(a+b)<=32 and a+b not in by_key:
                by_key.add(a+b)
                rows.append((a+b,r,g,l))
        with (out/f'{size}.tsv').open('w') as f:
            for t,r,g,l in sorted(Counter(rows)):
                print(t,r,g,l,sep='\t',file=f)


if __name__=='__main__':
    export(*map(Path,sys.argv[1:]))
