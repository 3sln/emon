"""A sparse concept-vector lexicon with separately weighted context similarity."""
from collections import Counter, defaultdict
from functools import lru_cache
import gzip
import json
import math
from pathlib import Path
import struct
import sys

import numpy as np

from heldout import disjoint, document
from tiny import Model, clean, distance, best


def data(root):
    folder = root / 'label-training/diverse-documents-v1/frozen'
    dev, old = [json.loads((folder/f'benchmark-{k}.json').read_text())['cases']
                for k in ('dev','holdout')]
    fit = [d for d in dev if d['origin']=='synthetic']
    test = [d for d in dev+old if d['origin']!='synthetic']
    disjoint([d['origin'] for d in fit],[d['origin'] for d in test])
    disjoint([d['modelSha256'] for d in fit],[d['modelSha256'] for d in test])
    return fit, test


def entries(docs):
    return [(clean(f['label']),f['roles'][0],d['documentKind'],d['locale'])
            for d in docs for f in d['fields']]


def extra(root):
    # Generic phrases with no document or section, tagged by language.
    path = root/'label-training/current-head-distillation-v1/distillation-training-rows.jsonl'
    return [(clean(r['surface']),r['role'],'',r['group'].split(':')[1])
            for r in map(json.loads,path.read_text().splitlines())
            if r['group'].startswith('legacy:') and not r['role'].startswith('confuser:')]


def pack(rows):
    # Explicit shared prefix and concept IDs. Keep all senses and their counts.
    senses = Counter(rows)
    strings = sorted({t for t,_,_,_ in rows})
    concepts = sorted({r for _,r,_,_ in rows})
    contexts = sorted({('financial',genre,'*',locale) for _,_,genre,locale in rows})
    header = json.dumps([concepts,contexts],separators=(',',':')).encode()+b'\n'
    buf = bytearray(header)
    for s in strings:
        key = s.encode()
        buf.extend(struct.pack('<H',len(key))+key)
    records = bytearray()
    for (t,r,g,l),count in sorted(senses.items()):
        records.extend(struct.pack('<HHHH',strings.index(t),concepts.index(r),
                                   contexts.index(('financial',g,'*',l)),count))
    return struct.pack('<II',len(strings),len(senses))+buf+records


def unpack(blob):
    nt,ns = struct.unpack_from('<II',blob)
    header, body = blob[8:].split(b'\n',1)
    concepts,contexts = json.loads(header)
    strings = []
    for _ in range(nt):
        n, = struct.unpack_from('<H',body)
        strings.append(body[2:2+n].decode())
        body = body[n+2:]
    if len(body)!=8*ns:
        raise ValueError('Bad sense table')
    result = Counter()
    for text,role,context,count in struct.iter_unpack('<HHHH',body):
        _,genre,_,locale = contexts[context]
        result[strings[text],concepts[role],genre,locale] += count
    return result


@lru_cache(None)
def context(genre,locale):
    # Binary sparse vectors. Ancestors make related contexts closer.
    dims = set()
    if genre:
        dims.add('genre/'+genre)
        if genre.endswith('_statement'):
            dims.add('family/statement')
    if locale:
        dims.add('lang/'+locale.split('-')[0])
        if '-' in locale:
            dims.add('region/'+locale)
    return dims


@lru_cache(None)
def similarity(g,l,h,k):
    a,b = context(g,l),context(h,k)
    if not a or not b:
        return 0.
    return len(a & b)/math.sqrt(len(a)*len(b))


def codebook(ids):
    """Direct int8 lookup. Coordinate 0..26 = role, last five = semantic family."""
    groups = [
        'balance:forward balance:new balance:previous carried_forward brought_forward',
        'change payment tender minimum_due payable_total',
        'invoice_total subtotal tax shipping discount payable_total',
        'document_date due_date transaction_date',
        'gross_pay net_pay deductions_total',
    ]
    if len(ids)>27:
        raise ValueError('Increase vector width')
    vectors = np.zeros((len(ids),32),dtype='i1')
    for i,role in enumerate(ids):
        vectors[i,i] = 100
        for j,group in enumerate(groups):
            if role in group.split():
                vectors[i,27+j] = 50
    return vectors


