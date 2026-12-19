"""Deny the same reading after an independent premise is changed."""
from copy import deepcopy
from collections import Counter
from dataclasses import replace
import sys
from observe_case import rb,base,Body,pointer_targets,only
import rv3_or_choices as paths
import rv3_receipt_order as order

examples=[
    ('cond_holder_local_ref_1475',3,[246]),
    ('same_name_bindings_1400',4,[34,64]),
    ('or_pattern_join_review',5,[16,18,20,22]),
    ('or_pattern_join_review',7,[28,30,32,34]),
    ('or_pattern_tuple_scrutinee',3,[13]),
]


def inputs(root,name,bid):
    d=rb.Drawing(root,root/(name+'.rs.z'))
    return Body(d,d.bodies[bid],list(pointer_targets(d)))


def observed(b,rule):
    if rule is order:
        for t,ids,phrases in rule.readings(b):
            yield t,ids,"reference",phrases
    else:
        for t,ids,side,head,phrases in rule.assertions(b):
            yield t,ids,side,(head,phrases)


def faults(rule,ids):
    if rule is order:
        pos,source,loan,last,defined,arg,end=ids
        yield "wrong reference move", lambda b:b.events[source].update(move_out=[])
        yield "holder", lambda b:b.events[pos]["place"].update(local=0)
        yield "borrowed place", lambda b:b.events[loan]["place"].update(projection=[])
        yield "argument", lambda b:b.events[arg].update(ordinal=9)
        yield "definition", lambda b:b.events[defined].update(op="Use")
        yield "activation",lambda b:b.raw["loans"][b.events[loan]["loan"]].update(activate=[0,0])
        yield "end", lambda b:b.events[end].update(loan=999)
        yield "old use", lambda b:b.events[last].update(also_defines=True)
        yield "receiver token",lambda b:b.d.hir.update(use=[])
        yield "written binding",lambda b:b.d.hir.update(definition=[])
        yield "declaration type",lambda b:b.v[b.events[pos]["place"]["local"]].update(immutable_ref=True)
        yield "changed method",lambda b:b.blocks[b.events[arg]['at'][0]].update(method=False)
    else:
        origin,definition,member,parent,source,pos=ids
        yield "no move",lambda b:b.events[origin].update(move_out=[])
        yield "projection",lambda b:b.events[source]["place"].update(projection=[])
        yield "same spelling in another binding",lambda b:b.events[origin]["place"].update(local=0)
        yield "aggregate slot",lambda b:b.events[member].update(ordinal=98)
        yield "aggregate size",lambda b:b.events[parent]["aggregate"].update(arity=9)
        yield "staged slot",lambda b:b.events[definition].update(op="Ref")
        yield "binding",lambda b:b.events[pos]["place"].update(projection=['deref'])
        yield "pattern owner",lambda b:b.d.hir.update(or_part=[(100,*r[1:])for r in b.d.hir["or_part"]])
        yield "missing pattern",lambda b:b.d.hir.update(or_part=[])
        yield "duplicate pattern",lambda b:b.d.hir.update(or_part=b.d.hir["or_part"]*2)
        yield "pattern token",lambda b:b.d.hir.update(definition=[])
        yield "pattern permutation",lambda b:b.d.hir.update(or_part=[(*r[:2],r[3]-1-r[2],*r[3:])for r in b.d.hir["or_part"]])
        yield "alias",lambda b:b.d.hir.update(use=[])
        yield "unstaged input",lambda b:b.events[member].update(copy_type=True)
        yield "expanded pattern",lambda b:b.site(pos).update(macros=["replacement"])


def check(root):
    trials=Counter()
    for name,bid,stores in examples:
        clean=inputs(root,name,bid)
        rule=paths if name.startswith('or_')else order
        rule.validate(clean)
        assert not clean.d.issues,clean.d.issues
        seen=set()
        for t,ids,side,parts in observed(clean,rule):
            index=ids[0] if rule is order else ids[-1]
            if index not in stores:continue
            seen.add(index)
            before=t.target,ids,side,parts
            print(name,bid,t.target,ids,side,flush=True)
            trials[side+" positive"]+=1
            def verify(b,defect):
                assert before not in [(u.target,i,k,p)for u,i,k,p in observed(b,rule)],(name,bid,ids,side,defect)
                trials[defect]+=1
            for label,corrupt in faults(rule,ids):
                b=deepcopy(clean)
                corrupt(b)
                verify(b,label)
            for attr,value in [('line', t.m.line+1),('hit',None),('role','header'),
                               ('column','unknown'),('endpoints',('other',None)),
                               ('lane','9000.9'),('handle','-1')]:
                b=deepcopy(clean)
                setattr(b.by_target[t.target].m,attr,value)
                verify(b,attr)
            for edit in [dict(local=0),dict(body=9999)]:
                b=deepcopy(clean)
                m=b.by_target[t.target].m
                m.binding=replace(m.binding,**edit)
                verify(b,'binding '+next(iter(edit)))
            for style in (0,1):
                b=deepcopy(clean)
                u=b.by_target[t.target]
                u.words[style]=[('', 'Unsupported claim.')]
                rule.validate(b)
                assert any(e["mark"]==t.m.id and e["style"]==style for e in b.d.issues)
                trials['words '+str(style)]+=1
        assert seen==set(stores),(name,seen,stores)
    print(sum(trials.values()),dict(sorted(trials.items())))

if __name__=="__main__":
    check(base/sys.argv[1])
