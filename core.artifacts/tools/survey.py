"""Compare a table's answer at statement boundaries to individual rustc queries.

The driver sees only a copy with zero-argument calls at statement boundaries.
A separate step compares its output with the replies to ask.py. No executions.
"""
import argparse, collections, gzip, json, os, sys, tempfile, time
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/no_crash'))
from run import Procs, first_error
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('answers',type=Path)
parser.add_argument('out',type=Path)
parser.add_argument('--toolchain',type=Path,default=os.environ.get('TC'))
parser.add_argument('--bin',type=Path,default=ROOT/'target/debug')
parser.add_argument('--limit',type=int)
parser.add_argument('--anchors',action='store_true',
    help='Ask rustc to resolve the roots of the proposed uses to HIR bindings')
parser.add_argument('--again',action='store_true')
args=parser.parse_args()
args.out.mkdir(parents=True,exist_ok=True)
tc=args.toolchain.resolve()
driver=str(args.bin.resolve()/'rv-plugin-driver')
procs=Procs(2048,20)
env={k:v for k,v in os.environ.items() if not k.startswith(('RV3_','RUSTVIZ','PLUGIN_ARGS','RV_'))}
env.update(CARGO_PRIMARY_PACKAGE='1',PLUGIN_ARGS='{"write_to_cwd":false,"file":null}',
           RV3_SURVEY='anchors' if args.anchors else '1',RV3_STRICT='1',RUSTVIZ_DEBUG='1',LD_LIBRARY_PATH=str(tc/'lib'),DYLD_LIBRARY_PATH=str(tc/'lib'))

def path(item):
    return args.out/'states'/(item['program']+'.json')
def one(item):
    source=(ROOT/item['program']).read_text().split('\n')
    lookup=list(source)
    # Raw identifiers keep their spelling even for a keyword of 2024.
    def probe_name(n):return n if n in ('self','Self','crate','super') else 'r#'+n
    for r,info in item.get('lines',{}).items():
        if info['vars']:
            probe='__rustviz_boundary(); '
            if args.anchors:
                roots=sorted({n.split('.')[0] for n in info['vars']})
                lookup[int(r)-1]=''.join(f'let _ = {probe_name(name)}; ' for name in roots)+lookup[int(r)-1]
                probe+='/*rv-cut*/ '
            source[int(r)-1]=probe+source[int(r)-1]
    source.append('#[allow(unused)] fn __rustviz_boundary() {}')
    dst=path(item)
    dst.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        src=Path(tmp)/'one.rs'
        src.write_text('\n'.join(source)+'\n')
        flags=['--edition=2024','--crate-name=sample','--crate-type=lib','--emit=metadata',
               f'--sysroot={tc}',f'--out-dir={tmp}',str(src)]
        if args.anchors:
            src.write_text('\n'.join(lookup)+'\n')
            got=procs.run([driver,*flags,'--error-format=json'],tmp,dict(env,RV3_SURVEY='resolve'),60)
            if got['code']==1:
                # A nested function cannot capture locals from its
                # outer function. Keep these name-resolution errors.
                rejected=[]
                for l in got['err'].splitlines():
                    if not l.startswith('{'):continue
                    m=json.loads(l)
                    if (m.get('code') or {}).get('code')!='E0434':continue
                    for sp in m['spans']:
                        if not sp['is_primary']:continue
                        row=sp['line_start']
                        word=sp['text'][0]['text'][sp['column_start']-1:sp['column_end']-1]
                        needle=f'let _ = {probe_name(word.removeprefix("r#"))}; '
                        if needle in lookup[row-1]:
                            lookup[row-1]=lookup[row-1].replace(needle,'',1)
                            rejected.append([row,word,'E0434'])
                if rejected:
                    dst.with_suffix('.rejected').write_text(json.dumps(rejected))
                    src.write_text('\n'.join(lookup)+'\n')
                    got=procs.run([driver,*flags],tmp,dict(env,RV3_SURVEY='resolve'),60)
            if got['code']:
                dst.with_suffix('.resolver.log').write_text(got['err'])
                return (item['program'],got['code'],first_error(got['err']))
            resolved=json.loads(got['out'])
            dst.with_suffix('.lookup').write_bytes(got['out'])
            src.write_text('\n'.join(source)+'\n')
        result=procs.run([driver,*flags],tmp,env,60)
        if result['code']:
            dst.with_suffix('.log').write_text(result['err'])
            return (item['program'],result['code'],first_error(result['err']))
        try: json.loads(result['out'])
        except ValueError: return (item['program'],0,'bad-output')
        dst.write_bytes(result['out'])
    return None

with gzip.open(args.answers,'rt') as answers:
    items=[json.loads(line) for line in answers][:args.limit]
