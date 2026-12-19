"""Independent negative cases drawn from the Book plus split field drops."""
import os,sys,hashlib
from pathlib import Path
from types import SimpleNamespace
from collections import Counter
from dataclasses import replace
sys.path.insert(0,"scripts")
import rv3_readback as rb
from rv3_observe import Body,pointer_targets,only

rd=Path(os.environ["RUNDIR"])
root=rd/"big"
rb.args=SimpleNamespace(view=root,work=root/'inspect',tests=Path('rustviz-plugin/tests'),combos=rd/'dirs/task/ref/combos/programs',generated=root/'generated',examples=root/'examples')
rb.driver=hashlib.sha256(Path('scripts/rv3_attachment_hir.rs').read_bytes()).digest()
rb.viewer=rb.digest(Path('rustviz-lib/src/helpers.js').read_bytes())
cache=root/sys.argv[1]
count=Counter()

def read():
    d.departures={}
    trial=Body(d,raw,list(pointer_targets(d)))
    trial.prove()
    return trial

def case(name,body,*indices):
    global d,raw,b,marks
    d=rb.Drawing(cache,cache/(name+".rs.z"))
    marks=d.marks
    raw=d.bodies[body]
    b=read()
    for n in indices:
        evidence=[b.conclusions[i] for i in b.reasons[n]]
        print(name,body,n,evidence)
        assert evidence and not b.rows[n]["rule"]
        count["observations"]+=1

def fail(n,what):
    assert b.reasons[n]
    q=read()
    # The mutation may change whether there is a fabricated view
    # immediately after a Ref. Never accept credit at the old index.
    assert not q.reasons[n],(d.name,n,what,[q.conclusions[z] for z in q.reasons[n]])
    count[what]+=1

def alter(n,obj,key,value,what=None):
    old=obj[key]
    assert value!=old
    obj[key]=value
    try:fail(n,what or str(key))
    finally:obj[key]=old

def event(i):
    x=only(q for q in raw["events"] if q==b.events[i])
    assert x
    return x

def replace_word(n,s,t,select=0):
    idx=b.conclusions[b.reasons[n][0]][1][select][0]
    m=marks[idx]
    for style in range(2):
        words=list(m.words)
        assert s in words[style]
        words[style]=words[style].replace(s,t,1)
        d.marks=[replace(q,words=[value if k!=style else value.replace(s,t) for k,value in enumerate(q.words)])
                 if q.line==m.line and s in q.words[style] else q for q in marks]
        fail(n,"word "+str(style))
    d.marks=marks

case("book/c4_06_nll_shared_then_mut",3,66)
replace_word(66,"r1","r2")
replace_word(66,"println!","format!")
alter(66,raw,"region_exits",[q for q in raw["region_exits"] if q!=[[5,0],0]])
alter(66,event(66),"successor",[0,0])
alter(66,raw["loans"][0],"store",raw["loans"][1]["store"])

case("book/c13_10_iter_next",3,0,27,30)
alter(0,raw["loans"][1],"activate",[5,8])
alter(27,raw["loans"][1],"activate",[5,8])
alter(30,event(0),"loan",0)
alter(0,event(30),"ordinal",2)
alter(0,raw["blocks"][5]["arguments"][0],"callsite",[0,1])
alter(0,d.hir,"application",[])
replace_word(0,"v1_iter","other")

case("book/c5_03_build_user_shorthand",7,2,4,6,7,8)
alter(2,event(7),"ordinal",2)
alter(4,event(8),"ordinal",1)
alter(7,event(6)["aggregate"]["fields"],1,"third")
alter(6,event(6)["aggregate"]["fields"],0,"wrong")
alter(3,event(3),"move_out",[])
replace_word(7,"field username","field email")
# Reuse an otherwise correct sentence from another body of this file.
outer=Body(d,d.bodies[8],list(pointer_targets(d)))
outer.prove()
main=outer.conclusions[outer.reasons[2][0]]
assert main[2]=="result and nested arguments"
from rv3_placement import locations
assert not locations(b,(2,3,7),main[1])
count["wrong body"]+=1
for style in range(2):
    d.marks=[replace(m,words=[value if k!=style else "Other." for k,value in enumerate(m.words)])
             if m.line in (10,11) else m for m in marks]
    fail(7,"callee removed "+str(style))
    fail(8,"callee removed "+str(style))
d.marks=marks

case("book/c8_13_hashmap_moves_keys",4,7,9,13)
alter(7,event(12),"ordinal",3)
alter(9,event(13),"ordinal",2)
alter(13,raw["blocks"][3]["arguments"],2,raw["blocks"][3]["arguments"][1])
alter(13,d.hir,"argument",[])
replace_word(7,"the key in","the value in")
replace_word(9,"the value in","the key in")

case("book/c4_03_move_inner_block",3,2)
alter(2,event(2),"copy_type",True)
alter(2,event(2),"move_out",[])
replace_word(2,"s1","s2")

case("book/c13_04_thread_spawn_move",5,1,36,43)
alter(43,raw["vars"][1],"drop_fields",[0,1])
alter(43,raw["vars"][1],"names",[])
alter(1,raw["vars"][1],"names",[])
alter(36,raw["vars"][1],"names",[])
alter(43,d.hir,"body",[h for h in d.hir["body"] if h[4]!=5])
replace_word(1,"Inside the closure, ","In another closure, ")

