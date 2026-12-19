"""Capture local OCR once. Do not read annotations while collecting observations."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import argparse
from hashlib import sha256
import json
import subprocess
import time


def images(root, sample):
    if sample in ('reserve', 'holdout'):
        base = root/'sroie2019'
        def digest(f):
            return sha256(f.read_bytes()).digest()
        excluded = {digest(f) for f in (base/'test').glob('*.jpg')}
        unique = {}
        for f in sorted((base/'train').glob('sroie_*.jpg')):
            key = digest(f)
            if key not in excluded:
                unique.setdefault(key, f)
        keys = sorted(unique)
        return [unique[k] for k in (keys[:150] if sample == 'reserve' else keys[150:])]
    if sample in ('dev', 'blind'):
        files = sorted((root/'sroie2019/test').glob('sroie_*.jpg'))
        if len(files) != 361:
            raise ValueError('Expected 361 SROIE test images')
    if sample == 'dev':
        return files[:60] + files[120:180] + files[200:260] + files[301:]
    if sample == 'blind':
        return files[60:120] + files[180:200] + files[260:301]
    if sample == 'nordic':
        return sorted((root/'generated-receipts/nordic-imagegen-2026-12-07-expanded/images').glob('[a-z]*.png'))
    files = sorted((root/'cord-v2'/sample).glob('cord_*.png'))
    if len(files) != 100:
        raise ValueError('Expected 100 CORD images')
    return files


def driver_command(engine):
    flag = '--ocr-engines=ppocr-alone' if engine == 'ppocr' else '--ocr-engine=apple-vision'
    return [f'.cache/emon-rs-{engine}/target/release/emon-rs', flag, '--ocr=4']


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('root', type=Path)
    p.add_argument('cache', type=Path)
    p.add_argument('engine', choices=['vision', 'ppocr'])
    p.add_argument('samples', nargs='+', choices=['holdout', 'reserve', 'dev', 'blind', 'test', 'validation', 'nordic'])
    p.add_argument('--workers', type=int, default=3)
    args = p.parse_args()
    command = driver_command(args.engine)
    for sample in args.samples:
        directory = args.cache/args.engine/sample
        directory.mkdir(parents=True, exist_ok=True)

        def capture(image):
            target = directory/(image.stem+'.json')
            if not target.exists():
                result = subprocess.run([*command, '--out=reading', image],
                                        capture_output=True, timeout=150)
                if result.returncode:
                    raise RuntimeError((image, result.stderr[:300]))
                reading = json.loads(result.stdout)
                target.write_bytes(result.stdout)
            else:
                reading = json.loads(target.read_bytes())
            return int(not reading['words'])

        start = time.monotonic()
        files = images(args.root, sample)
        assert files
        with ThreadPoolExecutor(args.workers) as pool:
            empty = sum(pool.map(capture, files))
        print(args.engine, sample, len(files), 'empty', empty, 'seconds', round(time.monotonic()-start, 1), flush=True)
        if empty == len(files):
            raise RuntimeError('No OCR evidence')


if __name__ == '__main__':
    main()
