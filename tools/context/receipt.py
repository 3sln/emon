"""CORD experiment on two live OCR readings. No gold coordinates at inference."""
from collections import Counter, defaultdict
from dataclasses import dataclass, asdict
from html import escape
import json
from pathlib import Path
import re
import sys

from tiny import Model, clean, edit_scores, best

ROLES = dict(total_price='total', subtotal_price='subtotal', tax_price='tax',
             cashprice='cash', changeprice='change', service_price='service',
             discount_price='discount', menuqty_cnt='count', menutype_cnt='count',
             creditcardprice='card', emoneyprice='card')


@dataclass(frozen=True)
class Word:
    ref: str
    line: str
    x: int
    y: int
    w: int
    h: int
    confidence: float
    text: str


@dataclass(frozen=True)
class Pair:
    label: str
    refs: tuple
    word: Word
    value: int
    prefix: Word | None = None


def recognize(cache, stem):
    pages = []
    for mode in (6, 11):
        words = []
        for i, line in enumerate((cache / f'{stem}-{mode}.tsv').read_text().splitlines()):
            cols = line.split('\t', 11)
            if cols[0] == '5' and len(cols) == 12:
                words.append(Word(f'{mode}:{i}', ':'.join(cols[1:5]), *map(int, cols[6:10]),
                                  float(cols[10]), cols[11]))
        pages.append(words)
    return pages


def number(text):
    # Only positive whole rupiah or zero, with optional thousands groups.
    match = re.fullmatch(r'(?:rp\.?|idr)?(\d{1,3}(?:[.,]\d{3})+|\d+)', text.lower())
    return int(re.sub(r'\D', '', match[1])) if match else None


def aligned(a, b):
    shared = min(a.y+a.h, b.y+b.h) - max(a.y, b.y)
    return shared*2 > min(a.h, b.h) and max(a.h,b.h) <= 3*min(a.h,b.h)


def reconstruct(pages, context=False, parse=number):
    pairs = []
    for words in pages:
        for w in words:
            n = parse(w.text)
            if n is None:
                continue
            def same_row(a):
                if context and w.ref.startswith('6:'):
                    return a.line == w.line
                return aligned(a,w)

            row = sorted((a for a in words if same_row(a)), key=lambda a:a.x)
            if context:
                row = [a for a in row if a.x <= w.x or any(c.isdigit() for c in a.text)]
            if not row or row[-1] != w:
                continue
            left = [a for a in row[:-1] if clean(a.text)]
            prefix = None
            if (context and parse is number and left and re.fullmatch(r'\d{1,3}[.,]',left[-1].text)
                    and re.fullmatch(r'\d{3}',w.text)
                    and 0 <= w.x-left[-1].x-left[-1].w <= max(left[-1].h,w.h)):
                prefix = left.pop()
                n = number(prefix.text+w.text)
            if any(c.isalpha() for a in left for c in a.text):
                pairs.append(Pair(' '.join(a.text for a in left),
                                  tuple(a.ref for a in left), w, n, prefix))
    return pairs


def choose(pairs, scores, threshold, one_pass=False):
    groups = defaultdict(list)
    for p, s in zip(pairs, scores):
        if one_pass and not p.word.ref.startswith('6:'):
            continue
        role = best(s)
        if s[role] >= threshold and (role != 'total' or p.value > 0):
            groups[role].append((float(s[role]),p))
    # Prefer the strongest label, then primary reading, then OCR confidence.
    return {r:[p for _,p in sorted(items, key=lambda x:
            (x[0], x[1].word.ref.startswith('6:'), x[1].word.confidence), reverse=True)]
            for r,items in groups.items()}


def reconcile(groups):
    selected = {r:v[0] for r,v in groups.items()}
    equations = {}
    if 'total' not in selected:
        return selected, equations
    value = lambda role: selected[role].value if role in selected else 0
    if 'cash' in selected and 'change' in selected and value('change') > 0:
        equations['cash-change'] = value('cash') - value('change')
    if 'subtotal' in selected and (value('tax') or value('service') or value('discount')):
        equations['subtotal+tax+service-discount'] = (value('subtotal') + value('tax')
                                                       + value('service') - value('discount'))
    # Do not synthesize a missing number. Only select a competing reading of this amount.
    primary = selected['total']
    if len(set(equations.values())) == 1:
        for p in groups['total']:
            a,b = p.word, primary.word
            if (p.value in equations.values() and aligned(a,b)
                    and abs(a.x+a.w-b.x-b.w) <= max(a.h,b.h)
                    and all(not aligned(a,v.word) for r,v in selected.items() if r != 'total')):
                selected['total'] = p
                break
    return selected, equations


