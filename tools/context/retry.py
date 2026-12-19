"""Optional field-directed OCR. Predict a total label before requesting an amount crop."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json
import subprocess
import sys

from receipt import Word, Pair, recognize, train, edit_scores, best, clean, number


def anchors(pages, rows):
    out = []
    for words in pages:
        lines = {}
        for w in words:
            lines.setdefault(w.line, []).append(w)
        for words in lines.values():
            for i in range(min(3,len(words))):
                head = words[:i+1]
                text = ' '.join(w.text for w in head)
                if len(clean(text)) < 4 or not any(c.isalpha() for c in text):
                    continue
                scores = edit_scores(rows,text)
                if best(scores) == 'total' and scores['total'] >= .8:
                    out.append((scores['total'],head))
    return sorted(out,key=lambda x:-x[0])


def retry(image, cache, rows):
    stem = image.parent.name+'-'+image.stem
    output = cache/(stem+'-retry.json')
    if output.exists():
        return
    pages = recognize(cache,stem)
    crops = []
    for score, head in anchors(pages,rows):
        a = head[-1]
        if any(abs(a.y-p['label_y']) < a.h for p in crops):
            continue
        width, height = map(int,subprocess.check_output(
            ['magick','identify','-format','%w %h',str(image)]).split())
        x = max(a.x+a.w,width//2)
        top = max(0,a.y-a.h//2)
        bottom = min(height,a.y+2*a.h)
        if x >= width or bottom <= top:
            continue
        rect = f'{width-x}x{bottom-top}+{x}+{top}'
        png = subprocess.check_output(['magick',str(image),'-crop',rect,'+repage',
                                       '-resize','200%','-colorspace','Gray','png:-'])
        tsv = subprocess.check_output(['tesseract','stdin','stdout','-l','eng','--psm','7',
                  '-c','tessedit_char_whitelist=0123456789.,','tsv'],input=png).decode()
        crops.append(dict(label_y=a.y,refs=[w.ref for w in head],score=score,
                          left=x,top=top,rect=rect,tsv=tsv))
        if len(crops) == 2:
            break
    output.write_text(json.dumps(crops))


def alternatives(cache,stem,pages):
    refs = {w.ref:w for words in pages for w in words}
    for i,crop in enumerate(json.loads((cache/(stem+'-retry.json')).read_text())):
        words = [line.split('\t') for line in crop['tsv'].splitlines() if line.startswith('5\t')]
        if len(words) != 1:
            continue
        cols = words[0]
        n = number(cols[11])
        if not n or n < 100:
            continue
        x,y,w,h = [int(v)//2 for v in cols[6:10]]
        word = Word(f'retry:{i}',str(i),x+crop['left'],y+crop['top'],w,h,float(cols[10]),cols[11])
        head = [refs[r] for r in crop['refs']]
        yield Pair(' '.join(w.text for w in head),tuple(crop['refs']),word,n)


if __name__ == '__main__':
    root, cache = map(Path,sys.argv[1:])
    root = root/'cord-v2'
    rows = train(root)
    with ThreadPoolExecutor(4) as pool:
        list(pool.map(lambda f:retry(f,cache,rows), sorted(root.glob('*/*.png'))))
