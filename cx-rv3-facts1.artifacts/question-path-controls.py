"""Independently read earlier and corrupted outcome claims."""
from question_cases import *
from rv3_paths import direct_outcome
from rv3_question_paths import chain, decode, validate
from copy import deepcopy
import json

bad=[]
counts=Counter()


def challenge(d,i,label,style=None,hidden=False):
    old,stats=d.issues,d.stats
    d.issues=[]
    d.stats=Counter()
    try:
        d.departures={}
        inspect(d)
        m=d.marks[i]
        seen={x["style"] for x in d.issues if x["mark"]==m.id}
        if hidden:
            passed=not seen and sum(d.stats.values())<sum(v for k,v in stats.items() if k.startswith("question "))
        else:
            passed=bool(seen) if style is None else style in seen
        if not passed:
            bad.append((d.name,m.id,label,style,list(seen)))
        counts[label]+=1
    finally:
        d.issues,d.stats=old,stats


def word_trials(d,i,text):
    m=d.marks[i]
    for style in (0,1,None):
        for key,edit in changes(text):
            w=[s.replace(text,edit) if style in (None,j) else s for j,s in enumerate(m.words)]
            assert w!=m.words
            d.marks[i]=replace(m,words=w)
            challenge(d,i,key,style)
            d.marks[i]=m
    for field,value in [
        ("role","title"),("line",99999),("end",99999),("lane","919191.1"),("hit",None)]:
        d.marks[i]=replace(m,**{field:value})
        challenge(d,i,field,hidden=field=="hit")
        d.marks[i]=m
    if m.binding:
        for field,value in [
                ("column","other"),("binding",replace(m.binding,start=m.binding.start+1)),
                ("handle","other"),("endpoints",(None,None))]:
            d.marks[i]=replace(m,**{field:value})
            challenge(d,i,field)
            d.marks[i]=m
    if m.role=="fn":
        for field,value in [("endpoints",("other","other")),("symbols",("fake","right"))]:
            d.marks[i]=replace(m,**{field:value})
            challenge(d,i,field)
            d.marks[i]=m


def changes(text):
    yield "generic","On this path, "
    if " on L" in text:
        yield "line in caption",text.split(" on L")[0]+" on L999"+text.split(" on L")[1].lstrip("0123456789")
    if " operations " in text:
        old=next(token for token in text.split() if token in ("two","three","four","five"))
        yield "count",text.replace(old,"two" if old!="two" else "three")
    else:
        yield "other question","When absent? fails, "
    if " succeeds" in text:
        yield "outcome",text.replace(" succeeds"," fails")
    if text.endswith(" fails, "):
        yield "outcome",("When absent? succeeds, " if " operations " in text else text.replace(" fails"," succeeds"))


def raw_trials(d,b,i,t):
    class Original:
        def __getitem__(self,n):
            ref=b.events[n]
            raw,=[e for e in b.raw["events"] if e==ref]
            return raw
    events=Original()
    def edit(what,obj,key,value):
        old=obj[key]
        assert value!=old,(what,key)
        try:
            obj[key]=value
            challenge(d,i,what)
        finally:
            obj[key]=old
    e=events[t.call]
    k=e["at"][0]
    sw=b.blocks[t.split]
    _,_,_,_,disc=direct_outcome(b,t.split,t.leg)
    res=events[disc]
    edit("callee",e,"callee","other")
    edit("arity",e,"arity",9)
    edit("language item",b.blocks[k],"lang","other")
    edit("call type",e,"type","other")
    edit("control flow slot",e,"place",dict(local=0,projection=[]))
    edit("call target",e,"successor",[0,0])
    edit("call row",b.site(t.call),"line",9999)
    edit("call range",b.site(t.call),"callsite",[0,0])
    edit("compiler expansion",b.site(t.call),"lowering",[])
    edit("discriminant tag",res["variants"][0],"tag","3")
    edit("wrong discriminant",res,"input",dict(local=0,projection=[]))
    edit("test operand",sw,"tested",dict(local=0,projection=[]))
    edit("wrong switch",sw,"switch",[[n,x[1]] for (n,_),x in zip(sw["switch"],reversed(sw["switch"]))])
    edit("question syntax",d.hir,"question",[q for q in d.hir["question"] if q[:2]!=t.span])
    if not t.success:
        for n in b.kind["CallResult"]:
            r=events[n]
            x=r["at"][0]
            if b.blocks[x].get("lang")=="FromResidual" and tuple(b.site(n)["callsite"])==t.span:
                edit("residual opcode",b.blocks[x],"lang","other")
    steps=chain(b,t)
    if steps and len(steps)>1:
        for test in steps[:-1]:
            edit("predecessor call",events[test.call],"callee","other")
            edit("predecessor switch",b.blocks[test.split],"tested",dict(local=0,projection=[]))
    if d.name.endswith("try_op_in_destr_assign_rhs_preserves_old_lhs_on_none.rs"):
        component=int(d.marks[i].column=="b")
        for at in ((44,45),(49,51),(56,65),(59,68),(11,30)):
            n=at[component]
            assert events[n]["k"]=="Move"
            edit("missing move out",events[n],"move_out",[])
        edit("wrong member",events[(49,51)[component]]["place"],"projection",[dict(field=1-component)])
        edit("position",events[(44,45)[component]],"ordinal",1-component)
    if d.name.endswith("line.rs"):
        a,z,*_=next(q for q in d.hir["question"] if q[:2]==t.span)
        edit("panel remap",d.physical, t.row-1,9999)


if __name__=="__main__":
    for n,(f,d,b,i,t,head) in enumerate(cases(sys.argv[1:]),1):
        word_trials(d,i,head)
        raw_trials(d,b,i,t)
        print(d.name,d.marks[i].id,b.body,t,head,flush=True)
    for error in bad:
        print("FAILED",*error)
    print(n,sum(counts.values()),len(bad),dict(counts))
    assert not bad
