"""Check parameters bound more than once in rustc's raw input.

A generated outer function passes a parameter into the future. On entry
to its body that field becomes a local under the same source identifier.
The parameter has only one column and the incoming arrow must reach it.
"""
from pathlib import Path
from collections import defaultdict,Counter
from concurrent.futures import ProcessPoolExecutor
import os, json, sys, gzip


def shape(p):
    return p['local'],repr(p['projection'])


def root(i):
    return dict(local=i,projection=[])


def stores(b,src,target,op):
    writers={tuple(e['at']) for e in b['events'] if e['k']=='Assignment' and
             e['op']==op and e.get('place')==target}
    return [e for e in b['events'] if e['k'] in ('Move','Copy') and
            e.get('place')==src and tuple(e['at']) in writers]


def details(outer,inner,source,field,binding):
    giving=stores(outer,source,root(0),'Aggregate')
    taking=stores(inner,field,binding,'Use')
    if len(giving)!=1 or len(taking)!=1:return
    copied=giving[0]
    if field!=dict(local=1,projection=[dict(field=copied['ordinal'])]):return
    if copied['k']!=taking[0]['k']:return
    return [copied,taking[0]]


def drawn(q,keys):
    headers=[]
    arrows=[]
    marks=q['checks']['marks']
    for mid,i in marks['elements']:
        m=marks['list'][i]
        for prop in ['on','to']:
            if not isinstance(m.get(prop),dict):continue
            c=m[prop].get('Column')
            if not c:continue
            for p in c['places']:
                identity=(c['body'],*shape(p))
                if identity not in keys:continue
                if m['kind']=='Header':
                    headers.append([mid,keys.index(identity)])
                if m['kind']=='Arrow' and prop=='to' and any('Passed' in r['claim'] for r in q['claims'][mid]):
                    arrows.append([mid,keys.index(identity)])
    return headers,arrows


def one(pair):
    old,now,k,file=pair
    src=Path(file).read_bytes()
    q=json.load(gzip.open(now/'pages'/(k+'.json.gz')))
    args=defaultdict(list)
    locals=defaultdict(list)
    captures=defaultdict(list)
    for b in q['checks']['rustc']:
        for i,v in enumerate(b['vars']):
            for n in v.get('names',[]):
                span=tuple(n['source']['span'])
                start,end=span
                token=n['name'].encode()
                if src[start:end].endswith(token):span=(end-len(token),end)
                key=(span,n['name'])
                if v['arg'] and i==1 and b['kind']=='Closure' and n['place']['projection']:
                    captures[key].append((b,n['place']))
                elif v['user'] and n['place']==root(i):
                    (args if v['arg'] else locals)[key].append((b,n['place']))
    for key in args.keys() & captures.keys() & locals.keys():
        for outer,source in args[key]:
            for inner,field in captures[key]:
                if inner['body']==outer['body']:continue
                for home,dest in locals[key]:
                    if home['body']!=inner['body']:continue
                    a,z=key[0]
                    trace=details(outer,inner,source,field,dest)
                    assert trace and key[1] in src[a:z].decode(),(key,k)
                    controls=[details(outer,inner,source,root(1),dest),
                              details(outer,inner,source,field,root(0)),
                              details(outer,inner,root(0),field,dest)]
                    assert not any(controls)
                    keys=[(b['body'],*shape(p)) for b,p in ((outer,source),(inner,field),(inner,dest))]
                    before=json.load(gzip.open(old/'pages'/(k+'.json.gz')))
                    yield dict(file=k,key=key,keys=keys,trace=trace,rejected=len(controls),
                               before=drawn(before,keys),now=drawn(q,keys))


def run(pair):
    return list(one(pair))


if __name__=='__main__':
    old,now=map(Path,sys.argv[1:3])
    files=json.load(open(now/'sources.json'))
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        records=[row for rows in pool.map(run,((old,now,k,p) for k,p in sorted(files.items())),chunksize=8)
                 for row in rows]
    def tags(when):
        return Counter((tuple(i for _,i in r[when][0]),tuple(i for _,i in r[when][1])) for r in records)
    print(now.name,'parameters at one span',len(records),'in',len({v['file'] for v in records}),
          'control changes caught',sum(r['rejected']for r in records),tags('before'),'->',tags('now'))
    (now/'forwarded.json').write_text(json.dumps(records,indent=2)+'\n')
    assert all([i for _,i in r['now'][0]]==[2] and [i for _,i in r['now'][1]]==[2] for r in records)
