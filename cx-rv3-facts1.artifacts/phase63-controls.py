"""Adversarial replays for the two-phase receiver rule."""
from observe_case import *
from rv3_receiver_order import nested, reservation, steps, inspect
from rv3_words import clauses

cases=[["crfix2_twophase_push_len",3,10,"push","len"],
  ["crfix2_twophase_index",3,11,"push","v[0]"],
  ["call_arg_element_copy_1170",4,42,"insert","w[0]"],
  ["known_bugs/1621_two_phase_reborrow",4,22,"add_len","len"],
  ["nfix1_neon_p11_shadow_mut",3,8,"push_str","len"],
  ["shapes/v13_s40_two_phase_hashmap",4,17,"insert","index"],
  ["nfix1_neon_p40_argument_owner",4,97,"push_str","len"],
  ["combos/two_phase_vs_explicit_struct_method_conflict",12,11,"add_sum","peek"],
  ["combos/two_phase_through_mut_ref_param_reborrow",3,3,"push","len"],
  ["combos/custom_drop_allows_disjoint_borrows_and_two_phase",8,9,"push","len"]]

for name,owner,n,method,argument in cases:
    t=Trial(nested,name,owner,n)
    b=t.b
    ph=reservation(b,n)
    assert set(t.claim[0])==set(ph.cuts())
    assert method==ph.invoke.function
    inputs=steps(b,ph)
    t.detach(0)
    for s in [method,argument,"immutable borrow","mutable borrow"]:
        if not all(s in x for x in t.d.marks[t.claim[1][0][0]].words):
            continue
        t.wording(s,"another")
    t.change(n,"kind","Mut { kind: Default }")
    t.change(ph.store,"auto_ref",False)
    t.change(ph.move,"ordinal",99)
    t.change(ph.end,"loan",b.events[inputs[0][0][0]]["loan"])
    t.reject([(ph.invoke.block,"callee","example::other")],"outer method")
    t.reject([(b.raw["loans"][b.events[n]["loan"]],"activate",b.events[n]["at"])],"activation time")
    t.reject([(b.d.hir,"use",[])],"missing uses")
    for (i,a,j,end),inner,idx,exit_call in inputs:
        t.change(i,"kind","Mut { kind: Default }")
        t.change(i,"place",dict(local=0,projection=[]))
        t.change(end,"loan",b.events[n]["loan"])
        t.change(a,"op","Use")
        t.change(j,"ordinal",99)
        t.reject([(inner.block,"callee","example::unrelated")],"inner call")
        t.reject([(inner.block,"targets",[])],"broken path")
        if idx:t.reject([(b.d.hir,"operation",[])],"index boundary")
    index=t.claim[1][0][0]
    m=t.d.marks[index]
    for s in (0,1):
        places=[span[s+1][0] for span in t.claim[1]]
        for x,y in zip(places,places[1:]):
            seq=clauses(m.words[s])
            seq[x],seq[y]=seq[y],seq[x]
            new=m.words.copy()
            new[s]=" ".join(seq)
            swapped=replace(m,words=new)
            t.reject([(t.d.marks,index,swapped)],"order "+str(s))
    # Both styles present exactly the same facts, in the wrong order.
    # The independent attachment audit must complain, too.
    if not any(h for h,_ in b.by_target[index].words[0]):
        changed=[]
        for s in (0,1):
            seq=clauses(m.words[s])
            x,y=(sides[s+1][0] for sides in t.claim[1][1:3])
            seq[x],seq[y]=seq[y],seq[x]
            changed.append(" ".join(seq))
        t.d.marks[index]=replace(m,words=changed)
        inspect(t.d)
        assert any(x["issue"]=="two-phase call order" for x in t.d.issues)
        counts["swapped hover flagged"]+=1
summary()
