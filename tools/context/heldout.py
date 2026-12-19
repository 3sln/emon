"""Source-disjoint model evaluation. No fit or threshold selection on SROIE."""
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

from receipt import choose, recognize, reconcile, reconstruct, train
from tiny import Model, best, clean, edit_scores


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def disjoint(left, right):
    shared = set(left) & set(right)
    if shared:
        raise ValueError(f'Train/evaluation overlap ({len(shared)} keys)')


def document(d):
    return '|'.join(c['text'] for c in d['candidates'])


def financial(root):
    folder = root / 'label-training/diverse-documents-v1'
    sources = json.loads((folder / 'sources.json').read_text())['documents']
    index = {d['id']: d for d in sources}
    cases = []
    for split in ('dev', 'holdout'):
        path = folder / 'frozen' / f'benchmark-{split}.json'
        for d in json.loads(path.read_text())['cases']:
            src = index[d['id']]
            if (src['split'], src['origin']) != (split, d['origin']) or d['split'] != split:
                raise ValueError(d['id'])
            cases.append(d)
    if len(index) != len(sources) or Counter(d['id'] for d in cases) != Counter(index.keys()):
        raise ValueError('Duplicate or missing documents')

    dev = [d for d in cases if d['split'] == 'dev']
    original = [d for d in cases if d['split'] == 'holdout']
    fit = [d for d in dev if d['origin'] == 'synthetic']
    external = [d for d in cases if d['origin'] != 'synthetic']
    for a,b in ((dev, original), (fit, external)):
        for key in (lambda d:d['id'], lambda d:index[d['id']]['sha256'],
                    lambda d:d['modelSha256'], document):
            disjoint(map(key,a), map(key,b))
        print('train/test',len(a),len(b),'shared origins',
              sorted({d['origin'] for d in a} & {d['origin'] for d in b}))
    disjoint([d['origin'] for d in fit], [d['origin'] for d in external])

    def fields(docs):
        return [(f['label'],f['roles'][0]) for d in docs for f in d['fields']]

    rows = fields(fit)
    known = {clean(t) for t,_ in rows}
    roles = {r for _,r in rows}
    genre = Model([(document(d),d['documentKind']) for d in fit],4096)
    lang = Model([(document(d),d['locale'].split('-')[0]) for d in fit],4096)
    models = {'ridge': Model(rows,2048), 'embedding12': Model(rows,2048,12),
              'embeddingFull': Model(rows,2048,32)}
    for origin in sorted({d['origin'] for d in external}) + ['all']:
        docs = [d for d in external if origin in ('all', d['origin'])]
        inputs = list(map(document,docs))
        print(origin,len(docs),'genre',
              sum(best(s)==d['documentKind'] for s,d in zip(genre.scores(inputs),docs)),
              'language',sum(best(s)==d['locale'].split('-')[0]
                             for s,d in zip(lang.scores(inputs),docs)))
        targets = fields(docs)
        labels = [t for t,_ in targets]
        print('fields',len(labels),'unseen surface',sum(clean(t) not in known for t in labels),
              'unseen role',sum(r not in roles for _,r in targets))
        scores = {'edit':[edit_scores(rows,t) for t in labels],
                  **{k:m.scores(labels) for k,m in models.items()}}
        scores['combined'] = [{r:a[r]+.25*b[r] for r in a}
                              for a,b in zip(scores['ridge'],scores['embedding12'])]
        for k,s in scores.items():
            hits = [t for (t,r),p in zip(targets,s) if best(p)==r]
            print(k,len(hits),'unseen correct',sum(clean(t) not in known for t in hits))
    return Model([(document(d),d['documentKind']) for d in dev],4096)


def cents(text):
    # Known corpus convention, fixed before looking at any SROIE predictions.
    m = re.fullmatch(r'(?:rm\s*)?([0-9]+|[0-9]{1,3}(?:,[0-9]{3})+)\.([0-9]{2})',
                     text.strip().casefold())
    return int(m[1].replace(',','') + m[2]) if m else None


def receipts(root,cache,genre):
    cord = root / 'cord-v2'
    images = sorted((root/'sroie2019/test').glob('sroie_*.jpg'))
    if len(images) != 361:
        raise ValueError('Expected 361 SROIE test images')
    hashes = list(map(digest, images))
    by_hash = {}
    for key, image in zip(hashes,images):
        by_hash.setdefault(key,[]).append(image)
    disjoint(hashes,map(digest,cord.glob('*/*.png')))
    disjoint(map(digest,cord.glob('validation/*.png')),map(digest,cord.glob('test/*.png')))
    print('test images',len(images),'unique bytes',len(set(hashes)))
    rows = train(cord)
    models = {'ridge':Model(rows,1024), 'embedding':Model(rows,1024,6)}
    policies = {'exact':1, 'edit':.70, 'ridge':.4, 'embedding':.85}
    totals = {name:Counter() for name in policies}
    predictions = []
    for copies in by_hash.values():
        image = copies[0]
        pages = recognize(cache,'test-'+image.stem)
        pairs = reconstruct(pages,True,cents)
        labels = [p.label for p in pairs]
        edits = [edit_scores(rows,t) for t in labels]
        scores = {'exact':edits, 'edit':edits,
                  **{name:m.scores(labels) for name,m in models.items()}}
        choices = {}
        for name,cut in policies.items():
            groups = choose(pairs,scores[name],cut)
            selected,_ = reconcile(groups)
            choices[name] = (groups.get('total',[None])[0], selected.get('total'))
        # Raw Tesseract words are a transfer diagnostic, not Emon span candidates.
        doc = '|'.join(w.text for w in pages[0] if any(c.isalpha() for c in w.text))
        predictions.append((image,choices,best(genre.scores([doc])[0])))

    # Open annotations only after all predictions have been made.
    skipped = 0
    for image,choices,_ in predictions:
        values = {cents(json.loads(f.with_suffix('.json').read_text())['entities'].get('total') or '')
                  for f in by_hash[digest(image)]}
        value = values.pop() if len(values) == 1 else None
        if value is None:
            skipped += 1
            continue
        for name,(before,after) in choices.items():
            counts = totals[name]
            counts['right' if after and after.value==value else 'wrong' if after else 'none'] += 1
            counts['changes'] += before != after
    print('genre predictions',Counter(p for _,_,p in predictions))
    print('excluded gold',skipped,'numeric total only',totals)


if __name__ == '__main__':
    root,cache = map(Path,sys.argv[1:])
    receipts(root,cache,financial(root))