case("book/c6_10_match_guard",3,18)
alter(18,event(16),"kind","Mut { kind: Default }")
alter(18,raw["loans"][2],"store",dict(local=0,projection=[]))

# An explicit panic has a real cleanup, without a visible cleanup
# sentence. Retain the independent destructor proof and its negative
# controls. Neither the site nor its lower-level effect can earn credit.
from rv3_inventory import postdominates
case("book/c9_06_panic_branch",3)
def explicit_cleanup(trial):
    test=trial.blocks[6]
    if (not test.get("panic") or test.get("panic_target")!="PanicFmt"
            or not test["real"] or test["cleanup"] or test["targets"]!=[[13,0]]
            or test["checked_targets"]!=test["targets"] or not trial.blocks[13]["cleanup"]):
        return False
    site=trial.events[70]
    drop=trial.events[72]
    q=dict(local=1,projection=[])
    graph=trial.raw["runtime_graph"]
    actual=only(x for x in graph if x["at"]==[13,0] and x["cleanup"] and x["op"] in ("drop","box"))
    return (site["k"]=="DropSite" and site["tracked"] and not site["replace"] and site["glue"]
            and site["place"]==drop["place"]==q and site["at"]==drop["at"]==[13,0]
            and q in site["initialized"] and q not in site["absent"] and drop["k"]=="RuntimeDrop"
            and sum(x["k"]=="RuntimeDrop" and x["at"]==site["at"] and x["cleanup"] for x in trial.events)==1
            and drop["glue"] and drop["cleanup"] and not drop["guard"] and not drop["variant_gate"]
            and actual and actual["op"]=="drop" and actual["bb"]==drop["runtime"][0]==12
            and postdominates(trial.raw,site["at"],actual["bb"],cleanup=True)
            and all(trial.rows[i]["lane"]=="cleanup" and trial.rows[i]["rule"]=="C6"
                    and not trial.reasons[i] for i in (70,72)))
assert explicit_cleanup(b)
count["verified hidden cleanup site and destructor"]+=2
other=only(q for q in raw["runtime"] if q["runtime"]==[12,0])
for obj,key,value in [(raw["blocks"][6],"panic",False),(other,"glue",False),
                      (other,"cleanup",False),(other,"place",dict(local=2,projection=[])),
                      (raw["blocks"][6],"targets",[[7,0]])]:
    old=obj[key]
    assert value!=old
    obj[key]=value
    try:
        assert not explicit_cleanup(read()),key
        count["cleanup "+key]+=1
    finally:
        obj[key]=old

case("book/c13_06_iter_map_collect",3,30,72,152)
alter(72,event(39),"successor",[0,0])
other=only(q for q in raw["runtime"] if q["runtime"]==[10,6])
alter(72,other,"glue",False)
alter(152,other,"place",dict(local=4,projection=[]))
replace_word(72,"right","left")
replace_word(30,"left","right")

for name,body,n in [("ctor_scrutinee_807",11,40),("ctor_scrutinee_807",15,25),
                    ("iflet_tuple_pattern",3,161),("arm_join_boundaries_1966",12,61)]:
    case(name,body,n)
    at=b.events[n]["at"]
    scope=[z for z in raw["runtime_graph"] if z["at"]==at and not z["cleanup"]]
    descent=[z["dispatch"] for z in scope if z["dispatch"]]
    assert descent
    for disp in descent:
        alter(n,disp,"tags",[],"dispatch missing")
        alter(n,disp,"flag",0,"dispatch source")
        alter(n,disp,"subject",dict(local=0,projection=[]),"dispatch place")
        alter(n,disp,"tags",[dict(tag,target=disp["switch"]) for tag in disp["tags"]],"dispatch targets")
    flags=[z["flag"] for z in scope if z["flag"]]
    assert flags
    for fl in flags:
        alter(n,fl,"on",fl["off"],"flag target")
        alter(n,fl,"local",0,"flag identity")

print(dict(count),"rejected",sum(count.values())-count["observations"])

# When two slots have the same incoming function, the phrase naming
# that function once cannot supply distinct proof of both deliveries.
case("adapter_loops_on_mut_1066",11)
for i in (15,31,38,39):
    assert not b.rows[i]["rule"] and not b.reasons[i] and any(i in ix and
         why.startswith("indistinguishable") for ix,refs,why in b.refused)
print("four indistinguishable uses explicitly withheld")
case("book/c10_01_largest_generic",5)
for i in (9,16):
    assert b.rows[i]["rule"]=="C8"
old=raw["blocks"][3]["call_source"]
raw["blocks"][3]["call_source"]="Normal"
q=read()
for i in (9,16):
    assert not q.rows[i]["rule"]
raw["blocks"][3]["call_source"]=old
print("two scratch adjustments without overloaded Deref evidence no longer carved")
case("rv3_facts_review_1833",53,4,5,6,7,10)
assert {4,5,7}.issubset(b.placements[b.reasons[6][0]]["via"])
print("checked the argument and the tuple it builds")
