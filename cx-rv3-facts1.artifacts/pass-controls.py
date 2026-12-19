"""Reread the compiler premises behind CP58 conditions. Remove one
piece at a time and require the original positive finding to disappear."""
from pass_cases import *
from rv3_inventory import loc
from rv3_paths import outcomes, loop_result, spelling
from rv3_jump_ends import alternatives
from rv3_departures import routes
import json

bad=[]

def challenge(d,index,prefix):
    m=d.marks[index]
    found={r for r in d.receipts if r[0]==m.id and r[2]==prefix}
    assert found
    targets=list(pointer_targets(d))
    for what,owner,i,kind in sorted({r[3:] for r in found}):
        b=Body(d,d.bodies[owner],targets)
        e=b.events[i]
        k=e["at"][0]
        if kind=="ScopeEnd":
            for q in routes(d,b.raw).origins(e["at"]):
                if q and q.line==m.line:
                    k=q.write[0]
        accepted={r for r in found if r[3:]==(what,owner,i,kind)}
        assert {r[1] for r in accepted}=={0,1}

        def edit(label,container,key,value):
            before=container[key]
            assert before!=value,(label,before)
            try:
                container[key]=value
                d.stats=Counter()
                d.issues=[]
                d.departures={}
                inspect(d)
                survive=[r for r in d.receipts if r in accepted]
                print(json.dumps([d.name,m.id,what,kind,owner,i,prefix,label,before if type(before) in
                                  (bool,str,int) else str(before)[:136],survive],ensure_ascii=False))
                if survive:
                    bad.append([d.name,m.id,i,label,survive])
                counts[label]+=1
            finally:
                container[key]=before

        def mark(label,**kw):
            edit(label,d.marks,index,replace(m,**kw))
        def raw(n):
            entry,=[q for q in b.raw["events"] if q==b.events[n]]
            return entry
        def switch(v):
            edit("tested place",b.blocks[v[2]],"tested",dict(local=0,projection=[]))
        def call(v):
            sw=b.blocks[v[2]]
            n,=[q for q in b.defs[sw["tested"]["local"]] if b.events[q]["place"]==sw["tested"]]
            if b.events[n]["k"]=="CallResult":
                edit("predicate call position",b.site(n),"span",[0,0])
                edit("predicate call provenance",b.blocks[b.events[n]["at"][0]],"call_source","Other")
        mark("role",role="text")
        mark("binding",binding=replace(m.binding,local=0))
        mark("exit row",end=m.end+1)
        mark("endpoint",endpoints=(None,None))
        mark("lane",lane="81281.3")
        mark("hit",hit=False)
        if m.id in d.return_lanes:
            lane=d.return_lanes[m.id]
            mark("unmerged lane",lane=lane)
            edit("diagonal",d.return_lanes,m.id,"12.3")
            edit("incident stroke",d.stroke_lanes,m.id,"11.3")
            leg=d.legs[owner,lane]
            edit("branch end",d.legs,(owner,lane),(*leg[:7],m.line,*leg[8:]))
            edit("branch span",d.legs,(owner,lane),(*leg[:5],b.site(i)["span"][1],*leg[6:]))
            edit("return slot",b.site(i),"ends_slot",0)
        chain=outcomes(b,k)
        if what=="entry comparisons":
            assert len(chain)==3
            for v in chain:
                switch(v)
            for field in ("literal","operation","cycle"):
                edit(field,d.hir,field,[])
            first,second=chain[-2:]
            edit("changed principal",b.v[1],"ty","bool")
            edit("operator", raw(b.defs[b.blocks[first[2]]["tested"]["local"]][0]),"operator","Ne")
        if what=="otherwise":
            t,=[v for v in chain if v[0]=="test"]
            sw=b.blocks[t[2]]
            edit("otherwise successor",sw,"otherwise",sw["switch"][0][1])
            edit("switch values",sw,"switch",[[str(52+int(s)),p] for s,p in sw["switch"]])
            edit("arm alternatives",d.hir,"leg",[])
            edit("macro expansion",b.site(i),"macros",[])
            edit("outer invocation",b.site(i),"callsite",[0,0])
        if what=="loop assignment":
            for v in chain:
                switch(v)
            test,=[v for v in chain if loop_result(b,v)!=None]
            start=chain[-1][3]
            arrival=b.blocks[start]
            edit("bypass the assignment",arrival,"targets",arrival["targets"]+[[test[2],0]])
            edit("store input",raw(i),"op","Other")
            mv,=[q for q in b.at[loc(e["at"])] if b.events[q]["k"]=="Move"]
            fn=raw(b.definition(mv))
            edit("source method",fn,"callee","different")
            edit("move source",b.events[mv]["place"],"projection",["deref"])
        if what.startswith("numbered"):
            line=int(re.search(r"L(\d+)",prefix)[1])
            loop,=[q for q in d.hir["cycle"] if q[4]==b.owner and q[2]==d.physical[line]]
            matches=[v for v in chain if loop_result(b,v)!=None
                     and tuple(b.site(loop_result(b,v))["callsite"])==loop[:2]]
            v,=matches
            switch(v)
            result=b.events[loop_result(b,v)]
            edit("iterator function",b.blocks[result["at"][0]],"lang","Other")
            edit("displayed line",d.physical,line,11111)
            edit("loop location",d.hir,"cycle",[h for h in d.hir["cycle"] if h!=loop])
            if "." in m.column:
                edit("selected projection",e["place"],"projection",[])
        if what=="lazy operands":
            for t in chain:
                if t[0]=="bool":
                    call(t)
                switch(t)
            edit("test arms",d.hir,"leg",[])
            edit("predicate application",d.hir,"application",[])
            if " and s.len()" in prefix or "s.len() ==" in prefix or " and s.is_empty() are false" in prefix:
                edit("lazy operation",d.hir,"operation",[])
            if kind=="ScopeEnd" and "ScopeEnd"==e["k"]:
                edit("end of slot",b.site(i),"ends_slot",0)
        if what=="either test":
            a,c=only(alternatives(b,i))
            for v in (a,c):
                switch(v)
                call(v)
            edit("merged end",b.site(i),"ends_slot",0)
            header=only(v for v in chain if v[0]=="variant")
            if header and loop_result(b,header) is None:
                block=b.blocks[header[3]]
                edit("imaginary path",block,"checked_targets",block["targets"])
            edit("predicate application",d.hir,"application",[])

for f,d,index,prefix,_ in cases(sys.argv[1:]):
    challenge(d,index,prefix)
    counts["positive"]+=1
print("totals",dict(counts),"unexpected",len(bad))
for result in bad:
    print("FAILED",result)
assert not bad
