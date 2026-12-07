"""Preserve a successful native JSON string from the benchmark stdout protocol."""
import argparse,json,pathlib,hashlib
def read_log(path):
 data=path.read_bytes()
 encoding='utf-16' if data.startswith((b'\xff\xfe',b'\xfe\xff')) else 'utf-8-sig'
 return data.decode(encoding,errors='replace')

p=argparse.ArgumentParser();p.add_argument('log',type=pathlib.Path);p.add_argument('output',type=pathlib.Path);p.add_argument('--pass-index',type=int,default=0);a=p.parse_args();results=[]
for line in read_log(a.log).splitlines():
 if 'BENCH_RESULT 'in line:results.append(json.JSONDecoder().raw_decode(line.split('BENCH_RESULT ',1)[1])[0])
if len(results)!=1 or not results[0]['complete']:raise SystemExit('Expected one complete successful BENCH_RESULT')
row=results[0]['passes'][a.pass_index];data=row['native_json'].encode('utf8');json.loads(data)
if hashlib.sha256(data).hexdigest()!=row['native_json_sha256']:raise SystemExit('Native JSON hash mismatch')
a.output.write_bytes(data);print(json.dumps({'bytes':len(data),'sha256':row['native_json_sha256']}))
