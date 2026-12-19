"""Exercise the actual conditional RefCell replacement on the six event keys.
Only compiler and browser inputs are used, never census records.
"""
from collections import Counter
from dataclasses import replace
from copy import deepcopy
import sys
from observe_case import Body,base,rb,pointer_targets
from rv3_paths import check_path,outcomes
from rv3_replacements import replacement

name="combos/refcell_option_box_take_avoids_double_borrow"
owner,site=4,62
keys=(62,91,63,64,65,43)
prefix="When taken.is_some() is true, "
start=["using the mutable RefCell borrow via","the write uses the RefMut from"]
alternatives=["When taken.is_some() is false, ","When taken.is_none() is true, ",
              "When other.is_some() is true, "]

def run(root):
    d=rb.Drawing(root,root/(name+".rs.z"))
    def body(raw=None):
        return Body(d,raw if raw is not None else d.bodies[owner],list(pointer_targets(d)))
    b=body()
    replacement(b,site)
    assert b.reasons[site]
    ids,refs,why=b.conclusions[b.reasons[site][0]]
    assert ids==keys and refs==[(44,[1,1],[1,3])]
    m=d.marks[44]
    assert m.hit and m.line==7 and d.leg(m)[-1]=="if"
    assert d.source[334:349]==b"taken.is_some()"
    counts=Counter()
    for i in ids:
        at=b.events[i]['at']
        assert outcomes(b,at[0])==[('bool',True,5,6,None)]
        print(name,b.body,i,b.events[i]['k'],at,b.site(i)['span'],b.blocks[5]['switch'],b.blocks[5]['otherwise'],m.id,m.hit)
        assert check_path(b,i,m,prefix)
        for bad in alternatives:
            assert not check_path(b,i,m,bad)
            counts['path rejected']+=1
    for i in (8,11,12):
        # Remove only one conditional outcome at a time. The remaining
        # occurrences still have their original true edge.
        fresh=body()
        fresh.conditions[i]=[]
        replacement(fresh,site)
        assert not any(fresh.reasons[k]for k in keys),i
        counts['missing conditional premise']+=1
    def denial(fresh,label):
        replacement(fresh,site)
        assert not any(fresh.reasons[k]for k in keys),label
        counts[label]+=1
    raw=deepcopy(b.raw)
    raw['blocks'][5]['switch']=[['0',6]]
    raw['blocks'][5]['otherwise']=16
    denial(body(raw),"opposite branch in MIR")
    # This event is derived by the inventory from Assignment. Perturb
    # only that derived occurrence, leaving the raw assignment intact.
    fresh=body()
    assert fresh.events[64]['k']=='ReferentWrite'
    fresh.events[64]['place']={'local':999,'projection':['deref']}
    denial(fresh,"no referent write to this slot")
    original=d.marks
    for other in alternatives:
        for affected in ((0,),(1,),(0,1)):
            pair=list(m.words)
            for s in affected:
                assert pair[s].count(prefix+start[s])==1
                pair[s]=pair[s].replace(prefix+start[s],other+start[s])
            d.marks=[replace(x,words=pair) if x is m else x for x in original]
            try:denial(body(),"altered condition")
            finally:d.marks=original
    print(why,dict(counts))
if __name__=='__main__':run(base/sys.argv[1])
