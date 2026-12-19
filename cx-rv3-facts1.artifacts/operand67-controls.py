"""Withhold the named operand and reborrow readings under adverse evidence."""
from collections import Counter
from copy import deepcopy
from dataclasses import replace
from observe_case import rb,base,Body,pointer_targets,only
import rv3_operand_order as op
import sys

sites=[
    ('arm_value_after_early_exit_1501',6,8,'q'),
    ('try_block_drops_1656',6,122,'q'),
    ('try_reassign_1151',8,8,'q'),
    ('known_bugs/1699_try_projected_place',5,9,'q'),
    ('geometry_1907/rv3_1907_2711_27_arrow_along_leg',9,8,'q'),
    ('combos/two_phase_fails_when_arg_borrows_into_call',3,27,'t'),
    ('let_else_borrow_ends_in_else_1573',7,97,'t'),
    ('try_reassign_1151',12,35,'t'),
    ('extended_temporary',6,114,'t'),
]

def inputs(root,name,body):
    d=rb.Drawing(root,root/(name+'.rs.z'))
    return Body(d,d.bodies[body],list(pointer_targets(d)))


def select(b,j,cat):
    if cat=='q':
        return only((t,ids,[first,receipt,*after]) for t,ids,first,receipt,after in op.questions(b) if ids[3]==j)
    return only((t,ids,[q for q in op.readings(b,t,ids,end,slot) if q])
                for t,ids,end,slot in op.string_flows(b) if ids[3]==j)


def challenges(ids,cat):
    j=ids[3]
    def block(b):
        return b.blocks[b.events[j]["at"][0]]
    yield 'callee',lambda b:block(b).update(callee='test::other')
    if cat=='q':
        read,put,arg,_,yes,no=ids
        yield 'branch',lambda b:block(b).update(lang=None)
        yield 'question owner',lambda b:b.d.hir.update(question=[])
        yield 'assigned place',lambda b:b.events[put]['place'].update(local=0)
        yield 'read place',lambda b:b.events[read]['place'].update(local=0)
        yield 'argument',lambda b:b.events[arg].update(ordinal=9)
        yield 'consumer',lambda b:b.events[arg]['place'].update(local=0)
    else:
        origin,first,arg,j,n,put,m,drop=ids
        yield 'overload',lambda b:block(b).update(call_source='Normal')
        yield 'input',lambda b:b.events[arg].update(type='&str')
        yield 'output',lambda b:b.events[j].update(type='&mut str')
        yield 'temporary',lambda b:b.events[origin]['place'].update(local=1)
        yield 'wrong loan',lambda b:b.events[first].update(loan=998)
        yield 'projection',lambda b:b.events[n]['place'].update(projection=[])
        yield 'permission',lambda b:b.events[n].update(kind='Mut')
        yield 'argument',lambda b:b.events[m].update(ordinal=10)
        yield 'stored value',lambda b:b.events[put]['place'].update(local=0)
        yield 'destructor',lambda b:b.events[drop].update(glue=False)
        yield 'drop place',lambda b:b.events[drop]['place'].update(local=0)


def main(root):
    trials=Counter()
    for name,bid,j,cat in sites:
        clean=inputs(root,name,bid)
        t,ids,parts=select(deepcopy(clean),j,cat)
        assert len(parts)>=2 and t.m.hit
        trials["positive"]+=1
        print(name,bid,j,cat,t.target,ids,parts,flush=True)
        for label,change in challenges(ids,cat):
            b=deepcopy(clean)
            change(b)
            other=select(b,j,cat)
            assert not other or other[1]!=ids or len(other[2])<len(parts),(name,bid,label,other and other[1:])
            trials[label]+=1
        for ref in parts:
            for s,(start,width) in enumerate(ref[1:]):
                b=deepcopy(clean)
                u=b.by_target[t.target]
                u.words[s][start]=('','Wrong effect.')
                result=select(b,j,cat)
                assert not result or ref not in result[2],(name,ref,result and result[1:])
                trials['words '+str(s)]+=1
        for change in [dict(local=0),dict(body=998)]:
            b=deepcopy(clean)
            u=b.by_target[t.target]
            u.m.binding=replace(u.m.binding,**change)
            other=select(b,j,cat)
            assert not other or other[0].target!=t.target,(name,change)
            trials['binding '+next(iter(change))]+=1
    print(sum(trials.values()),dict(sorted(trials.items())))


if __name__=="__main__":
    main(base/sys.argv[1])