def normalized(matrix):
    return matrix/np.maximum(1e-9,np.linalg.norm(matrix,axis=1,keepdims=True))


class Table:
    def __init__(self,rows):
        self.payload = pack(rows)
        self.senses = unpack(self.payload)
        assert self.senses == Counter(rows)
        self.keys = sorted({t for t,_,_,_ in rows})
        self.frequency = Counter((t,r) for t,r,_,_ in rows)
        self.ids = sorted({r for _,r,_,_ in rows})
        self.codebook = codebook(self.ids)

    @lru_cache(None)
    def lexical(self,text):
        return {t:1-distance(t,text)/max(len(t),len(text),1) for t in self.keys}

    def vector(self,text,g,l,weight=.15):
        # The query vector has one coordinate per role. Cosine with a one-hot
        # target is the normalized coordinate. No gold role enters the query.
        scores = defaultdict(float)
        lexical = self.lexical(text)
        for (t,r,h,k),n in self.senses.items():
            # Reserve a neutral score for missing context, below a full match.
            c = similarity(g,l,h,k) if context(g,l) and context(h,k) else .25
            scores[r] = max(scores[r],lexical[t]*(1+weight*(c-.25)))
        return scores


def hints(fit,test):
    for key in ('documentKind','locale'):
        model = Model([(document(d),d[key]) for d in fit],4096)
        yield list(map(best,model.scores(list(map(document,test)))))


def report(rows,test,pred):
    table = Table(rows)
    print('keys/senses/languages/locales/roles',len(table.keys),len(table.senses),
          len({l.split('-')[0] for _,_,_,l in rows}),len({l for _,_,_,l in rows}),len(table.ids))
    print('bytes, gzip, plus 32d int8 per sense',len(table.payload),
          len(gzip.compress(table.payload,mtime=0)),len(table.payload)+32*len(table.senses))
    for mode in ('missing','predicted','oracle','wrong'):
        totals = Counter()
        distinct = defaultdict(list)
        targets = normalized(table.codebook.astype(float))
        for d,(pg,pl) in zip(test,pred):
            genre,loc = d['documentKind'],d['locale']
            wrong = ('invoice' if genre!='invoice' else 'bank_statement',
                     'en-US' if not loc.startswith('en') else 'de-DE')
            g,l = {'missing':('',''),'predicted':(pg,pl),'oracle':(genre,loc),
                   'wrong':wrong}[mode]
            fields = entries([d])
            vectors = [table.vector(t,g,l) for t,_,_,_ in fields]
            for (text,role,_,_),v in zip(fields,vectors):
                # Break ties by frequency for exact senses, then by role.
                guess = max(v,key=lambda r:(v[r],table.frequency[text,r],r))
                distinct[text,role].append(guess==role)
                totals['right'] += guess==role
                totals['unknown'] += text not in table.keys
                totals['unknown_right'] += text not in table.keys and guess==role
            # Each possible sense points to a static vector. Mix senses according
            # to lexical and context compatibility, then compare with query vectors.
            weights = np.array([[v.get(r,0) for r in table.ids] for v in vectors])
            dense_scores = normalized(weights @ targets) @ targets.T
            # Search each present concept over this document's supplied label list.
            for target in sorted({r for _,r,_,_ in fields}):
                totals['queries'] += 1
                if target in table.ids:
                    col = dense_scores[:,table.ids.index(target)]
                    hits = np.flatnonzero(col==max(col))
                    totals['static32'] += int(max(col)>0 and len(hits)==1
                                              and fields[hits[0]][1]==target)
                scores = [v.get(target,0)/max(math.sqrt(sum(x*x for x in v.values())),1e-9)
                          for v in vectors]
                winners = [i for i,s in enumerate(scores) if s==max(scores)]
                if max(scores)>0 and len(winners)==1:
                    totals['retrieved'] += fields[winners[0]][1]==target
        print(mode,dict(totals),'distinct',len(distinct),
              'macro',round(sum(sum(v)/len(v) for v in distinct.values())/len(distinct),3))


if __name__ == '__main__':
    root = Path(sys.argv[1])
    fit,test = data(root)
    pred = list(zip(*hints(fit,test)))
    for rows in (entries(fit),entries(fit)+extra(root)):
        report(rows,test,pred)
