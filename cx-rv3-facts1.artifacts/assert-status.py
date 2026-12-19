"""Distinguish the generated failure leg and a user-written message."""
from observe_case import *
from read import get
from rv3_paths import loc
from rv3_inventory import failure_edge
from rv3_panic_paths import reporter
import csv,re,gzip,json
version,tag=sys.argv[1:3]
frozen=base/version
rows=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
counts=Counter()
for line in gzip.open(base/(tag+".ledger.gz")):
    doc=json.loads(line)
    name=doc["program"]
    f=frozen/(name+".z")
    if not f.exists():continue
    data=get(f)["audit"]
    visible=[r for r in data['records'] if "If this assert! fails" in r['explain'] or "If this assert! fails" in r['brief']]
    if not visible:continue
    d=rb.Drawing(frozen,f)
    for r in visible:
        kind=r['fact']['kind']
        own=r["body"]
        b=Body(d,d.bodies[own],[])
        split,to=[int(v) for v in re.findall(r'bb(\d+)\[',r["arm"])]
        points=[list(map(int,v)) for v in re.findall(r'bb(\d+)\[(\d+)\]',r["witness"])]
        events=[(e,n)for e,n in enumerate(b.events) if n["at"]==points[0]]
        stop=b.blocks[to]
        reason=failure_edge(b,split,to)
        targets=[(v["index"],v["k"],v["result"]) for v in doc["events"] if v["at"]==points[0] and v["body"]==own and
                 (len(points)==1 or v["to"]==points[1])]
        if kind=="Drop":
            assert r["fact"]["temporary"] and not r["fact"]["exit"]
            e,= [op for i,op in events if op['k']=="DropSite"]
            assert e["place"]==r["fact"]["place"]["id"]
            reason=reporter(b.raw,b.blocks[e['normal'][0]])
        elif kind not in ("End","DirectLimit"):
            assert kind in ("Borrow","Handoff")
            reason="message"
        assert "AssertFailure" in str(r["cue"])
        outcome=tuple((k,s) for i,k,s in targets)
        counts[kind,bool(reason),outcome]+=1
        rows.writerow([name,own,kind,r["mark"],r["witness"],split,to,reason,targets,r['explain'],r['brief']])
print(sum(counts.values()),file=sys.stderr)
for c,n in counts.most_common():print(n,c,file=sys.stderr)
