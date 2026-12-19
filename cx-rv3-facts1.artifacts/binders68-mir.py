"""Trace reference definitions and same-mark uses in a fresh rustc NLL dump.

This is an independent ordering diagnostic. The producer records nominate
the two fragments but do not establish their chronology or visibility.
Preserve ambiguous branches, loops and repeated readings explicitly.
"""
from read import *
import runpy,re
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from functools import lru_cache
D=runpy.run_path(str(Path(__file__).with_name("order67-mir.py")))
B=D["B"]
tag=sys.argv[1]

@lru_cache(8)
def data(file,body):
    row={"file":file,"body":body}
    b,f=D['fetch'](row,tag)
    return f,D['successors'](f)

@lru_cache(4)
def hits(file):
    root=D['D']['locate'](file,tag).relative_to(B).parts[0]
    return get(B/("hit-"+root)/(file+".z"))["list"]

def position(words,items,j,style):
    phrase=items[j][style]
    if not phrase:return None
    places=[m.start() for m in re.finditer(re.escape(phrase),words)]
    ids=[k for k,r in enumerate(items) if r[style]==phrase]
    if len(places)!=len(ids):return None
    return places[ids.index(j)],len(ids)

def case(x,i,j):
    seq=x['records']
    u,v=seq[i],seq[j]
    f,edges=data(x['file'],x['body'])
    at,store=map(D['location'],(u,v))
    forward=D['path'](edges,store,at)
    back=D['path'](edges,at,store)
    if at==store:
        order='same point'
    elif forward and back:
        earlier=D['same_visit'](edges,at,store)
        later=D['same_visit'](edges,store,at)
        order='loop either' if earlier==later else 'use first' if earlier else 'store first'
    elif forward:order='store first'
    elif back:order='use first'
    else:order='separate arms'
    col=x['local']
    quoted={D["label"](q):f.code[q] for q in (at,store)}
    explicit=bool(re.match('_'+str(col)+r' = ',f.code[store]))
    pairs=[]
    matching=[(k,y)for k,y in hits(x["file"]) if y['id']==x['mark'] and y.get("hit")]
    for k,y in matching:
        for n,s in enumerate(('explain','brief')):
            phrases=y["words"][n]
            p,q=position(phrases,seq,i,s),position(phrases,seq,j,s)
            if not p or not q or p[0]==q[0]:
                status='unresolved'
            elif order in ('store first','use first'):
                status='confirmed' if (p[0]<q[0])==(order=='use first') else 'reverse'
            else:
                status=order
            pairs.append(dict(target=k,style=s,status=status,use=p,store=q,words=phrases))
    return dict(file=x['file'],body=x['body'],local=col,mark=x['mark'],use=u["witness"],store=v['witness'],
                facts=[u['fact']['kind'],v['fact']['kind']],use_first_in_plan=i<j,order=order,mir=quoted,
                explicit=explicit,use_id=u['id'],store_id=v['id'],same_block=at[0]==store[0],
                forward=[D['label'](q)for q in forward],back=[D['label'](q)for q in back],hits=pairs)

def inspect(x):
    return [case(x,x['use'],j) for j in x['bindings']]

if __name__=="__main__":
    c=Counter()
    allrows=list(map(json.loads,open(B/(tag+"-binders68.jsonl"))))
    files=set()
    with ProcessPoolExecutor(int(os.environ.get('JOBS',3)))as pool:
        for group in pool.map(inspect,allrows,chunksize=5):
            for x in group:
                files.add(x['file'])
                c['pairs']+=1
                c[x['order']]+=1
                if not x['explicit']:c['store is not an explicit local assignment']+=1
                if len(x["hits"])!=2:c["not two styles"]+=1
                for p in x['hits']:
                    c['style '+p['status']]+=1
                    if any(p[k] and p[k][1]>1 for k in ('use','store')):c['style with repeated words']+=1
                if x['order'] in ('store first','use first') and x['use_first_in_plan']!=(x['order']=='use first'):
                    c['reverse in plan']+=1
                print(json.dumps(x,ensure_ascii=False))
    print(len(files),"programs",len(allrows),"use records",c,file=sys.stderr)
    assert files
    if "strict" in sys.argv[2:]:
        assert c["style reverse"]==c["reverse in plan"]==0,c
