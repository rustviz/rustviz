"""Collect standalone NLL dumps for programs selected by the two order scans.
Keep them separate from the product, rustc export, ledger and inferred word links.
Deduplicate the compiler runs by source bytes, not by name alone.
"""
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
import os,json,hashlib,re,zlib,sys,subprocess,tempfile
from pathlib import Path
R=Path(os.environ['RUNDIR'])
B=R/'big'
dest=B/'interval-dumps'
dest.mkdir(exist_ok=True)
version=subprocess.check_output(['rustc','-vV'])

def source(name):
    if name.startswith('generated/'):
        options=[B/set_name/Path(name).name for set_name in ('examples','generated')]
        src,=[f for f in options if f.is_file()]
        return src
    if name.startswith('combos/'):
        return R/'dirs/task/ref/combos/programs'/Path(name).name
    return Path('rustviz-plugin/tests')/name

def key(name):
    return hashlib.sha256(version+source(name).read_bytes()).hexdigest()

def load(name):
    return json.loads(zlib.decompress((dest/(key(name)+'.z')).read_bytes()))

def run(entry):
    digest,name=entry
    output=dest/(digest+'.z')
    if not output.exists():
        with tempfile.TemporaryDirectory(dir=R/'tmp') as tmp:
            p=Path(tmp)
            src=source(name).resolve()
            cmd=['rustc','--crate-type=lib','--crate-name=user_code','--edition=2024','--emit=mir',
                 '-Awarnings','-Zmir-include-spans=yes','-Zdump-mir=nll',
                 '-Zdump-mir-exclude-pass-number','-Zdump-mir-dir=.',str(src)]
            result=subprocess.run(cmd,cwd=p,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
            if result.returncode:
                return digest,name,result.stderr.decode()[:380]
            text={}
            for f in p.glob('*.nll.0.mir'):
                content=f.read_text()
                k=f.name.removeprefix('user_code.').removesuffix('.nll.0.mir')
                text[k]=content
            if not text:return digest,name,"absent NLL"
            output.write_bytes(zlib.compress(json.dumps(text).encode(),2))
    return digest,name,None

if __name__=='__main__':
    files=defaultdict(set)
    for f in sys.argv[1:]:
        for row in map(json.loads,open(B/f)):
            name=row.get('file')or row['program']
            files[key(name)].add(name)
    print('selected',sum(map(len,files.values())),'digests',len(files),flush=True)
    failures=0
    with ProcessPoolExecutor(int(os.getenv('JOBS',3)))as p:
        for n,(h,name,error)in enumerate(p.map(run,[(k,sorted(v)[0])for k,v in sorted(files.items())],chunksize=3),1):
            if error is not None:
                failures+=1
                print('failed',name,error,flush=True)
            elif n%250==0:print('read',n,flush=True)
    print('done',len(files),'failed',failures)
    raise SystemExit(bool(failures))
