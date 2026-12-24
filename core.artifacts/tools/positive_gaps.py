"""Compile each distinct insertion in a displayed line with a restriction.
Check the body with the compiler's marker call in built MIR.
"""
import gzip,importlib.util,json,os,re,sys,tempfile
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor,ProcessPoolExecutor
from collections import Counter,defaultdict

root,ask,cache=map(Path,sys.argv[1:4])
workers=int(os.environ['STEVEDORE_THREADS'])
original_argv=sys.argv
sys.argv=[str(ask),'.',str(cache),str(workers)]
spec=importlib.util.spec_from_file_location('probe',ask)
probe=importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)
sys.argv=original_argv
sources=json.loads((root/'sources.json').read_bytes())

def pieces(key):
    doc=json.loads(gzip.decompress((root/'pages'/(key+'.json.gz')).read_bytes()))
    m=doc['checks']['marks']
    bodies={b['body']:b['name'] for b in doc['checks']['rustc']}
    limits=[]
    for label,i in m['elements']:
        mark=m['list'][i]
        if not isinstance(mark['kind'],dict) or 'Line' not in mark['kind']:continue
        if not any('Borrowed' in x['claim'] or 'Guard' in x['claim'] or 'Reserved' in x['claim']
                   for x in doc['claims'][label]):continue
        body=mark['body']
        if body is None:continue
        a,b=mark['rows']
        limits.append((bodies[body],a,b,label))
    return key,set(bodies.values()),limits

def ask_one(args):
    key,row=args
    lines=Path(sources[key]).read_text().rstrip('\n').split('\n')
    if row>len(lines):return [key,row,'outside source',[]]
    try:
        with tempfile.TemporaryDirectory() as work:
            ok,msgs=probe.rustc(work,probe.put(lines,row-1,'let () = __here();'),'-Zdump-mir=built',f'-Zdump-mir-dir={work}/mir')
            seen=[]
            if ok:
                # -Zdump-mir=built also matches every pass on a function
                # named 'built'. Read the header of the requested pass.
                for f in Path(work,'mir').glob('*.built.after.mir'):
                    s=f.read_text()
                    if '= __here()'in s:
                        seen.append(re.match(r'// MIR for `(.+?)` after built',s).group(1))
                return [key,row,'accepted',seen]
            msg=next((m['message'] for m in msgs if m.get('level')=='error'),None)
            return [key,row,'refused',msg]
    except Exception as e:return [key,row,'compiler error',str(e)[:140]]

def resolve(name,bodies):
    if name in bodies:return name
    a=re.fullmatch(r'<impl at <anon>:[^>]+>(::.+)',name)
    if a:
        matches=[v for v in bodies if v.endswith(a[1])]
        if len(matches)==1:return matches[0]
    return name

if __name__=='__main__':
    answers={}
    if cache.exists():
        for k,r,why,msg in map(json.loads,cache.read_text().splitlines()):
            if why!='compiler error' or 'NoneType' not in str(msg):answers[k,r]=why,msg
    with ProcessPoolExecutor(workers) as pool:
        files=list(pool.map(pieces,sorted(sources),chunksize=6))
    trials=sorted({(k,r)for k,_,xs in files for _,a,b,_ in xs for r in range(a+1,b+1)})
    with ThreadPoolExecutor(workers) as pool,cache.open('a') as saved:
        for record in pool.map(ask_one,[x for x in trials if x not in answers]):
            k,r,why,msg=record
            answers[k,r]=why,msg
            print(json.dumps(record),file=saved)
    total=Counter();programs=defaultdict(set);examples={}
    with (root/'positive-probes.jsonl').open('w') as f:
        for k,bodies,spans in files:
            for fn,a,b,name in spans:
                reasons=[(r,*answers[k,r]) for r in range(a+1,b+1)]
                good=[r for r,why,msg in reasons if why=='accepted' and fn in {resolve(x,bodies)for x in msg}]
                if good:kind='same body'
                elif not reasons:kind='empty'
                elif any(q=='accepted' for _,q,_ in reasons):kind='unknown or different body'
                elif any(q!='refused' for _,q,_ in reasons):kind='probe failure'
                else:kind='refused'
                total[kind]+=1;programs[kind].add(k)
                x=[kind,k,fn,name,a,b,reasons]
                if not good:print(json.dumps(x,ensure_ascii=False),file=f)
                examples.setdefault(kind,x)
    stats={k:[v,len(programs[k])] for k,v in total.items()}
    (root/'positive-probes.json').write_text(json.dumps(dict(cases=stats,rows=len(trials),examples=examples),indent=2)+'\n')
    print(root.name,'compiled insertions on',len(trials),'rows with displayed limits, pieces/programs',', '.join(f'{k} {n}/{p}' for k,(n,p)in stats.items()))
