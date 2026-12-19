"""Cost and accuracy of a normalized label lookup versus the frozen ridge policy."""
from collections import Counter, defaultdict
import gzip
import json
from pathlib import Path
import sys

from heldout import disjoint
from tiny import Model, best, clean, edit_scores


def compare(train, test):
    disjoint([d['id'] for d in train], [d['id'] for d in test])

    def fields(docs):
        return [(f['label'], f['roles'][0]) for d in docs for f in d['fields']]

    rows = fields(train)
    targets = fields(test)
    counts = defaultdict(Counter)
    for label, role in rows:
        counts[clean(label)][role] += 1
    table = {key: c.most_common(1)[0][0] for key,c in counts.items()}
    data = json.dumps(table,ensure_ascii=False,separators=(',',':')).encode()
    model = Model(rows,2048)
    print('training fields, keys, ambiguous keys',len(rows),len(table),
          sum(len(c)>1 for c in counts.values()))
    for name,payload in [('map',data),('ridge',model.data)]:
        print(name,len(payload),'gzip',len(gzip.compress(payload,mtime=0)))
    labels = [t for t,_ in targets]
    scores = model.scores(labels)
    result = defaultdict(Counter)
    unique = defaultdict(dict)
    examples = defaultdict(list)
    for (text,role),score in zip(targets,scores):
        key = clean(text)
        direct = table.get(key)
        edit = best(edit_scores(table.items(),text))
        ridge = best(score)
        group = 'seen' if direct is not None else 'unseen'
        bucket = result[group]
        unique[group][(key,role)] = ridge == role
        bucket['cases'] += 1
        bucket['role missing'] += role not in score
        bucket['lookup correct'] += direct == role
        bucket['lookup abstain'] += direct is None
        bucket['ridge correct'] += ridge == role
        bucket['edit correct'] += edit == role
        bucket['both correct'] += ridge == edit == role
        bucket['lookup + ridge'] += (direct or ridge) == role
        bucket['lookup + edit'] += (direct or edit) == role
        if group == 'unseen':
            examples[(ridge==role,edit==role)].append((text,role,ridge,edit))
    print(dict(result))
    print("unique key/role correct and total",[(k,sum(v.values()),len(v)) for k,v in unique.items()])
    for group,items in examples.items():
        print(group,len(items),list(dict.fromkeys(items))[:6])


if __name__ == '__main__':
    folder = Path(sys.argv[1])/'label-training/diverse-documents-v1/frozen'
    dev,holdout = [json.loads((folder/f'benchmark-{part}.json').read_text())['cases']
                   for part in ('dev','holdout')]
    print('Original split')
    compare(dev,holdout)
    print('Disjoint sources')
    compare([d for d in dev if d['origin']=='synthetic'],
            [d for d in dev+holdout if d['origin']!='synthetic'])
