"""Compile with rustc, then read the new core only. No linking, execution or layout."""
import argparse, collections, json, os, random, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/no_crash'))
from run import Procs, first_error

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('index',type=Path)
parser.add_argument('out',type=Path)
parser.add_argument('--toolchain',type=Path,default=os.environ.get('TC'))
parser.add_argument('--bin',type=Path,default=ROOT/'target/debug')
parser.add_argument('--limit',type=int)
parser.add_argument('--again',action='append')
parser.add_argument('--projection',action='store_true')
parser.add_argument('--full',action='store_true')
parser.add_argument('--suite',type=Path)
parser.add_argument('--sources',type=Path,nargs='+')
args = parser.parse_args()
tc = args.toolchain.resolve()
driver = str(args.bin.resolve()/'rv-plugin-driver')
args.out.mkdir(parents=True,exist_ok=True)
table = args.out/'inventory.jsonl'
base = {k:v for k,v in os.environ.items() if not k.startswith(('RV3_','RUSTVIZ','PLUGIN_ARGS','RV_'))}
base['LD_LIBRARY_PATH']=base['DYLD_LIBRARY_PATH']=str(tc/'lib')
env = dict(base, CARGO_PRIMARY_PACKAGE='1',PLUGIN_ARGS='{"write_to_cwd":false,"file":null}',
           RV3_INVENTORY='table' if args.full else 'counts',RV3_STRICT='1',RUSTVIZ_DEBUG='1')
if args.projection: env['RV3_PROJECTION']=env.pop('RV3_INVENTORY')
rows = [line.split('\t') for line in args.index.read_text().splitlines()] if not args.sources else [
    [p.name, 'source','2024',str(p.resolve())] for p in args.sources]
if args.suite: rows=[[str(p.relative_to(ROOT)), 'test','2024', str(p.resolve())]
    for p in sorted(args.suite.resolve().rglob('*.rs'))]
last = {}
if table.is_file():
    for line in table.read_text().splitlines():
        row = json.loads(line)
        last[row['name']]=row
todo = [r for r in rows if (r[0] not in last if not args.again else last.get(r[0],{}).get('outcome') in args.again)]
random.Random(5669).shuffle(todo)
todo=todo[:args.limit]
clock = time.monotonic()
procs = Procs(2048,20)
def one(row):
    name,group,edition,path=row
    src=str((args.index.parent/path).resolve())
    with tempfile.TemporaryDirectory() as tmp:
        flags=[f'--edition={edition}','--crate-name=example','--crate-type=lib','--emit=metadata',
               f'--sysroot={tc}',f'--out-dir={tmp}',src]
        accepted=procs.run([str(tc/'bin/rustc'),*flags],tmp,base,60)
        status='rejected'
        report={}
        r=accepted
        if not r['code']:
            r=procs.run([driver,*flags],tmp,env,60)
            if r['code']:
                if r['big']: status='memory'
                elif r['late']: status='timeout'
                elif r['code']<0: status='crash'
                elif 'panicked' in r['err'] or 'unsupported:' in r['err']: status='panic'
                else:
                    status='error'
                    obj=[x.replace('--emit=metadata','--emit=obj') for x in flags]
                    if procs.run([str(tc/'bin/rustc'),*obj],tmp,base,60)['code']: status='rejected'
            else:
                try:
                    report=json.loads(r['out'])
                    status='unknown' if report['unknown'] else 'left-out' if report['skipped'] else 'ok'
                    if args.full:
                        dst=args.out/'tables'/(name+'.json')
                        dst.parent.mkdir(parents=True,exist_ok=True)
                        dst.write_bytes(r['out'])
                        report.pop('bodies',None)
                except (KeyError,ValueError,TypeError):
                    status='bad-output'
        elif r['code']<0 or r['code']==101: status='rustc-crash'
        if status not in ['rejected','ok']:
            dst=args.out/'log'/(name+'.txt')
            dst.parent.mkdir(parents=True,exist_ok=True)
            dst.write_text(r['err']+'\n'+str(report)[:4096])
            report['error']=first_error(r['err'])
        return dict(name=name,group=group,outcome=status,cpu=round(r['cpu'],4),mb=round(r['mb'],1),**report)

counts=collections.Counter()
with table.open('a') as log, ThreadPoolExecutor(max_workers=int(os.environ['STEVEDORE_THREADS'])) as pool:
    for i,result in enumerate(pool.map(one,todo),1):
        last[result['name']]=result
        counts[result['outcome']]+=1
        print(json.dumps(result,sort_keys=True),file=log,flush=True)
        if i%500==0 or i==len(todo): print(f'{i}/{len(todo)} {time.monotonic()-clock:.1f}s {dict(counts)}',flush=True)
total,missing=collections.Counter(),collections.Counter()
outcomes=collections.Counter()
examples={}
for k,r in sorted(last.items()):
    outcomes[r['outcome']]+=1
    total.update(r.get('counts',{}))
    missing.update(r.get('missing',{}))
    for cause in r.get('missing',{}): examples.setdefault(cause,k)
summary=dict(files=len(last), outcome=outcomes, counts=total,limits=missing,examples=examples)
(args.out/'summary.json').write_text(json.dumps(summary,sort_keys=True,indent=2)+'\n')
print(json.dumps(summary,sort_keys=True),flush=True)
if any(k not in ['ok','rejected','left-out'] for k in outcomes): sys.exit(1)
