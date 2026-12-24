"""Which function received an accepted insertion next to a silent line?"""
import sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).parent))
import json,tempfile,gzip,re
from collections import Counter,defaultdict
from concurrent.futures import ThreadPoolExecutor
from try_interior import root,workers,probe,sources

def identify(trial):
    name,row,marks,_,unreachable,_=trial
    lines=Path(sources[name]).read_text().rstrip('\n').split('\n')
    with tempfile.TemporaryDirectory() as work:
        ok,msgs=probe.rustc(work,probe.put(lines,row-1,'let () = __here();'),'-Zdump-mir=built',f'-Zdump-mir-dir={work}/mir')
        assert ok
        seen=[]
        for f in Path(work,'mir').glob('*.mir'):
            s=f.read_text()
            if '= __here()'in s:seen.append(re.match(r'// MIR for `(.+?)` after built',s).group(1))
    page=json.load(gzip.open(root/'pages'/(name+'.json.gz')))
    ids={b['body']:b['name'] for b in page['checks']['rustc']}
    # A MIR comment can use the span of an impl where the exported
    # name has the implementing type. Require a unique method path
    # including every closure index, among the same file's bodies.
    def resolve(name):
        if name in ids.values():return name
        a=re.fullmatch(r'<impl at <anon>:[^>]+>(::.+)',name)
        if a:
            matches=[v for v in ids.values() if v.endswith(a[1])]
            if len(matches)==1:return matches[0]
        return name
    seen=[resolve(name) for name in seen]
    original={ids[b]for b,_ in marks}
    if not seen:kind='not in MIR'
    elif original.intersection(seen):
        kind='same function'+(' unreachable' if unreachable else '')
    elif all(b in ids.values() for b in seen):kind='another body'
    else:kind='unclassified body'
    return [kind,name,row,sorted(original),seen,marks]

if __name__=='__main__':
    trials=[t for t in map(json.loads,(root/'interior-probes.jsonl').read_text().splitlines()) if t[3]]
    total=Counter();programs=defaultdict(set);examples={}
    with (root/'interior-bodies.jsonl').open('w') as f,ThreadPoolExecutor(workers) as pool:
        for result in pool.map(identify,trials):
            k,name=result[:2]
            print(json.dumps(result,ensure_ascii=False),file=f)
            total[k]+=1;programs[k].add(name)
            examples.setdefault(k,result)
    stats={k:[v,len(programs[k])] for k,v in total.items()}
    (root/'interior-bodies.json').write_text(json.dumps(dict(cases=stats,examples=examples),indent=2)+'\n')
    print(root.name,'accepted insertion in MIR rows/programs',', '.join(f'{k} {n}/{p}' for k,(n,p)in stats.items()))
