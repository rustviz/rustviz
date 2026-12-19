"""Reconcile the two removed IDs and two replaced span certificates.
Run after mark-delta.py. An event loss anywhere remains a failure.
"""
from observe_case import rb,base,Body,pointer_targets
from read import get
from collections import Counter
import sys,csv,json

old,new,tag=sys.argv[1:4]
def table(suffix):
    return list(csv.DictReader((base/(tag+"-delta"+suffix+".tsv")).open(),delimiter="\t"))

rows=table("")
extra=table("-extra")
box="box_payload_whole_move_898.rs"
guard="match_guard_let_chain.rs"
removed=[x for x in rows if x["change"] in ("removed","silenced") or x["old_hit"]>x["hit"]]
added=[x for x in rows if x["change"] in ("new","voiced") or x["old_hit"]<x["hit"]]
assert len(removed)==2 and len(added)==1
after,=added
assert all(x["program"]==box and x["mark"].startswith("b2@L19:dot:") for x in removed+added)
assert all(x["old_hit"]=="1" for x in removed) and after["hit"]=="1"
def cuts(ver,parts):
    records=get(base/ver/(box+".z"))["audit"]["records"]
    out=Counter()
    for x in parts:
        for r in records:
            if r["mark"]!=x["mark"]:
                continue
            f=r["fact"]
            assert f["loan"]["index"]==8
            out[r["body"],f["kind"],r["witness"]]+=1
    return out

wanted=Counter([(4,"Borrow","Point(At(bb22[1]))"),(4,"End","Edge(bb22[8], bb29[0])"),
                (4,"End","Edge(bb28[4], bb28[5])")])
assert cuts(old,removed)==cuts(new,added)==wanted
print("Box, two hits became one reachable hit with identical proof multiset",wanted)
v=base/new
d=rb.Drawing(v,v/(box+".z"))
b=Body(d,d.bodies[4],list(pointer_targets(d)))
b.prove()
assert all(any(b.conclusions[p][2]=="projected guard reference on both outcomes" for p in b.reasons[i])
           for i in (107,109,119,171))

d=rb.Drawing(v,v/(guard+".z"))
b=Body(d,d.bodies[4],list(pointer_targets(d)))
leg=d.legs[4,"44.1"]
assert leg[-1]=="match" and leg[2:4]==(7,9)
owners=[(i,e["at"],e["k"],b.site(i)["line"]) for i,e in enumerate(b.events)
        if e["place"]["local"]==1 and b.rows[i]["lane"]=="normal"]
assert b.v[1]["ty"]=="std::string::String" and b.root(1)=="s"
assert [(e[1],e[2]) for e in owners]==[
    ([0,1],"CallResult"),([20,5],"Borrow"),([20,7],"LoanEnd"),([22,16],"Borrow"),
    ([28,4],"LoanEnd"),([33,1],"DropSite"),([34,0],"ScopeEnd"),([33,1],"RuntimeDrop")]
assert Counter(q["change"] for q in extra)==Counter({"proof lost":2,"proof gained":2})
for q in extra:
    assert (q["program"],q["body"],q["hit"])==(guard,"4","1")
for lo,hi in ((7,8),(8,9)):
    prefix=f"s@b4_p1@L{lo}-{hi}:branch_line:full_privilege"
    changed=[x for x in rows if x["program"]==guard and x["mark"].startswith(prefix)]
    assert len(changed)==3
    for x in changed:
        assert x["old_hit"]==x["hit"]
        for style in ("explain","brief"):
            assert x["old_"+style]=="s owns its String."
            assert x[style]=="In match arm 2, "+x["old_"+style]
    bindings=[m for m in d.marks if m.id.startswith(prefix)]
    assert len(bindings)==3 and all(m.lane=="44.1" and m.binding.local==1 for m in bindings)
    before,=[x for x in extra if x["marks"].startswith(prefix) and x["change"]=="proof lost"]
    after,=[x for x in extra if x["marks"].startswith(prefix) and x["change"]=="proof gained"]
    assert sorted(before["marks"].split(","))==sorted(after["marks"].split(","))
    access=json.loads(before["fact"])
    holding=json.loads(after["fact"])["label"]["Holding"]
    assert access["kind"]=="Access" and access["access"]=="SharedDuring"
    assert access["place"]==holding["place"] and holding["place"]["id"]==dict(local=1,projection=[])
    assert (holding["start"],holding["stop"],holding["arm"])==(lo,hi,"match arm 2")
print("Two access certificates replaced on the same marks. HIR",leg,"normal events on s",owners)
print("Programs",len(set(x["program"] for x in rows)),"observations",Counter(x["change"] for x in rows))
