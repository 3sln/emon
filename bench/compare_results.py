"""Compare completed BENCH_RESULT logs without inventing extraction accuracy."""
import argparse,json,pathlib,statistics
def read_log(path):
 data=path.read_bytes()
 encoding='utf-16' if data.startswith((b'\xff\xfe',b'\xfe\xff')) else 'utf-8-sig'
 return data.decode(encoding,errors='replace')

p=argparse.ArgumentParser();p.add_argument('logs',nargs='+',type=pathlib.Path);a=p.parse_args();rows=[]
for path in a.logs:
 found=[]
 for line in read_log(path).splitlines():
  if 'BENCH_RESULT ' in line:found.append(json.JSONDecoder().raw_decode(line.split('BENCH_RESULT ',1)[1])[0])
 if len(found)!=1:raise SystemExit(str(path)+': expected exactly one BENCH_RESULT')
 d=found[0]
 if not d['complete']:raise SystemExit(str(path)+': incomplete/failed run (retain it, do not score as success)')
 warm=[x for x in d['passes'] if x['phase']=='warm']
 metric='convert_us' if d['implementation']=='emon-public-sdk' else 'ocr_us'
 rows.append({'implementation':d['implementation'],'variant':d['variant_label'],'revision':d['candidate_revision'],'input_sha256':d['fixture']['input_sha256'],'warm_n':len(warm),'metric':metric,'warm_median_us':statistics.median(x[metric] for x in warm) if warm else None})
if len({r['input_sha256'] for r in rows})!=1:raise SystemExit('Inputs differ; do not compare these runs as same-input controls')
print(json.dumps({'independent_receipts':1,'results':rows,'caveat':'Pipelines differ in scope. This is not field-extraction accuracy or an isolated Google model comparison.'},indent=2))
