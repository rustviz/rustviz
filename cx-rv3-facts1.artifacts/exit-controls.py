"""Alter compiler evidence, HIR or mark identity, then reread both texts."""
from exit_cases import *
from rv3_inventory import loc
from rv3_paths import outcomes
from rv3_lexical_ends import lexical as endings
from copy import deepcopy
import json

problems=[]


def control(source,d,index,heading):
    m=d.marks[index]
    original={x for x in d.receipts if x[0]==m.id and x[2]==heading}
    def challenge(label, data, field, value, kind):
        old=data[field]
        assert value!=old
        relevant={r for r in original if r[3]==kind}
        assert relevant
        try:
            data[field]=value
            d.stats=Counter()
            d.issues=[]
            d.departures={}
            inspect(d)
            if relevant.intersection(d.receipts):
                problems.append([d.name,m.id,label,kind,list(relevant.intersection(d.receipts))])
            counts[label]+=1
        finally:
            data[field]=old
    for kind,owner,i,j in sorted({r[3:7] for r in original}):
        b=Body(d,d.bodies[owner],list(pointer_targets(d)))
        def edit(label,obj,key,val):
            challenge(label,obj,key,val,kind)
        def raw(n):
            e,=(q for q in b.raw["events"] if q==b.events[n])
            return e
        def metadata(label,**change):
            edit(label,d.marks,index,replace(m,**change))
        print(json.dumps(dict(file=d.name,mark=m.id,rule=kind,body=owner,point=i,local_or_leg=j,
                              prefix=heading,words=m.words),ensure_ascii=False))
        metadata("end row",end=m.end+2)
        metadata("role",role="text")
        metadata("wrong lane",lane="99123.2")
        if m.role=="dot":
            metadata("unlinked column",endpoints=(None,None))
        if kind=="test":
            sw=b.blocks[i]
            if m.lane in ("6.1","213.1","188.0/208.1"):
                fields=[n for n,e in enumerate(b.events) if e["at"]==sw["end"]
                        and e.get("successor")==[j,0] and e["k"] in ("LoanEnd","CallerBoundary")
                        and e["place"]["local"]==m.binding.local
                        and (m.column!="req.1" or e["place"]["projection"]==[{"field":1}])]
                effect,=fields
                edit("not this departure",raw(effect),"successor",[0,0])
                edit("imaginary outgoing edge",raw(effect),"imaginary",True)
                edit("wrong outgoing field",raw(effect)["place"],"projection",[{"field":0}])
                metadata("other real arm",lane=m.lane[:-1]+"0")
                edit("stroke at another arm",d.stroke_lanes,m.id,m.lane[:-1]+"0")
                if m.lane=="6.1":
                    edit("guard arms",d.hir,"guard",[])
                    edit("target pattern",b.sites[loc(b.blocks[3]["end"])],"callsite",[0,0])
                else:
                    edit("implicit else",d.hir,"if",[])
            local=sw["tested"]["local"]
            n=only(n for n in b.defs[local] if b.events[n]["place"]==sw["tested"])
            assert n is not None
            e=raw(n)
            edit("tested slot",sw,"tested",dict(local=0,projection=[]))
            edit("switch span",b.sites[loc(sw["end"])],"span",[0,0])
            edit("result type",e,"type","usize")
            if e["k"]=="CallResult":
                edit("callee",e,"callee","different")
                edit("call position",b.site(n),"span",[0,0])
                edit("call HIR",d.hir,"application",[])
            else:
                edit("operator",e,"operator","Add")
                edit("condition tree",d.hir,"operation",[])
            if " on L" in heading:
                row=int(heading.split(" on L")[1].split()[0])
                edit("panel numbering",d.physical,row,10000)
            if " and " in heading:
                for t in outcomes(b,i):
                    if t[0]=="bool" and t[2]!=i and b.blocks[t[2]].get("tested"):
                        edit("guard input",b.blocks[t[2]],"tested",dict(local=0,projection=[]))
        elif kind in ("tail","block"):
            v=raw(i)
            h=b.site(i)
            edit("ends slot",h,"ends_slot",0)
            edit("brace span",h,"span",[0,0])
            edit("brace HIR",d.hir,"block",[q for q in d.hir["block"] if q[1]!=h["span"][1]])
            if kind=="tail":
                edit("tail expression",d.hir,"tail",[])
            output,=[e for e in b.raw["events"] if e["k"]=="Assignment"
                      and e["place"]["local"]==0 and e["at"][0]==v["at"][0] and e["at"][1]<v["at"][1]]
            edit("return slot",output["place"],"projection",["deref"])
            if m.binding:
                metadata("different binding",binding=replace(m.binding,local=0))
        elif kind=="later":
            sibling,=[n for n in b.users[j] if n!=i and b.events[n]["k"]=="ScopeEnd"]
            edit("chain shape",d.hir,"operation",[])
            edit("condition HIR",d.hir,"leg",[])
            edit("common scope",b.site(sibling),"span",[0,0])
            for k,v,split,to,disc in outcomes(b,b.events[sibling]["at"][0]):
                edit("chain outcome",b.blocks[split],"tested",dict(local=0,projection=[]))
                if disc is not None:
                    edit("enum alternatives",raw(disc),"variants",[])
                else:
                    n,=b.defs[b.blocks[split]["tested"]["local"]]
                    edit("comparison type",raw(n),"type","usize")
        else:
            raise AssertionError(kind)


for f,d,i,p,wrong in cases(sys.argv[1:]):
    control(f,d,i,p)
    counts["original"]+=1
print(json.dumps(counts,sort_keys=True))
for p in problems:print("FAILED",p)
assert not problems
