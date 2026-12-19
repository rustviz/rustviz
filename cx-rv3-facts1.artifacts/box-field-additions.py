"""List every newly voiced occurrence, with an independent binding, field
path and MIR cuts. Use component-delta.py --inventory as the selection.
"""
from observe_case import *
import rv3_strokes as st,rv3_cuts as cuts
import csv, collections,json,subprocess
probe="--probe" in sys.argv
rb.sysroot=subprocess.check_output(["rustc","--print","sysroot"],text=True).strip()
data = collections.defaultdict(dict)
for row in csv.DictReader(open(sys.argv[2]),delimiter='\t'):
    if row['old']: continue
    data[row['file']].setdefault(row['mark'],{})[row['style']]=row
counts=Counter()
for name,items in data.items():
    v=base/sys.argv[1]
    d=rb.Drawing(v,v/(name+'.z'))
    comp=cuts.load(base/'inspect',d.source,d.bodies)
    by={m.id:m for m,e in d.strokes}
    counts["programs"]+=1
    for mark,styles in items.items():
        assert set(styles)=={'explain','brief'}
        m=by[mark]
        assert list(m.words)==[styles[s]['new']for s in ['explain','brief']]
        b=m.binding or st.actual_binding(d,m,comp)
        if not m.binding: m=replace(m,binding=b)
        f=comp[b.body]
        reader=st.Cuts(d,b.body,f)
        d.legs.update({(b.body,x):l for x,l in f.legs.items()})
        p=reader.identity(m)
        method,pts=reader.points(m)
        preds=[reader.predict(p,*item)for item in pts]
        q=next((p[:i] for i in range(len(p),0,-1) if p[:i] in f.places),None)
        sig=[q,method,preds]
        typ=d.bodies[b.body]["vars"][b.local]["ty"]
        evidence=dict(file=name,mark=mark,column=m.column,body=b.body,local=b.local,ty=typ,definition=(b.start,b.stop),projection=p,method=method,points=pts,closest=q,states=preds,hit=m.hit,words=m.words)
        if probe:
            attempts={line:d.probe(replace(m,line=line),b,m.column) for line in range(m.line,m.end)}
            evidence["resolved_edits"]=attempts
            counts.update(attempts.values())
            if "ok" in attempts.values():counts['tested']+=1
            for line,answer in attempts.items():
                if answer in ("ok","no-gap"):continue
                counts["review"]+=1
                print('REVIEW',name,mark,line,answer,file=sys.stderr)
        print(json.dumps(evidence,ensure_ascii=False))
        counts['added']+=1
        counts['reachable']+=bool(m.hit)
        counts['samples']+=len(pts)
        counts['exact' if p==q else 'parent']+=1
        counts['/'.join(sorted(set(preds))) or 'absent']+=1
        if not (pts and p and '*' in p and q and all(status in ('full','partial')for status in preds)):
            counts['review']+=1
            print('REVIEW',name,mark,typ,p,sig,file=sys.stderr)
print(dict(counts),file=sys.stderr)
assert counts['added'] and counts['added']==counts['reachable'] and not counts['review']
