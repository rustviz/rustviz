"""Adversarial variations on final method input claims. No producer log."""
from observe_case import *
from rv3_positions import inspect, mentions, inputs
from rv3_calls import call
from collections import Counter
from copy import deepcopy
import re

summary=Counter()


def drawing(tag,file):
    root=base/tag
    d=rb.Drawing(root,next(root.rglob(file+"*.rs.z")))
    inspect(d)
    assert not d.issues and d.stats["checked method input"],(d.name,d.issues)
    summary["drawings"]+=1
    return d


def trial(d,what,m=None,style=None,hidden=False):
    issues,stats=d.issues,d.stats
    d.issues=[]
    d.stats=Counter()
    try:
        inspect(d)
        if hidden:
            assert not d.issues and d.stats["checked method input"]+2==stats["checked method input"]
        else:
            assert d.issues and any(m is None or q["mark"]==m.id for q in d.issues),(
                d.name,what,m and m.id,style,d.issues)
            if style is not None:
                assert all(q["style"]==style for q in d.issues),d.issues
        summary[what]+=1
    finally:
        d.issues,d.stats=issues,stats


def attack(d,name):
    seen=0
    for i,m in enumerate(d.marks):
        if not m.hit or not any(a[0]==name for a in mentions(m,0)):
            continue
        seen+=1
        try:
            for style in range(2):
                interested=[a for a in mentions(m,style) if a[0]==name]
                assert interested
                if len(interested)>1:
                    assert len(interested)==2 and [a[1] for a in interested]==[1,2]
                    words=m.words.copy()
                    words[style]=" ".join(t[-1] for t in reversed(interested))
                    assert words!=m.words
                    d.marks[i]=replace(m,words=words)
                    trial(d,("swapped two results",style),m,style)
                    words=m.words.copy()
                    words[style]=interested[0][-1]
                    d.marks[i]=replace(m,words=words)
                    trial(d,("missing second result",style),m,style)
                _,word,build,via,sentence=interested[0]
                if word is not None:
                    wrong=1 if word==2 else 2
                    changed=re.sub(r"([Aa]rgument )"+str(word)+r"\b",lambda q:q[1]+str(wrong),sentence)
                elif build:
                    changed=sentence.removesuffix(".")+" as argument 2."
                else:
                    changed=sentence.replace("the receiver of","argument 1 of")
                edits=[("number",changed),("callee",sentence.replace(name,"not_the_call"))]
                if via:
                    edits.append(("inner callee",sentence.replace(via,"wrong_call")))
                if build:
                    edits.append(("aggregate name",sentence.replace(build,"WrongType")))
                for category,new in edits:
                    assert new!=sentence
                    words=m.words.copy()
                    words[style]=words[style].replace(sentence,new)
                    d.marks[i]=replace(m,words=words)
                    trial(d,(category,style),m,style)
            d.marks[i]=replace(m,words=[v.replace(name,"unrelated_callee") for v in m.words])
            trial(d,"wrong callee in both styles",m)
            edits=[dict(line=m.line+10,end=m.end+10),dict(end=m.end+1),dict(role="line"),
                   dict(hit=None),dict(lane="not/a/leg")]
            if m.role=="fn":
                edits.extend([dict(handle=None),dict(symbols=("wrong","wrong"))])
            else:
                edits.append(dict(endpoints=(None,None)))
                if m.role in ("dot","call"):
                    edits.append(dict(column="another.column"))
            for edit in edits:
                d.marks[i]=replace(m,**edit)
                if "hit" in edit and len(interested)>1:
                    old=d.stats["checked method input"]
                    d.stats=Counter()
                    inspect(d)
                    assert not d.issues and d.stats["checked method input"]+4==old
                    d.stats["checked method input"]=old
                    summary["both inputs hidden"]+=1
                elif "hit" in edit and d.name.endswith("arg_nested.rs") and m.line==9:
                    # The other identical result is no longer sufficient
                    # to establish the pair of identical calls.
                    trial(d,"incomplete repeated results")
                else:
                    trial(d,("mark",next(iter(edit))),m,hidden="hit" in edit)
        finally:
            d.marks[i]=m
    assert seen
    summary["target pairs"]+=seen


