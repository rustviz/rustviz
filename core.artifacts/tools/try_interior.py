"""Compile a statement in every place the rendered page calls an expression interior."""
import gzip,json,os,sys,tempfile,importlib.util,xml.etree.ElementTree as ET
from collections import Counter,defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

root,ask,cache=map(Path,sys.argv[1:4])
workers=int(os.environ['STEVEDORE_THREADS'])
sys.argv=[str(ask),'.',str(cache),str(workers)]
spec=importlib.util.spec_from_file_location('probe',ask)
probe=importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)
sources=json.loads((root/'sources.json').read_bytes())

def find(p):
    name,status,stats=p
    if not stats.get('line.no-claim',0)+stats.get('branch_line.no-claim',0):return []
    doc=json.loads(gzip.decompress((root/'pages'/(name+'.json.gz')).read_bytes()))
    m=doc['checks']['marks'];ids=dict(m['elements'])
    rows=defaultdict(list)
    for node in ET.fromstring(doc['timeline_panel']).iter():
        if node.get('data-rv-kind') not in ('line','branch_line'):continue
        key=node.get('data-rv-id')
        if doc['claims'][key]:continue
        [(body,part)]=m['list'][ids[key]]['reason']['parts']
        [cause]=part['causes']
        limits=cause['data']['State']['Inside']
        for row in range(limits['above']+1,limits['below']+1):rows[row].append([body,key])
    return [[name,row,marks] for row,marks in sorted(rows.items())]

def check(trial):
    name,row,marks=trial
    lines=Path(sources[name]).read_text().rstrip('\n').split('\n')
    if (name,row) in saved:
        return [*trial,*saved[name,row]]
    with tempfile.TemporaryDirectory() as work:
        ok,msgs=probe.rustc(work,probe.put(lines,row-1,'let () = __here();'))
    result=[ok,any(probe.code(m)=='unreachable_code' for m in msgs),
            next((m['message']for m in msgs if m.get('level')=='error'),None)]
    return [*trial,*result]

if __name__=='__main__':
    saved={}
    if cache.is_file():
        for row in map(json.loads,cache.read_text().splitlines()):
            saved[tuple(row[:2])]=row[2:]
    trials=[t for p in map(json.loads,(root/'files.jsonl').read_text().splitlines()) for t in find(p)]
    total=Counter();programs=defaultdict(set);examples={}
    with (root/'interior-probes.jsonl').open('w') as f,cache.open('a') as proof,ThreadPoolExecutor(workers) as pool:
        for result in pool.map(check,trials):
            name,row,marks,ok,never,msg=result
            kind=('accepted, unreachable' if never else 'accepted') if ok else 'refused'
            print(json.dumps(result,ensure_ascii=False),file=f)
            if (name,row) not in saved:print(json.dumps([name,row,ok,never,msg]),file=proof)
            total[kind]+=1;programs[kind].add(name)
            examples.setdefault(kind,result)
    stats={k:[v,len(programs[k])] for k,v in total.items()}
    (root/'interior-probes.json').write_text(json.dumps(dict(cases=stats,examples=examples),indent=2)+'\n')
    print(root.name,'rustc probes inside blank sections, rows/programs',', '.join(f'{k} {n}/{p}'for k,(n,p)in stats.items()))
