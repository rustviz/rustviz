"""Inspect every changed ordering in a paired browser run. Recover
occurrences from the full permutation checked by binding68-delta.
The edges and statements here come from rustc -Zdump-mir=nll, not
the product's control-flow graph. This is a differential review;
the independent coverage reader never reads these proof IDs.
"""
from read import *
from collections import Counter,defaultdict
import re,runpy,itertools
from functools import lru_cache
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ["RUNDIR"])/'big'
M=runpy.run_path(str(Path(__file__).with_name('order67-mir.py')))
label=M['label']
bb=M['D']['bb']
tag=sys.argv[1]

@lru_cache(6)
def body(file,owner):
    raw,d=M['fetch'](dict(file=file,body=owner),tag)
    next_=M['successors'](d)
    return d,next_

def stamp(p):
    a=p['witness']
    if p.get('last_read')and 'Reborrow' in p['fact'].get('boundary',{}):
        return bb(p['last_read']),None,'reborrow'
    if a.startswith("Point(At("):
        return bb(a[9:-2]),None,'point'
    if a.startswith("Edge("):
        u,v=a[5:-1].split(', ')
        return bb(u),bb(v),'edge'
    return None,None,a

def on_run(edges,u,v):
    run=[]
    while u not in run:
        run.append(u)
        if u==v:return run
        q=edges.get(u,())
        if len(q)!=1:break
        u=q[0]
    return []

def compare(file,x,y):
    assert x['body']==y['body']
    d,edges=body(file,x['body'])
    (u,v,method),(a,z,other)=map(stamp,(x,y))
    code={}
    for start,stop in ((u,v),(a,z)):
        if not start:continue
        code[label(start)]=d.code[start]
        if stop:
            assert stop in edges[start],(file,start,stop,edges[start],d.code[start])
            code[label(stop)]=d.code[stop]
    if not u or not a:return 'no position',code,[]
    if u==a:
        if not v and z:
            return "instruction then edge",code,[]
        if v and not z:
            return "edge then instruction",code,[]
        return 'same instruction' if v==z else 'split',code,[]
    if route:=on_run(edges,u,a):
        return "linear",code,route
    if route:=on_run(edges,a,u):
        return "reversed",code,route
    before=M['path'](edges,u,a)
    after=M['path'](edges,a,u)
    if before and not after:
        if M['same_visit'](edges,u,a):
            return 'every incoming path',code,before
        return 'one direction',code,before
    if after and not before:return "opposite direction",code,after
    return ("cycle" if after else "separate"),code,before

def inspect(item):
    file,rows=item
    root={'generated':'generated-','examples':'examples-'}.get(rows[0]['suite'],'')+tag
    raw=get(B/root/(file+'.z'))
    z=raw['audit']['records']
    prior={x['current']:x['prior'] for x in rows if x['reason']=='reordered proof'}
    assert set(prior)==set(prior.values())
    nodes={z[i]['node'] for i in prior}
    nodes.update(z[x['issue']]['node'] for x in rows if x['reason']=='change insertion')
    all_=defaultdict(list)
    for j,q in enumerate(z):
        assert q['id']==j
        if q['panel']=='timeline'and q['node']in nodes:
            all_[q['node']].append(q)
    def check(x,y,context):
        reason,code,route=compare(file,x,y)
        return dict(file=file,owner=x['body'],context=context,reason=reason,code=code,
                    mark=x['mark'],other=y['mark'],before=x['id'],after=y['id'],
                    left=x['fact']['kind'],right=y['fact']['kind'],
                    prior=[prior.get(r['id'],r['id'])for r in (x,y)],
                    start=x['witness'],stop=y['witness'],route=route,
                    words=[r["brief"]for r in(x,y)])
    out=[]
    for q in all_.values():
        for x,y in itertools.combinations(q,2):
            if prior.get(x['id'],x['id'])>prior.get(y['id'],y['id']):
                out.append(check(x,y,'dot'))
    for x in rows:
        if x['reason']!='change insertion':continue
        call=z[x['issue']]
        out.append(check(call,z[x['release']],'call and end'))
        target=z[x['new_positions'][0][0]]
        if target['id']!=x['release']:out.append(check(call,target,'call and effect'))
        if x['new_positions'][-1][1]:
            relay=all_[call['node']][-1]
            u=bb(relay['route'][-1])
            wrapper=dict(relay,witness="Point(At("+label(u)+"))")
            out.append(check(z[x['release']],wrapper,'transfer after return'))
    return out

if __name__=='__main__':
    groups=defaultdict(list)
    for x in map(json.loads,open(B/(tag+'-delta70.jsonl'))):
        if x['reason']in ('reordered proof','change insertion'):
            groups[x['program']].append(x)
    counts=defaultdict(Counter)
    with ProcessPoolExecutor(int(os.getenv('JOBS',3))) as pool:
        for items in pool.map(inspect,groups.items(),chunksize=3):
            for x in items:
                counts[x['context']][x['reason']]+=1
                print(json.dumps(x,ensure_ascii=False))
    print(len(groups),dict(counts),file=sys.stderr)