def compiler(d,owner,n,operands=None):
    b=Body(d,d.bodies[owner],[])
    c=call(b,n)
    assert c and inputs(c)
    slot=next(iter(c.args))
    raw=b.raw
    affected=operands or (max(c.args),)
    for change in ("hir form","hir receiver","hir order","arity","operand span",
                   "method item","target","callee","ordinal",*affected):
        mirror=deepcopy(raw)
        hir=deepcopy(d.hir)
        try:
            d.bodies[owner]=mirror
            test=Body(d,mirror,[])
            block=test.blocks[test.events[n]["at"][0]]
            def original(index):
                e=test.events[index]
                match=only(r for r in mirror["events"] if all(r.get(key)==e.get(key)
                           for key in ("at","place","k","ordinal","op","callee")))
                assert match is not None,(d.name,n,index,e)
                return match
            if change=="hir form":
                t=d.hir["application"]
                t[t.index(c.written)]=(*c.written[:-1],"call" if c.written[-1]=="method" else "method")
            elif change in ("hir receiver","hir order"):
                t=d.hir["argument"]
                old=c.argument(0)
                t[t.index(old)]=((old[0]+1,*old[1:]) if change=="hir receiver" else (*old[:-1],1))
            elif change=="arity":
                original(n)["arity"]+=1
            elif change=="operand span":
                block["arguments"][0]["span"][0]+=1
            elif change=="method item":
                block["method"]=False
            elif change=="target":
                block["targets"]=[]
            elif change=="callee":
                block["callee"]="wrong"
            elif change=="ordinal":
                original(c.args[slot])["ordinal"]=100
            else:
                src=original(c.args[change])["place"]
                src["local"]=0
            trial(d,("compiler","operand owner" if isinstance(change,int) else change))
        finally:
            d.bodies[owner]=raw
            d.hir=hir


for name,method,app in [
 ("crfix2_twophase_multirow","insert",(3,17)),
 ("downgraded_ref_into_holder","insert",(7,23)),
 ("iflet_call_value_borrow_row","trim",(7,26)),
 ("1632_extend_field_loan","extend",(9,11)),
 ("1689_kept_field_loans","save",(17,19,(2,3))),
 ("1732_stored_loan_kinds","store",(17,25)),
 ("fsm_two_phase_vec_push_enum","push",(10,19)),
 ("cxrt1_p23_vec_splice","splice",(3,31)),
 # The prefix feeds MIR input 2. The closure in 3 is a different value.
 ("cxrt1_p21_scan_state","scan",(3,15,(2,))),
 ("cxrt1_p25_btree_split_append","insert",(4,12)),
 ("struct_literal_moves_1143","push",(21,11))]:
    d=drawing(sys.argv[1],name)
    attack(d,method)
    compiler(d,*app)
    if name=="1732_stored_loan_kinds":
        m=only(m for m in d.marks if m.role=="arrow" and m.symbols==("out","k"))
        assert m
        old=d.bodies[17]
        try:
            for num in (0,3,4,5,7):
                d.bodies[17]=deepcopy(old)
                loan=d.bodies[17]["loans"][num]
                assert loan["loan"]==num
                loan["store"]=dict(local=0,projection=[])
                trial(d,("carrier",num),m)
            for num in (3,7):
                d.bodies[17]=deepcopy(old)
                doc=d.bodies[17]
                doc["region_exits"]=[v for v in doc["region_exits"] if v!=[[11,0],num]]
                trial(d,("end edge",num),m)
            for num,kind,prop,wrong in (
                (119,"LoanEnd","imaginary",True),(121,"LoanEnd","imaginary",True),
                (53,"CallResult","callee","other"),(46,"CallResult","op","Use"),
                (55,"Move","place",dict(local=0,projection=[]))):
                d.bodies[17]=deepcopy(old)
                event=Body(d,d.bodies[17],[]).events[num]
                e=only(q for q in d.bodies[17]["events"] if q==event)
                assert e and e["k"]==kind
                e[prop]=wrong
                trial(d,("carrier evidence",num),m)
        finally:
            d.bodies[17]=old
