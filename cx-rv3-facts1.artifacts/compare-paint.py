"""Compare both SVGs, preserving shape, placement and privilege data.
Rows are old/new by element order. Track SVG grouping and reordering as well as shape counts.
Use default render sets as well: no ignored attributes for the byte check.
"""
from read import *
import itertools,multiprocessing,re
from concurrent.futures import ProcessPoolExecutor

B=Path(os.environ["RUNDIR"])/'big'
def attributes(n):
    d=dict(n.attrib)
    for k in ('data-tooltip-text','data-tooltip-brief','data-rv-proofs'):
        d.pop(k,None)
    if 'class' in d:
        d["class"]=" ".join(x for x in d["class"].split() if x not in ('tooltip-trigger','fn-trigger'))
        if not d['class']:del d['class']
    return d

def check(job):
    old,new,part=job
    l,r=get(B/old/part),get(B/new/part)
    if "error" in l or "error" in r:
        if not (l==r and old.startswith('off-') and l["error"]==101
                and str(part) in {"shapes/cr_p06_async.rs.z","shapes/cr_p09_user_macro.rs.z"}
                and l["stderr"].startswith("error: rustviz: unsupported:")):
            raise ValueError(("render failed or changed",old,new,part,l.get('error'),r.get('error')))
        return (old,new,str(part)[:-2],None,[])
    out=[]
    differs=False
    for panel in ("timeline_panel","code_panel"):
        if l[panel]==r[panel]:continue
        differs=True
        left,right=ET.fromstring(l[panel]),ET.fromstring(r[panel])
        def index(svg):
            by={}
            count=collections.Counter()
            other=collections.Counter()
            for e in svg.iter():
                at=attributes(e)
                if not e.get("data-rv-id"):
                    other[(e.tag,tuple(sorted(at.items())),(e.text or "").strip())]+=1
                else:
                    k=(e.tag,*(e.get(x) for x in ("data-rv-var","data-rv-line","data-rv-line-end","data-rv-kind","data-rv-leg","data-rv-part")))
                    if e.get("data-rv-state") is None:
                        k=(*k,e.get("data-rv-id"))
                    count[k]+=1
                    by[k,count[k]]=e
            return by,other
        a1,o1=index(left)
        a2,o2=index(right)
        if o1!=o2:
            out.append([panel,"groups and children","","",{"removed":list((o1-o2).items()),"added":list((o2-o1).items())}])
        if list(a1)!=list(a2):
            # Retain old and new order of the affected sequence.
            seq=[(a1.get(k,a2.get(k)).get("data-rv-id"),a1.get(j,a2.get(j)).get("data-rv-id")) for k,j in zip(a1,a2) if k!=j]
            out.append([panel,"mark order","","",{"old,new":seq,"counts":[len(a1),len(a2)]}])
        for k in dict.fromkeys([*a1,*a2]):
            a,b=a1.get(k),a2.get(k)
            if a is None or b is None:
                out.append([panel,"missing or new mark","","",{"ids":[a.get("data-rv-id") if a is not None else None,b.get("data-rv-id") if b is not None else None]}])
                continue
            x,y=attributes(a),attributes(b)
            delta={k:(x.get(k),y.get(k)) for k in sorted(x.keys() | y.keys()) if x.get(k)!=y.get(k)}
            if (a.text,a.tail)!=(b.text,b.tail):
                delta["text-content"]=((a.text,a.tail),(b.text,b.tail))
            if delta:
                out.append([panel,a.get("data-rv-id"),a.get("data-rv-leg",""),a.get("data-rv-rule",""),delta])
    return (old,new,str(part)[:-2],differs,out)

if __name__=="__main__":
    tag,*args=sys.argv[1:]
    assert not len(args)%2
    jobs=[]
    for old,new in zip(args[::2],args[1::2]):
        parts=sorted(f.relative_to(B/old) for f in files(old))
        assert parts and parts==sorted(f.relative_to(B/new) for f in files(new)),(old,new)
        jobs.extend((old,new,p) for p in parts)
    c=collections.defaultdict(collections.Counter)
    with ProcessPoolExecutor(int(os.getenv("JOBS",4)),mp_context=multiprocessing.get_context("fork")) as pool, (B/(tag+".jsonl")).open('w') as log:
        for old,new,name,diff,changes in pool.map(check,jobs,chunksize=2):
            group=name.split('/')[0]
            group=group if group in ('book','combos','generated') else 'corpus'
            if name.startswith('generated/') and not name.startswith('generated/seed'):group='focused'
            counts=c[group];counts['files']+=1
            if diff is None:
                counts["identical_unsupported"]+=1
                continue
            counts["rendered"]+=1
            counts['any']+=diff
            counts['paint']+=bool(changes)
            counts['elements']+=len(changes)
            if changes or (diff and old.startswith("off-")):
                print(json.dumps([old,new,name,changes],ensure_ascii=False),file=log,flush=True)
    for k,n in sorted(c.items()):print(k,n)
