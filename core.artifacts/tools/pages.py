"""Draw each input in a fresh directory. Check both SVGs, retain claims,
and optionally retain mark identities and the independent rustc events.
Rustc is invoked for metadata only.
"""
import argparse, collections, gzip, json, os, sys, tempfile, time, re, xml.etree.ElementTree as ET
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
root=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(root/'scripts/no_crash'))
from run import Procs, first_error
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('directory',type=Path)
p.add_argument('--suite',type=Path,default=root/'rustviz-plugin/tests')
p.add_argument('--readers',type=Path)
p.add_argument('--only',default='.')
p.add_argument('--driver',type=Path,default=root/'target/debug/rv-plugin-driver')
p.add_argument('--checks',action='store_true')
a=p.parse_args()
d=a.directory
tc=Path(os.environ['TC'])
procs=Procs(2048,60)
env={k:v for k,v in os.environ.items() if not k.startswith(('RV3_','RUSTVIZ','PLUGIN_ARGS','RV_'))}
env.update(CARGO_PRIMARY_PACKAGE='1',PLUGIN_ARGS='{"write_to_cwd":false,"file":null}',
           RV_CLAIMS='1',RV3_CHECKS='1' if a.checks else '0',RV3_STRICT='1',RUSTVIZ_DEBUG='1',
           CARGO_CRATE_NAME='user_code',CARGO_PKG_NAME='user-code',
           LD_LIBRARY_PATH=str(tc/'lib'),DYLD_LIBRARY_PATH=str(tc/'lib'))
programs={}
for sub in [a.suite,a.readers]:
    if sub is None:continue
    for src in sorted(sub.rglob('*.rs')):
        key=src.relative_to(sub).with_suffix('').as_posix()
        if re.search(a.only,key):
            tag=key.replace('/','__')
            assert tag not in programs,tag
            programs[tag]=src.resolve()
def write(tag,doc):
    dst=d/'pages'/(tag+'.json.gz')
    pending=dst.with_suffix('.writing')
    pending.write_bytes(gzip.compress(json.dumps(doc,ensure_ascii=False,separators=(',',':')).encode(),compresslevel=1,mtime=0))
    pending.replace(dst)
def one(pair):
    tag,src=pair
    dst=d/'pages'/(tag+'.json.gz')
    try:
        if dst.is_file(): data=json.loads(gzip.decompress(dst.read_bytes()))
        else:
            with tempfile.TemporaryDirectory() as tmp:
                flags=[f'--edition=2024','--crate-name=user_code','--crate-type=lib','--emit=metadata',
                       f'--sysroot={tc}',f'--out-dir={tmp}',str(src)]
                r=procs.run([str(a.driver.resolve()),*flags],tmp,{**env,'CARGO_MANIFEST_DIR':tmp},90)
            if r['code']:
                (d/'errors'/(tag+'.txt')).write_text(r['err'])
                return [tag,'compiler',first_error(r['err'])]
            data=json.loads(r['out'])
            write(tag,data)
        for panel in ('code_panel','timeline_panel'):
            tree=ET.fromstring(data[panel])
        claims=data.get('claims',{})
        stats=collections.Counter()
        if a.checks:assert 'marks' in data['checks']
        for el in tree.iter():
            k=el.get('data-rv-kind')
            if not k:continue
            stats[k]+=1
            texts=claims.get(el.get('data-rv-id'),[])
            if not texts:stats[k+'.no-claim']+=1
            if k in ('line','branch_line'):
                if len(texts)!=1:stats['5.states']+=1
                if any(t.get('when') for t in texts):stats['5.prefix']+=1
        if data.get('notes') or data.get('warnings'):return [tag,'notice',data.get('notes',[])+data.get('warnings',[]),stats]
        return [tag,'ok',stats]
    except Exception as ex:
        return [tag,'failed',str(ex)]
for folder in ['errors','pages']:(d/folder).mkdir(exist_ok=True,parents=True)
(d/'sources.json').write_text(json.dumps({k:str(p) for k,p in programs.items()},sort_keys=True,indent=2)+'\n')
start=time.monotonic()
statuses=collections.Counter()
counts=collections.Counter()
errors={}
with ThreadPoolExecutor(max_workers=int(os.environ['STEVEDORE_THREADS'])) as pool, (d/'files.jsonl').open('w') as f:
    for index,entry in enumerate(pool.map(one,programs.items()),1):
        name,status,*items=entry
        print(json.dumps(entry,sort_keys=True),file=f,flush=True)
        statuses[status]+=1
        if status!='ok':errors[name]=items[0]
        if status in ('ok','notice'):counts.update(items[-1])
        if index%500==0 or index==len(programs): print(index,dict(statuses),round(time.monotonic()-start,2),flush=True)
(d/'summary.json').write_text(json.dumps(dict(programs=len(programs),statuses=statuses,counts=counts,problems=errors),sort_keys=True,indent=2)+'\n')
print(dict(counts))
if any(k not in ('ok','notice') for k in statuses):sys.exit(1)
