"""Cross-check supplied event keys on this render. Save exact raw locations,
source, branch alternatives and the actual two pointer-reachable readings.
Also show related operations in the same expression or assignment.
"""
from observe_case import *
from rv3_paths import outcomes,loc
from collections import defaultdict
import csv,json,re
root=base/sys.argv[1]
files=defaultdict(dict)
for path in sys.argv[2:]:
    for row in csv.DictReader(Path(path).open(),delimiter='\t'):
        files[row['program'],int(row['body'])][int(row['index'])]=row
seen=Counter()
for (name,owner),rows in files.items():
    d=rb.Drawing(root,root/(name+".z"))
    b=Body(d,d.bodies[owner],list(pointer_targets(d)))
    ids={m.id:i for i,m in enumerate(d.marks)}
    targets=set()
    points=set()
    relevant=set()
    print("FILE",name,"body",owner,"keys",*sorted(rows))
    for i,row in rows.items():
        e=b.events[i]
        q=e["at"]
        assert row['point'].split('→')[0]==loc(q),(row['point'],q)
        if '→' in row['point']:
            assert row['point'].split('→')[1]==loc(e['successor'])
        points.add(tuple(q))
        relevant.add(b.site(i)['line'])
        for target in row["target"].split(" | "):
            if not target or target=="absent":continue
            num,mark=target.split(' ',1)
            assert mark in ids and d.marks[ids[mark]].hit,(name,num,mark)
            targets.add(ids[mark])
        seen["events"]+=1
    for n,e in enumerate(b.events):
        if n not in rows and tuple(e['at']) not in points and (b.site(n)['line'] not in relevant
            or e["k"] not in ('Assignment','Borrow','Move','Copy','CallResult','DropSite','LoanEnd','Reservation','Activation','ReferenceLastUse')):continue
        q=e["at"]
        place=e.get('place',{})
        p=str(place.get('local','?'))+''.join(str(a) for a in place.get("projection",[]))
        site=b.site(n)
        print("E" if n in rows else "R",n,loc(q),e["k"],p,b.source(n).replace('\n',' ')[:90],
              {k:e[k] for k in ('ordinal','loan','region','op','store','kind','successor')if e.get(k) is not None},outcomes(b,q[0]))
    for i,m in enumerate(d.marks):
        if i in targets or (m.hit and m.line in relevant and m.role in ('call','dot','arrow')):
            print("M" if i in targets else "A",i,m.id,m.hit,*m.words,sep='\t')
            seen["targets" if i in targets else "other"]+=1
    seen["bodies"]+=1
print(dict(seen),file=sys.stderr)
