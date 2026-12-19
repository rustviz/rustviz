"""Test displayed iterator identity and which compiler tests support it."""
from observe_case import *
from rv3_iteration_names import *
from rv3_paths import loop_result
def get(name,tag):
    ex=name.startswith('e')
    rb.args.examples=Path(__file__).parent/"loops-extra" if ex else Path(__file__).parent/"review51"
    root=base/(("loops-" if ex else "review51-")+tag)
    d=rb.Drawing(root,next(root.rglob(name+"_*.rs.z")))
    inspect(d)
    return d

from rv3_paths import loc
from copy import deepcopy
def edit(m, d, before, after):
    assert m.hit
    for style in (0,1):
        words=list(m.words)
        assert words[style].startswith(before) and before!=after
        words[style]=after+words[style][len(before):]
        old=d.marks
        d.marks=[replace(x,words=words) if m is x else x for x in old]
        d.issues=[]
        inspect(d)
        assert [(q["issue"],q["style"],q["reached"]) for q in d.issues]==[
            ("ambiguous iterator at scope end",style,True)],(m.id,words,d.issues)
        counts["wrong caption",style]+=1
        d.marks=old
        d.issues=[]
def reject(obj,key,bad,want=None):
    before=obj[key]
    try:
        assert bad!=before
        obj[key]=bad
        assert nested_iterator(b,choice)==want,(key,bad,choice)
        counts["compiler mutation "+str(key)]+=1
    finally:
        obj[key]=before
tag=sys.argv[1]
for name,header,wrong in (
        ("a34","on L5","on L3"), ("b04","on L5","on L3"),
        ("e01","on L5","on L6"), ("e02","inner","on L3"),
        ("e03","on L5","on L7"), ("e04","on L8","on L5"),
        ("e05",None,None)):
    if len(sys.argv)>2:
        old=get(name,sys.argv[2])
        assert bool(old.issues)==bool(header)
        print("Before",name,len(old.issues))
    d=get(name,tag)
    assert not d.issues,d.issues
    counts["control"]+=1
    if not header:
        assert not d.stats["nested loop scope endings"]
        continue
    m=only(m for m in d.marks if m.id.startswith("a@L") and "owner_go_out" in m.id)
    assert m
    stem="When the "+ ("inner loop" if header=="inner" else "loop "+header)+" runs out of items, "
    for alt in ("When the loop runs out of items, ","After the loop, ",
                "When the loop "+wrong+" runs out of items, ","On this path, ",""):
        edit(m,d,stem,alt)
    b=Body(d,d.bodies[m.binding.body],list(pointer_targets(d)))
    paths,ends=scope_exhaustions(b,m)
    assert len(paths)==1 and ends==next(iter(paths.values()))
    index=next(iter(ends))
    here=outcomes(b,b.events[index]["at"][0])
    choice=only(c for c in here if exhaustion_prefix(b,c)==stem)
    assert choice
    result=loop_result(b,choice)
    bb=b.blocks[b.events[result]["at"][0]]
    reject(bb,"lang","Other")
    reject(bb,"targets",[])
    reject(b.events[result],"place",dict(local=0,projection=[]))
    reject(b.events[choice[4]],"input",None)
    reject(b.site(choice[4]),"lowering",[])
    reject(b.sites[loc(b.blocks[choice[2]]["end"])],"callsite",[0,1])
    reject(b.d.hir,"cycle",[])
    if name=="e01":
        assert d.physical[5]==6
        reject(d.physical,5,99,("the inner loop","the inner iterator"))
    if name=="e03":
        reject(d.physical,5,99)
print(counts)
