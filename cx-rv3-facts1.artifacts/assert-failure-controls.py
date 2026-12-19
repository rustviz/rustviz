"""Exercise the duplicate failure-leg check separately from its surviving twin."""
from observe_case import *
from rv3_inventory import failed_temporary, loc
from rv3_panic_paths import inspect
from read import get
root=base/sys.argv[1]

def reject(obj,key,bad):
    was=obj[key]
    try:
        assert bad!=was,key
        obj[key]=bad
        assert not failed_temporary(b,i),(name,key,was,bad)
        counts['withhold '+key]+=1
    finally:
        obj[key]=was

def drop(k):
    return only(n for n in b.kind["DropSite"] if b.events[n]["at"]==[k,1])

for name,owner,split,failure,local in (
        ('d2_projected_drop_outcomes',17,14,16,25),('rv3_review_copy_try',16,8,10,26),
        ('rv3_review_value_results',28,3,5,4)):
    d=rb.Drawing(root,root/(name+'.rs.z'))
    b=Body(d,d.bodies[owner],list(pointer_targets(d)))
    test=b.blocks[split]
    twin=test["otherwise"]
    i=drop(failure)
    normal=drop(twin)
    e=b.events[i]
    other=b.events[normal]
    assert e['place']=={"local":local,"projection":[]}
    reporter=b.blocks[e['normal'][0]]
    run,why=failed_temporary(b,i)
    assert not failed_temporary(b,normal)
    twinrun=only(n for n in b.kind["RuntimeDrop"] if b.events[n]["at"]==other["at"])
    assert all(b.rows[n]["rule"]=="C6" for n in [i,run])
    assert all(not b.rows[n]["rule"] for n in [normal,twinrun])
    print(name,owner,i,run,why,"kept",normal,twinrun)
    counts["verified duplicate"]+=1
    counts["normal drops retained"]+=2
    reject(b.v[local],"user",True)
    reject(test,"checked_targets",[])
    reject(test,"otherwise",failure)
    reject(reporter,"failure_macro","assert_eq_macro")
    reject(reporter,"panic_target","NonPanic")
    reject(reporter,"callee","mine::panic")
    reject(reporter,"real",False)
    reject(reporter,"cleanup",True)
    reject(b.sites[loc(reporter["end"])],"callsite",[0,1])
    reject(b.site(i),"macros",[])
    reject(b.site(i),"span",[0,1])
    reject(b.blocks[failure],"checked_targets",[])
    reject(b.blocks[twin],"checked_targets",[])
    reject(e,"normal",other["normal"])
    reject(other,"normal",e["normal"])
    for candidate in (e,other):
        reject(candidate,"place",dict(local=0,projection=[]))
        reject(candidate,"glue",False)
        reject(candidate,"drop_live",False)
        reject(candidate,"replace",True)
        reject(candidate,"initialized",[])
        reject(candidate,"absent",[e["place"]])
    runtime=b.events[run]
    reject(runtime,"cleanup",True)
    reject(runtime,"guard",True)
    reject(runtime,"variant_gate",True)
    reject(runtime,"place",dict(local=0,projection=[]))
    reject(runtime,"runtime",[9999,0])
    edge=only(z for z in b.raw["runtime_graph"] if z["at"]==e["at"] and z["op"]=="drop")
    reject(edge,"flag",1)
    reject(edge,"cleanup",True)
    reject(edge,"op","copy")
d=rb.Drawing(root,root/'shapes/cr_p28_assert_leg.rs.z')
inspect(d)
assert not d.issues
who=only(m for m in d.marks if m.id=='s@L8:call:pass_by_static_reference' and m.hit)
assert all('s ' in w and 'If this assert! fails' in w and 'borrow' in w for w in who.words)
counts['message']+=1
for clause in ("the immutable borrow of a created for first ends here.","the mutable borrow of s ends.",
               "there are no more direct uses of the current reference in second.",
               "no more direct uses of the current reference in second.",
               "Rust drops this temporary here.","this temporary dropped."):
    for lead in ("If this assert! fails, ","When matching Some and matching Some and this assert! fails, "):
      for style in (0,1):
        d.issues=[]
        saved=d.marks
        words=list(who.words)
        words[style]+=" "+lead+clause
        d.marks=[replace(m,words=words) if m is who else m for m in saved]
        inspect(d)
        assert [(x["issue"],x["style"],x["reached"]) for x in d.issues]==[
            ("generated assertion failure narrated",style,True)],d.issues
        counts["narration",style]+=1
        d.marks=saved
print(counts)
