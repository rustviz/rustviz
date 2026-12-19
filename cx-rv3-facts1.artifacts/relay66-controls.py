"""Negative probes for body, operand, HIR, visit and pointer identity.
The order screen itself reads Chromium observations. Check separately that
the prerequisites withdraw on damage to the facts that select each pair.
"""
from collections import Counter
from copy import deepcopy
from dataclasses import replace
from pathlib import Path
from read import get,ET
from observe_case import base,rb,Body,pointer_targets,only
import rv3_result_order as nested
import rv3_write_order as write
import sys

def inputs(root, name, body):
    d=rb.Drawing(root, root/(name+'.rs.z'))
    return Body(d,d.bodies[body],list(pointer_targets(d)))

relay=[
    ('edition2024/rv3_1969_00016',19,202,209,219),
    ('edition2024/rv3_1969_00016',19,370,377,382),
    ('match_guard_temporary_1167',5,13,20,28)
]
generated=[
    ('generated/seed97001_000431',21,181,188,197),
    ('generated/seed97001_000655',9,202,209,219),
    ('generated/seed97001_002536',19,185,192,201),
    ('generated/seed97001_000239',20,406,413,422)
]
assigned=[
    ('try_reassign_1151',10,35,38),
    ('book/c15_08_rc_refcell',5,37,42),
    ('index_assign',5,48,51),
    ('compound_assign',6,18,21)
]
passed=[
    ('call_arg_before_try_1195',10,4,5,10,9,11,25),
    ('call_arg_before_try_1195',10,36,38,46,45,47,63),
    ('call_arg_before_try_1195',10,69,70,75,74,76,90),
    ('edition2024/cn2w2_producers_batch_b',22,24,26,31,30,32,45)
]

def select(b,ids):
    if len(ids)==3:
        outcome = nested.guards if b.kind["GuardView"] and b.events[ids[0]]["place"]["projection"] else nested.addresses
        return only((t,[i,n])for j,c,d,t,i,n in outcome(b) if (j,c.result,d.result)==tuple(ids))
    if len(ids)==2:
        return only((t,[v[1]for v in parts])for t,parts in
                    (*write.indexed(b,list(write.payloads(b))),*write.guarded(b))
                    if [a for a,_ in parts][-2:]==list(ids))
    return only((t,p)for t,p,*_ in write.arguments(b,list(write.payloads(b))) if p==list(ids))

def challenges(ids):
    if len(ids)==3:
        i,inner,outer=ids
        yield "borrowed projection",lambda b:b.events[i]["place"].update(projection=["deref"]*6)
        yield "wrong kind",lambda b:b.events[i].update(kind="Mut { kind: Default }")
        yield "wrong assignment",lambda b:b.events[i]["store"].update(local=0)
        yield "inner normal edge",lambda b:b.events[inner].update(successor=[0,0])
        yield "inner input",lambda b:b.events[inner].update(arity=0)
        yield "outer input",lambda b:b.events[outer].update(arity=0)
        yield "source use",lambda b:b.d.hir.update(use=[])
    elif len(ids)==2:
        w,n=ids
        yield "imaginary release",lambda b:b.events[n].update(imaginary=True)
        yield "release location",lambda b:b.events[n].update(successor=[0,0])
        yield "released place",lambda b:b.events[n]["place"].update(local=0)
        yield "wrong key",lambda b:b.events[n].update(loan=30000)
        yield "wrong store",lambda b:b.events[w]["place"].update(projection=["deref"]*6)
    else:
        maker,branch,read,initial,put,k=ids
        yield "different producer",lambda b:b.events[maker]["place"].update(local=0)
        yield "different language operation",lambda b:b.blocks[b.events[branch]["at"][0]].update(lang=None)
        yield "different variant",lambda b:b.events[read]["place"]["projection"][0].update(downcast=1)
        yield "different binding",lambda b:b.events[initial]["place"].update(local=0)
        yield "different temporary",lambda b:b.events[put]["place"].update(local=0)
        yield "different argument",lambda b:b.events[k].update(ordinal=0)
        yield "question span",lambda b:b.d.hir.update(question=[])

def main(root,sites):
    trials=Counter()
    for name,bid,*ids in sites:
        clean=inputs(root,name,bid)
        selected=select(deepcopy(clean),ids)
        assert selected,(name,ids)
        t,ranges=selected
        trials["positive"]+=1
        # A dot and an icon can carry two independent copies of a valid
        # reading. Damage both copies for disqualification. When only
        # one is damaged the reader must not cite that particular target.
        nodes={q.get('data-rv-id'):q for q in ET.fromstring(get(root/(name+'.rs.z'))["timeline_panel"]).iter()
               if q.get('data-rv-kind')in ('call','dot')}
        def point(m):
            a=nodes[m.id]
            return (a.get('cx')or a.get('x'),a.get('cy')or a.get('y'),a.get('data-hash'))
        targets=[q.target for q in clean.target if q.target==t.target or
                 q.m.handle==t.m.handle and q.m.line==t.m.line
                 and q.m.role in ("dot","call") and q.m.words==t.m.words and t.m.role in ("dot","call")
                 and point(q.m)==point(t.m)]
        for change,act in challenges(ids):
            b=deepcopy(clean)
            act(b)
            assert select(b,ids) is None,(name,ids,change)
            trials[change]+=1
        if len(ids)!=6:
            for pair in ranges:
                for s,(i,n) in enumerate(pair[1:]):
                    b=deepcopy(clean)
                    for a in targets:
                        seq=b.by_target[a].words[s]
                        for offset in range(i,i+n):seq[offset]=("","Different claim.")
                    # An independent partial sequence, such as the
                    # overwrite and end when the input is gone, can
                    # still be checked. Reject use of the damaged text.
                    result=select(b,ids)
                    if result:
                        assert len(ids)==2 and pair not in result[1] and len(result[1])<len(ranges),(name,ids,pair,s)
                        assert pair not in ranges[-2:],(name,ids,pair,s,"required store or end")
                    trials["word style "+str(s)]+=1
        for mut in [dict(role="line"),dict(line=t.m.line+1),dict(end=t.m.end+1)]:
            b=deepcopy(clean)
            b.by_target[t.target].m=replace(t.m,**mut)
            single=select(deepcopy(b),ids)
            assert not single or single[0].target in set(targets)-{t.target},(name,ids,mut,"one copy")
            if single:trials["intact alternate"]+=1
            for a in targets:
                q=b.by_target[a]
                q.m=replace(q.m,**mut)
            assert not select(b,ids),(name,ids,mut,"all copies")
            trials["mark "+next(iter(mut))]+=1
        print(name,bid,ids,t.target,ranges,flush=True)
    print(sum(trials.values()),dict(sorted(trials.items())))
if __name__=="__main__":
    if len(sys.argv)>2:
        main(base/sys.argv[1],dict(result=relay,generated=generated,indirect=assigned+passed)[sys.argv[2]])
    else:
        main(base/sys.argv[1], relay+assigned+passed)
        main(base/("generated-"+sys.argv[1]), generated)
