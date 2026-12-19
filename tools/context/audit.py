"""Compare OCR confidence, arithmetic, abstention and on-demand field retries."""
from collections import Counter
from dataclasses import replace
import json
from pathlib import Path
import sys

from receipt import (Pair, recognize, reconstruct, train, choose, reconcile, number,
                     correct, gold, edit_scores, render, Model, best)
from retry import alternatives


def audit(root,cache,folder):
    rows = train(root)
    models = {'ridge':Model(rows,1024), 'embedding':Model(rows,1024,6)}
    cutoffs = {}
    for split in ('validation','test'):
        counts = Counter()
        trials = {name:[] for name in ['edit',*models]}
        for f in sorted((root/split).glob('*.json')):
            stem = split+'-'+f.stem
            pages = recognize(cache,stem)
            pairs = reconstruct(pages,True)
            labels = [p.label for p in pairs]
            scores = [edit_scores(rows,t) for t in labels]
            groups = choose(pairs,scores,.7)
            selected, checks = reconcile(groups)
            base = selected.get('total')
            options = list(alternatives(cache,stem,pages)) if not base else []
            if options:
                groups['total'] = options
                selected, checks = reconcile(groups)
            render(folder,stem,pages,groups,selected,checks)
            g = gold(f)
            if not g:
                continue
            counts['eligible'] += 1
            final = selected.get('total')
            counts['final right' if correct(final,g) else 'final wrong' if final else 'abstained'] += 1
            counts['word'] += any(correct(Pair('',(),w,number(w.text)),g)
                                  for page in pages for w in page)
            counts['pair'] += any(correct(p,g) for p in pairs)
            if base:
                first = groups['total'][0]
                if correct(first,g):
                    # Flip the leading digit in the primary amount, keep the true alternate.
                    place = 10**(len(str(first.value))-1)
                    bad = first.value + (place if first.value < 9*place else -place)
                    changed = replace(first, value=bad,
                                      word=replace(first.word, text=str(bad),ref='injected'),
                                      prefix=None)
                    stress = dict(groups,total=[changed,first])
                    counts['stress cases'] += 1
                    counts['stress restored'] += reconcile(stress)[0]['total'] == first
                most = max(groups['total'],key=lambda p:p.word.confidence)
                counts['confidence right'] += correct(most,g)
                counts['confidence gains'] += correct(most,g) and not correct(first,g)
                counts['confidence losses'] += correct(first,g) and not correct(most,g)
                counts['equation agrees'] += bool(checks) and set(checks.values()) == {base.value}
                counts['equation disagrees'] += bool(checks) and set(checks.values()) != {base.value}
            else:
                counts['extra requests'] += len(json.loads((cache/(stem+'-retry.json')).read_text()))
                if options:
                    counts['retry right' if correct(selected['total'],g) else 'retry wrong'] += 1
            scores_by_policy = {'edit':scores, **{k:m.scores(labels) for k,m in models.items()}}
            for name,sc in scores_by_policy.items():
                ranked = choose(pairs,sc,0).get('total',[])
                if ranked:
                    score = max(s['total'] for p,s in zip(pairs,sc) if p.value and best(s)=='total')
                    trials[name].append((score,correct(ranked[0],g)))
        print(split,dict(counts))
        for name,results in trials.items():
            def at(t):
                return (sum(hit for s,hit in results if s>=t),
                        sum(not hit for s,hit in results if s>=t))
            if split == 'validation':
                # At most eight wrong extractions on the development split.
                options = [s for s,_ in results if at(s)[1]<=8]
                cutoffs[name] = max(options,key=lambda t:(at(t)[0],t),default=float('inf'))
            print(name,'cutoff, correct, wrong',cutoffs[name],at(cutoffs[name]))


if __name__ == '__main__':
    root,cache,folder = map(Path,sys.argv[1:])
    folder.mkdir(exist_ok=True,parents=True)
    audit(root/'cord-v2',cache,folder)
