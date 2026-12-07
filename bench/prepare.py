"""Copy one licensed, manifest-pinned fixture into both independent apps."""
import argparse, hashlib, json, pathlib, shutil
p=argparse.ArgumentParser();p.add_argument('--fixture');a=p.parse_args()
bench=pathlib.Path(__file__).resolve().parent;staging=bench.parent
manifest=json.loads((staging/'fixtures/manifest.json').read_text(encoding='utf8'))
identity=a.fixture or manifest['default_fixture']
entry=next((x for x in manifest['fixtures'] if x['id']==identity),None)
if entry is None:raise SystemExit('Unknown fixture id: '+identity)
source=(staging/entry['path']).resolve()
if not source.is_relative_to(staging):raise SystemExit('Fixture path escapes the bundle')
data=source.read_bytes()
if hashlib.sha256(data).hexdigest()!=entry['sha256']:raise SystemExit('Fixture hash mismatch')
for app in ['emon','mlkit_reference']:
 folder=bench/app/'assets';folder.mkdir(exist_ok=True)
 shutil.copyfile(source,folder/'fixture.jpeg')
 (folder/'fixture.json').write_text(json.dumps(entry,ensure_ascii=False,indent=2),encoding='utf8')
print(json.dumps({'fixture':identity,'sha256':entry['sha256'],'bytes':len(data),'apps':2}))