rb.args.examples=Path(__file__).parent/"method-extra"
for name in ["call_form","positions"]:
    d=drawing(sys.argv[2],name)
    attack(d,"insert")
    for row in d.bodies.values():
        b=Body(d,row,[])
        for n in b.kind["CallResult"]:
            c=call(b,n)
            if c and c.function=="insert":
                compiler(d,b.body,n,(2,3) if name=="positions" else None)
if len(sys.argv)>3:
    for name in ("arg_closures","arg_dispatch","arg_macro_in","arg_macro_out",
                 "arg_nested","arg_paren","arg_macro_receiver","arg_saved"):
        d=drawing(sys.argv[3],name)
        attack(d,{"arg_saved":"add","arg_dispatch":"take"}.get(name,"insert"))
        if name=="arg_saved":
            compiler(d,7,43,(2,))
            raw=d.bodies[7]
            for attr in ("activate","store","place","at","kind"):
                d.bodies[7]=deepcopy(raw)
                loan=only(q for q in d.bodies[7]["loans"] if q["loan"]==1)
                loan[attr]=None
                trial(d,("saved",attr))
                d.bodies[7]=raw
            for kind in ("Reservation","Activation"):
                d.bodies[7]=deepcopy(raw)
                event=only(q for q in d.bodies[7]["events"] if q.get("loan")==1 and q["k"]==kind)
                assert event
                assert d.bodies[7]["loans"][0]["loan"]==0
                event["loan"]=0
                trial(d,("saved",kind))
                d.bodies[7]=raw
        if name=="arg_paren":
            for attr in ("tail","block"):
                old=d.hir[attr]
                d.hir[attr]=[]
                trial(d,("containing block",attr))
                d.hir[attr]=old
        if name=="arg_macro_in":
            raw=d.bodies[3]
            for at in (6,16):
                m=next(m for m in d.marks if m.role=="fn" and m.line=={6:4,16:8}[at]
                       and "result of" in m.words[0] and "insert" in m.words[0])
                for field in ("macros","callsite","expansion","name"):
                    d.bodies[3]=deepcopy(raw)
                    b=Body(d,d.bodies[3],[])
                    a=b.blocks[at]["arguments"][2]
                    if field=="macros":
                        a[field]=[]
                    elif field=="callsite":
                        a[field]=[0,1]
                    else:
                        a["macros"][-1][int(field=="name")]="wrong"
                    trial(d,("macro input",field),m)
                    d.bodies[3]=raw
if len(sys.argv)>4:
    rb.args.examples=Path(__file__).parent/"stress57-extra"
    for name in ("braces_method57","macro_method57"):
        d=drawing(sys.argv[4],name)
        attack(d,"insert")
    m=only(m for m in d.marks if m.hit and m.line==11 and m.role=="fn")
    assert m
    raw=d.bodies[6]
    hir=d.hir
    for part in ("method","consumer ctx","producer ctx","operand ctx","sites","producer span",
                 "application","operand index","receiver","insert","arity","inner arity"):
        d.bodies[6]=deepcopy(raw)
        d.hir=deepcopy(hir)
        b=Body(d,d.bodies[6],[])
        inner=call(b,9)
        outer=call(b,11)
        slot=outer.block["arguments"][2]
        if part=="method":
            outer.block["method"]=False
        elif part.endswith(" ctx"):
            x={"consumer ctx":outer.site,"producer ctx":inner.site,"operand ctx":slot}[part]
            x["macros"][-1][0]="other"
        elif part=="sites":
            inner.site["callsite"]=[281,289]
        elif part=="producer span":
            inner.site["span"]=[1,4]
        elif part=="application":
            d.hir["application"].append(only(a for a in d.hir["application"] if a[5]==19))
        elif part in ("receiver","operand index"):
            q=only(a for a in d.hir["argument"] if a[5:7]==(19,0 if part=="receiver" else 2))
            j=d.hir["argument"].index(q)
            d.hir["argument"][j]=q[:6]+(1,)
        elif part=="insert":
            outer.block["callee"]="other"
        elif part.endswith("arity"):
            (outer if part=="arity" else inner).block["arguments"].pop()
        trial(d,("expanded call",part),m)
        d.hir=hir
        d.bodies[6]=raw
total=sum(n for k,n in summary.items() if k not in ("drawings","target pairs"))
print(total,summary)
