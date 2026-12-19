"""Independently trace the events from the second incoming review.
Retain every reachable target on the physical call row for inspection.
Only the handoff selects the cases. It cannot establish any use or edge.
"""
from observe_case import *
from rv3_paths import outcomes
from collections import defaultdict
import csv,json
root=base / sys.argv[1]
rows=defaultdict(dict)
for r in csv.DictReader(Path(sys.argv[2]).open(),delimiter="\t"):
    rows[r['program'],int(r['body'])][int(r['index'])]=r
seen=0
for (stem,owner),items in rows.items():
    d=rb.Drawing(root,root/(stem+".z"))
    b=Body(d,d.bodies[owner],list(pointer_targets(d)))
    e=b.events
    checked=set()
    for n in sorted(items):
        event=e[n]
        at=event['at']
        if event["k"]!="Activation":continue
        use=event["loan"]
        p=event["place"]
        reserve,=[i for i in b.kind['Reservation']if e[i]['loan']==use]
        temp=e[reserve]["store"]
        store,=[i for i in b.kind["Assignment"]if e[i]['at']==e[reserve]['at']and e[i]['op']=='Ref' and e[i]['place']==temp]
        move,=[i for i in b.kind["Move"]if e[i]['at']==at and e[i]["place"]==temp and e[i]["op"]=="Call"]
        assert b.definition(move)==store and e[move]['ordinal']==1
        loan=b.raw["loans"][use]
        assert loan['place']==p==e[reserve]['place'] and loan["at"]==e[reserve]["at"] and loan["activate"]==at
        result,=[i for i in b.kind["CallResult"]if e[i]['at']==at]
        end,=[i for i in b.kind['LoanEnd'] if e[i]['loan']==use and e[i]['at']==at and e[i]['successor']==e[result]['successor']]
        if p['projection']:
            first,=[i for i in items if e[i]['k']=='ReferenceLastUse' and e[i]['at']==e[reserve]['at']]
        else:
            first,=[i for i in b.defs[p["local"]] if e[i]["place"]==p]
            assert b.definition(reserve)==first
        indices=[first,reserve,store,n,move,end]
        assert set(indices)<=items.keys()
        checked.update(indices)
        row=b.site(n)['line']
        hits=[[i,m.id,m.words]for i,m in enumerate(d.marks) if m.hit and m.line==row]
        print(json.dumps(dict(name=stem,body=owner,line=row,loan=use,route=outcomes(b,at[0]),
                              call=b.source(n),method=e[result]["callee"],receiver=b.source(reserve),
                              points=[[i,e[i]["at"],e[i]["k"],e[i]["place"]]for i in indices],
                              marks=hits),ensure_ascii=False))
    assert checked==items.keys(),(stem,checked,items.keys())
    seen+=len(checked)
print(len(rows),"bodies",seen,"events",file=sys.stderr)
