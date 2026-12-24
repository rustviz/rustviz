"""Cross-check both orderings and each individual alternative with rustc.

Start at every old gap where an apparently definite move has an
alternative path to a write or parameter. Compile both ways separately,
then as written and reversed. Do not execute the resulting programs.
"""
from collections import Counter,defaultdict
from pathlib import Path
import gzip,json,os,re,subprocess,sys

root=Path(sys.argv[1])
index=json.load(open(root/'sources.json'))
tests=defaultdict(set)
for why,k,b,mid,proof in map(json.loads,gzip.open(root/'after-events.jsonl.gz')):
    if why!='review moved join MovedOut':continue
    place,gap,origins,s=proof
    target=s['MovedOut']['whole']
    tests[k].add(target['var'])

out=[]
for k,names in sorted(tests.items()):
    original=Path(index[k]).read_text()
    stripped=re.compile(r'\(Some\((\w+)\),\s*None\)\s*\|\s*\(None,\s*Some\(\1\)\)')
    [match]=list(stripped.finditer(original))
    left,right=map(str.strip,match[0].split('|'))
    i=original.index('\n',match.end())+1
    at=original[:i].count('\n')+1
    [name]=names
    for pattern,code in [(match[0],'original'),(right+' | '+left,'reversed'),(left,'left'),(right,'right')]:
        for f in (0,1):
            use=f'let _ = &{name}.{f};'
            src=original[:match.start()]+pattern+original[match.end():i]+use+'\n'+original[i:]
            p=subprocess.run(['rustc','-','--edition=2024','--crate-type=lib','--emit=metadata',
                '-o',str(root/'order.rmeta'),'--error-format=json','-Awarnings'],
                text=True,input=src,timeout=60,capture_output=True)
            ds=[x for x in map(json.loads,p.stderr.splitlines()) if x.get('level')=='error' and x.get('code')]
            got=[(d['code']['code'],s['line_start'])for d in ds for s in d['spans'] if s['is_primary']]
            moved=code in ('original','reversed') or code==['left','right'][f]
            assert got==([('E0382',at)] if moved else []) and p.returncode==int(moved),(k,use,got,p.stderr[:360])
            out.append(dict(file=k,order=code,pattern=pattern,inserted=use,line=at,diagnostics=ds))
assert out
(root/'alternative-probes.json.gz').write_bytes(gzip.compress(json.dumps(out).encode(),mtime=0))
print('Matched alternatives',len(tests),'probes',len(out),Counter((r['order'],bool(r['diagnostics']))for r in out))
