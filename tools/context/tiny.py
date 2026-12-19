"""Small-model experiment. Training and evaluation only, no SDK dependencies."""
from collections import Counter
from functools import lru_cache
import json
from pathlib import Path
import sys
import unicodedata
import zlib

import numpy as np


def clean(text):
    return ''.join(c for c in unicodedata.normalize('NFKC', text).casefold() if c.isalnum())


@lru_cache(maxsize=100000)
def distance(a, b):
    row = list(range(len(b)+1))
    for i, x in enumerate(a):
        nxt = [i+1]
        for j, y in enumerate(b):
            nxt.append(min(row[j+1]+1, nxt[j]+1, row[j]+(x != y)))
        row = nxt
    return row[-1]


def features(texts, width):
    x = np.zeros((len(texts), width))
    for i, text in enumerate(texts):
        for field in text.split('|'):
            token = '^' + clean(field) + '$'
            for n in (2, 3, 4):
                for j in range(len(token)-n+1):
                    h = zlib.crc32(token[j:j+n].encode())
                    x[i, h % width] += 1 if h >> 31 else -1
    return unit(np.sign(x) * np.sqrt(abs(x)))


def unit(x):
    return x / np.maximum(np.linalg.norm(x, axis=1, keepdims=True), 1e-9)


def quantize(x):
    scale = np.maximum(abs(x).max(axis=0), 1e-9).astype('<f4') / 127
    q = np.rint(x / scale).clip(-127, 127).astype('i1')
    return q.tobytes() + scale.tobytes()


class Model:
    """Ridge or a supervised low-rank projection with cosine prototypes."""
    def __init__(self, rows, width, rank=0):
        labels = sorted({role for _, role in rows})
        rank = min(rank, len(labels), width)
        x = features([text for text, _ in rows], width)
        y = np.eye(len(labels))[[labels.index(role) for _, role in rows]]
        header = json.dumps([width, rank, labels], separators=(',', ':')).encode() + b'\n'
        if rank:
            # Learn shared axes from class means. Prototypes live in the projected space.
            means = unit(y.T @ x)
            projection = np.linalg.svd(means, full_matrices=False)[2][:rank].T
            prototypes = unit(y.T @ unit(x @ projection))
            self.data = header + quantize(projection) + quantize(prototypes)
        else:
            dual = np.linalg.solve(x @ x.T + 0.25*np.eye(len(x)), y)
            self.data = header + quantize(x.T @ dual)

    def scores(self, texts):
        header, payload = self.data.split(b'\n', 1)
        width, rank, labels = json.loads(header)

        def matrix(rows, cols):
            nonlocal payload
            n = rows * cols
            q = np.frombuffer(payload[:n], dtype='i1').reshape(rows, cols)
            scales = np.frombuffer(payload[n:n+4*cols], dtype='<f4')
            payload = payload[n+4*cols:]
            return q * scales

        scores = features(texts, width) @ matrix(width, rank or len(labels))
        if rank:
            scores = unit(scores) @ unit(matrix(len(labels), rank)).T
        assert not payload
        return [dict(zip(labels, row)) for row in scores]


def best(scores):
    return max(scores, key=scores.get)


def edit_scores(rows, text):
    result = {}
    query = clean(text)
    for label, role in rows:
        key = clean(label)
        score = 1 - distance(key, query) / max(len(key), len(query), 1)
        result[role] = max(result.get(role, 0), score)
    return result


def evaluate(root):
    folder = root / 'label-training/diverse-documents-v1/frozen'
    train, test = [json.loads((folder / f'benchmark-{part}.json').read_text())['cases']
                   for part in ('dev', 'holdout')]

    def document(d):
        return '|'.join(c['text'] for c in d['candidates'])

    for name, target in [('genre', lambda d: d['documentKind']),
                         ('language', lambda d: d['locale'].split('-')[0])]:
        labels = [target(d) for d in test]
        model = Model([(document(d), target(d)) for d in train], 4096)
        scores = model.scores(list(map(document, test)))
        preds = list(map(best, scores))
        def margin(s):
            a,b = sorted(s.values(),reverse=True)[:2]
            return a-b
        top = sorted(range(len(test)),key=lambda i:-margin(scores[i]))[:len(test)//2]
        print(name, 'top half by margin correct',sum(preds[i]==labels[i] for i in top),
              'errors',Counter((a,b) for a,b in zip(labels,preds) if a!=b))
        # Remove every example of one target at a time. The receiver must back off.
        for label in (['invoice'] if name == 'genre' else ['de']):
            reduced = Model([(document(d),target(d)) for d in train if target(d)!=label],4096)
            unseen_scores = reduced.scores([document(d) for d in test if target(d)==label])
            print(name,'withheld class',label,'median margin',np.median(list(map(margin,unseen_scores))),
                  'original median',np.median(list(map(margin,scores))))
        print(name, len(model.data), Counter(a for a,b in zip(labels,preds) if a == b),
              'correct', sum(a == b for a,b in zip(labels,preds)), '/', len(test),
              'majority', labels.count(Counter(map(target, train)).most_common(1)[0][0]))
        if name == 'genre':
            genres = preds
            def heading(d):
                return document(d) + ('|' + '|'.join(c['text'] for c in d['candidates'][:3]))*10
            front = Model([(heading(d),target(d)) for d in train],4096)
            weighted = list(map(best,front.scores(list(map(heading,test)))))
            print('heading weighted',sum(a==b for a,b in zip(labels,weighted)),
                  Counter((a,b) for a,b in zip(labels,weighted) if a!=b))

    def fields(docs):
        return [(f['label'], f['roles'][0]) for d in docs for f in d['fields']]

    rows = fields(train)
    targets = fields(test)
    known = {clean(t) for t, _ in rows}
    unseen = [clean(t) not in known for t, _ in targets]
    allowed = {d['documentKind']: set() for d in train}
    for d in train:
        allowed[d['documentKind']].update(r for _, r in fields([d]))
    masks = [allowed[g] for g,d in zip(genres,test) for _ in d['fields']]
    classifier = Model(rows, 2048)
    embedding = Model(rows, 2048, 12)
    wider = Model(rows,2048,32)
    print('32d bytes',len(wider.data))
    print('bytes: roles ridge, embedding, edit dictionary',
          len(classifier.data), len(embedding.data), len(json.dumps(sorted(set(rows)),
          ensure_ascii=False, separators=(',', ':')).encode()))
    print('fields', len(targets), 'unseen', sum(unseen))
    for task in ('printed', 'one-deletion'):
        texts = [clean(t) for t, _ in targets]
        if task == 'one-deletion':
            texts = [t[:len(t)//2] + t[len(t)//2+1:] for t in texts]
        edit = [edit_scores(rows, t) for t in texts]
        ridge = classifier.scores(texts)
        embed = embedding.scores(texts)
        combined = [{r: a[r] + 0.25*b[r] for r in a} for a,b in zip(ridge,embed)]
        for name, scores in [('edit', edit), ('ridge', ridge), ('embedding', embed),
                             ('embedding32',wider.scores(texts)),('combined', combined)]:
            raw = [best(s) == r for s, (_,r) in zip(scores, targets)]
            gated = [best({k:v for k,v in s.items() if k in m}) == r
                     for s, m, (_,r) in zip(scores, masks, targets)]
            print(task, name, 'correct, unseen, gated, gained, lost',
                  sum(raw), sum(a and b for a,b in zip(raw,unseen)), sum(gated),
                  sum(b and not a for a,b in zip(raw,gated)),
                  sum(a and not b for a,b in zip(raw,gated)))


if __name__ == '__main__':
    evaluate(Path(sys.argv[1]))