def truth(path):
    return json.loads(json.loads(path.read_text())['ground_truth'])['valid_line']


def train(root):
    counts = defaultdict(Counter)
    for f in sorted((root/'validation').glob('*.json')):
        for line in truth(f):
            role = ROLES.get(line['category'].split('.')[-1])
            if role:
                label = clean(''.join(w['text'] for w in line['words'] if w['is_key']))
                if label:
                    counts[label][role] += 1
    return [(label,c.most_common(1)[0][0]) for label,c in counts.items()]


def gold(path):
    fields = []
    for line in truth(path):
        if line['category'] != 'total.total_price':
            continue
        words = [w for w in line['words'] if not w['is_key']]
        amount = number(''.join(w['text'] for w in words))
        if amount is None or not words:
            continue
        x = [v for w in words for k,v in w['quad'].items() if k.startswith('x')]
        y = [v for w in words for k,v in w['quad'].items() if k.startswith('y')]
        fields.append((amount,min(x),min(y),max(x),max(y)))
    return fields


def correct(p, fields):
    if not p:
        return False
    a = p.word
    return any(p.value == n and x <= a.x+a.w/2 <= right and y <= a.y+a.h/2 <= bottom
               for n,x,y,right,bottom in fields)


def render(folder, stem, pages, groups, selected, equations):
    result = dict(readings=pages, candidates=groups, rows=selected, checks=equations)
    (folder/f'{stem}.json').write_text(json.dumps(result,default=asdict,ensure_ascii=False))
    rows = ''.join(f'<tr><th>{role}</th><td>{escape(p.label)}</td>'
                   f'<td data-source="{p.word.ref}">{escape((p.prefix.text if p.prefix else '')+p.word.text)}</td></tr>'
                   for role,p in selected.items())
    (folder/f'{stem}.html').write_text('<!doctype html><meta charset="utf-8"><table>'+rows+'</table>')


def evaluate(root, cache, folder):
    folder.mkdir(exist_ok=True, parents=True)
    rows = train(root)
    models = {'ridge':Model(rows,1024), 'embedding':Model(rows,1024,6)}
    print('label bytes', len(json.dumps(rows,separators=(',',':')).encode()),
          {k:len(m.data) for k,m in models.items()})
    for split in ('validation','test'):
        results = defaultdict(Counter)
        examples = []
        cases = sorted((root/split).glob('*.json'))
        eligible = 0
        for f in cases:
            stem = split+'-'+f.stem
            pages = recognize(cache,stem)
            pairs = reconstruct(pages)
            labels = [p.label for p in pairs]
            edit = [edit_scores(rows,t) for t in labels]
            scores = {name:m.scores(labels) for name,m in models.items()}
            policies = [('exact',edit,1,False), ('primary edit',edit,.70,True),
                        ('edit',edit,.70,False), ('ridge',scores['ridge'],.4,False),
                        ('embedding',scores['embedding'],.85,False)]
            contextual = reconstruct(pages,True)
            richer = [p.label for p in contextual]
            policies.extend([('line edit',[edit_scores(rows,t) for t in richer],.70,False),
                             ('line ridge',models['ridge'].scores(richer),.4,False),
                             ('line embedding',models['embedding'].scores(richer),.85,False)])
            fields = gold(f)
            eligible += bool(fields)
            for name,sc,threshold,primary in policies:
                groups = choose(contextual if name.startswith('line') else pairs,sc,threshold,primary)
                selected, checks = reconcile(groups)
                if name == 'line edit':
                    render(folder,stem,pages,groups,selected,checks)
                if not fields:
                    continue
                base = groups.get('total',[None])[0]
                after = selected.get('total')
                r = results[name]
                r['right'] += correct(base,fields)
                r['wrong'] += bool(base) and not correct(base,fields)
                r['available'] += any(correct(p,fields) for p in groups.get('total',[]))
                r['check'] += bool(checks)
                if after != base:
                    r['changed'] += 1
                    r['gain'] += correct(after,fields) and not correct(base,fields)
                    r['loss'] += correct(base,fields) and not correct(after,fields)
                    examples.append((stem,name,base.value,after.value,checks,correct(after,fields)))
        print(split,len(cases),'scorable',eligible)
        for name,r in results.items():
            print(name, dict(r))
        print('changes',examples)


if __name__ == '__main__':
    root, cache, folder = map(Path, sys.argv[1:])
    evaluate(root/'cord-v2',cache,folder)
