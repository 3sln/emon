"""Repeat the genre transfer check on Emon spans for a fixed hash sample."""
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json
import subprocess
import sys

from heldout import digest, document
from tiny import Model, best


def check(root, driver, tessdata):
    dev = root/'label-training/diverse-documents-v1/frozen/benchmark-dev.json'
    rows = [(document(d), d['documentKind']) for d in json.loads(dev.read_text())['cases']]
    model = Model(rows,4096)
    images = {digest(f):f for f in (root/'sroie2019/test').glob('sroie_*.jpg')}
    sample = [images[h] for h in sorted(images)[:40]]

    def candidates(f):
        data = subprocess.check_output([driver, f'--tesseract={tessdata}', '--out=candidates',
                                        '--detail=lines', '--lang=eng', f], timeout=90)
        return '|'.join(line.split('\t',3)[3] for line in data.decode().splitlines() if line)

    with ThreadPoolExecutor(4) as pool:
        texts = list(pool.map(candidates,sample))
    print('driver',digest(driver),'eng',digest(tessdata/'eng.traineddata'))
    print('sample',len(sample),'empty',texts.count(''),
          Counter(best(s) if text else 'empty' for s,text in zip(model.scores(texts),texts)))


if __name__ == '__main__':
    check(*map(Path,sys.argv[1:]))
