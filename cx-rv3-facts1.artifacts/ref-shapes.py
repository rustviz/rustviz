"""Locate reborrows into named references using MIR, without reading V2 output."""
from pathlib import Path
from collections import Counter,defaultdict
import csv,os,json,zlib,multiprocessing,sys
from concurrent.futures import ProcessPoolExecutor
base=Path(os.environ['RUNDIR'])/'big'
def loc(pt):return 'bb%d[%d]'%tuple(pt)
def scan(file):
    root,path=file
    name=str(path.relative_to(root))[:-6]
    out=[]
    for line in zlib.decompress(path.read_bytes()).splitlines():
        b=json.loads(line);events=b['events'];v=b['vars'];g=b['blocks']
        def normal(e):return e.get('at') and g[e['at'][0]]['real'] and not g[e['at'][0]]['cleanup']
        def named(i):
            return next((d['name'] for d in v[i].get("names",[]) if not d["place"]["projection"]),None)
        writers=defaultdict(list)
        borrowers={}
        ends=defaultdict(list)
        for i,e in enumerate(events):
            if not normal(e):continue
            k=e['k']
            if k in ('CallResult','Assignment') and not e['place']['projection']:
                writers[e['place']['local']].append((i,e))
            if k=='Borrow':borrowers[tuple(e['at'])]=e
            if k=='LoanEnd' and e['loan'] is not None and not e.get('imaginary') and not g[e["successor"][0]]['cleanup']:
                ends[e['loan']].append((i,e))
        for i,e in enumerate(events):
            if e['k']!='Borrow' or not normal(e) or e['place']['projection']!=['deref'] or e['store']['projection']:continue
            l=e['place']['local'];dest=e['store']['local']
            if not v[l]['ref'] or named(l)or not l or not named(dest):continue
            site=b['sites'][loc(e['at'])]
            origins=writers[l]
            info=[]
            for j,a in origins:
                x=borrowers.get(tuple(a['at']))
                if x:
                    how='Shared'if x['kind']=='Shared'else 'Mut'
                    u=x['place']['local']
                    what=(named(u) or '_'+str(u))+str(x['place']['projection']or '')
                    info.append((how,what,j,x['loan'],loc(a['at']),b['sites'][loc(a['at'])]['span']==site['span']))
                else:
                    info.append((a.get('callee') or a['op'],'',j,None,loc(a['at']),False))
            limit=[]
            if e['loan'] is not None:
                for j,y in ends[e['loan']]:
                    why='region'if [y['successor'],e['loan']] in b['region_exits'] else 'kill'
                    limit.append((j,why,loc(y['at']),loc(y['successor']),b['sites'][loc(y['at'])]['line']))
            out.append([name,b['body'],i,site['line'],l,dest,named(dest),e['kind'],e['loan'],loc(e['at']),len(info),
                        ','.join(sorted({r[0]for r in info})),str(info),','.join(t[1]for t in limit) or '-',str(limit),
                        site['macros'],v[l]['ty'],v[dest]['ty']])
    return out
if __name__=='__main__':
    counts=Counter();w=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
    allfiles=[(base/tag,f)for tag in sys.argv[1:] for f in sorted((base/tag).rglob('*.rs.rustc'))]
    with ProcessPoolExecutor(int(os.environ.get("JOBS",3)),mp_context=multiprocessing.get_context("fork"))as pool:
        for rows in pool.map(scan,allfiles,chunksize=9):
            for r in rows:
                w.writerow(r)
                counts[r[7],r[10],r[11],r[13]]+=1
    print(len(allfiles),"programs",sum(counts.values()),"reborrows",file=sys.stderr)
    for k,n in counts.most_common():print(n,*k,sep="\t",file=sys.stderr)