todo=[item for item in items if 'lines' in item and not path(item).exists()]
clock=time.monotonic()
failures=[]
with ThreadPoolExecutor(max_workers=int(os.environ['STEVEDORE_THREADS'])) as pool:
    for i,error in enumerate(pool.map(one,todo),1):
        if error: failures.append(error)
        if i%500==0 or i==len(todo):print(f'{i}/{len(todo)} {time.monotonic()-clock:.1f}s {len(failures)} errors',flush=True)
(args.out/'failed.json').write_text(json.dumps(failures,indent=2)+'\n')
if failures: print(failures[:5],flush=True)

if args.anchors:
    # Fact checking takes place separately, on the unmodified graph.
    sys.exit(0)

# The explanations and state flags are checked separately. A use that
# breaks a *different* line does not count as a refusal at this point.
ops=['read','mut','move','assign']
init={'E0381','E0382'}
borrow={'E0499','E0502','E0503','E0505','E0506','E0500','E0501','E0524'}
decl={'E0384','E0594','E0596','E0507','E0508','E0509','E0161'}
other={'E0510','E0597','E0515','E0716','E0712','E0626','E0713','E0521','E0373'}
def code_group(key):
    return ('value' if key in init else 'borrow' if key in borrow else 'declaration' if key in decl else
            'other' if key in other else 'unclassified')
def reason(v,op):
    _,_,_,flags,a,writable,move,copy,limits,taken,blocked,storage=v
    if op!='assign':
        if not a['present'] or a['absent'] or a['partial']:
            return 'moved' if taken else 'uninitialized'
        if blocked:return 'invalidated'
    if any(mode=='Exclusive' or op in ('mut','assign') or op=='move' and not copy for mode,_ in limits):
        return 'borrow'
    if op=='move' and not move and not copy:return 'cant-move-out'
    if op in ('assign','mut') and not writable:return 'immutable'
    return 'no-parent-value'
def explains(v,op,code):
    _,_,_,flags,a,writable,move,copy,limits,taken,blocked,storage=v
    if code in init:return ((bool(taken) and code=='E0382') or
                            ((not a['present'] or a['absent'] or a['partial']) and code=='E0381'))
    if code in borrow:return bool(limits or blocked)
    if code in decl:
        if code in {'E0384','E0594','E0596'}:return not writable
        return not move and not copy
    return None

totals,details,errors,explain,by_code=map(lambda _: collections.Counter(),range(5))
for_testing=['read','mut','move','assign']
def record(key,op,code=None):
    totals[key]+=1
    details[f"{key} {op} {code or '-'}"]+=1
def compare(item,log):
    program=item['program']
    lines=collections.defaultdict(list)
    if path(item).exists():
        for r,fn,n,vs in json.loads(path(item).read_text()):
            lines[r].append((fn,n,vs))
    for row,info in item.get('lines',{}).items():
        r=int(row)
        for name,queries in info['vars'].items():
            found=[]
            for fn,n,vs in lines[r]:
                matching=[v for v in vs if v[0]==name]
                if matching: found.append((fn,n,max(matching,key=lambda v:(v[1],v[2]))))
            for op,reply in queries.items():
                here=[d for d in reply if d[1]=='here']
                code=here[0][0] if here else None
                by_code['accepted' if not reply else 'elsewhere' if not here else str(code)]+=1
                def issue(key,state=None):
                    errors[key]+=1
                    log.write(json.dumps([key,program,r,name,op,reply,state],separators=(',',':'))+'\n')
                if info['unreachable']:
                    record('unreachable',op,code)
                elif not found or len(found)>1:
                    key=('multiple-bodies' if found else 'no-file' if not path(item).exists() else 'no-row' if not lines[r]
                         else 'no-field' if '.' in name else 'no-local')
                    record(key,op,code)
                    issue(key)
                elif reply and not here:record('elsewhere',op)
                elif here and not code_group(code) in ['value','borrow','declaration']:
                    record('other',op,code)
                    issue('other',found[0])
                else:
                    v=found[0][-1]
                    saying_yes=v[3][ops.index(op)]
                    agrees=saying_yes==(not reply)
                    record('agree' if agrees else 'disagree',op,code)
                    if here:
                        ok=explains(v,op,code)
                        explain[f"{code} {'explained' if ok else 'gap'}"]+=1
                        if not ok and agrees:issue(f"reason {code} {reason(v,op)}",found[0])
                    if not agrees:
                        why=f"refused {code}" if saying_yes else f"accepted {reason(v,op)}"
                        issue(f"{why} {op}",found[0])

with (args.out/'gaps.jsonl').open('w') as log:
    for item in items:compare(item,log)
summary=dict(programs=len(items),ops=sum(totals.values()),totals=totals,issues=errors,why=explain,by_code=by_code,details=details)
(args.out/'comparison.json').write_text(json.dumps(summary,sort_keys=True,indent=2)+'\n')
print(dict(totals),errors.most_common(24))
