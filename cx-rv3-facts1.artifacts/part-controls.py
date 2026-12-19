"""Try to treat two fields as one, read through the wrong reference or change the loop."""
from observe_case import Trial,summary,counts
from rv3_contact import loop_declarations
from rv3_transfers import transfers,tuple_fields

def trial(name,body,i,n,origin):
    a=Trial(transfers,name,body,n)
    assert list(a.claim[0])==[i,n]
    a.detach(0)
    a.change(n,'ordinal',1)
    a.change(n,'op','Cast')
    a.change(n,'copy_type',not a.b.events[n]['copy_type'])
    a.change(n,'type','char')
    a.change(i,'type','char')
    a.change(origin,'type','std::option::Option<(char, bool)>')
    a.change(origin,'successor',[0,0])
    p=a.b.events[n]['place']
    for path in ([dict(downcast=0),dict(field=0),*p['projection'][2:]],
                 [dict(downcast=1),dict(field=1),*p['projection'][2:]],
                 [dict(downcast=1),dict(field=0)]):
        a.change(n,'place',dict(local=p['local'],projection=path))
    return a

def change_path(a,n,*steps):
    p=a.b.events[n]['place']
    q=[dict(field=x) if type(x)==int else x for x in steps]
    a.change(n,'place',dict(local=p['local'],projection=p['projection'][:2]+q))

assert tuple_fields('(Option<(u8, i32)>, &mut String)')==('Option<(u8, i32)>','&mut String')
for bad in ['(A, B, C)','(A, B), C)','(A, (B, C)','A, B','(A, B>','(A, )']:
    assert not tuple_fields(bad)
    counts['not a pair']+=1

a=trial('adapter_loops_on_mut_1066',12,48,49,32)
a.wording('second field','first field',0)
a.wording('mutable reference moved','immutable reference copied',0)
a.change(49,'move_out',[])
change_path(a,49,0)
change_path(a,49,1,'deref')
# A competing assignment to the very same field cannot be skipped.
change_path(a,47,1)
change_path(a,47,0,'deref')
a=trial('adapter_loops_on_mut_1066',8,85,86,63)
a.wording('immutable reference copied','mutable reference moved',0)
# _16.Some.0.0 and _16.Some.0.1 are disjoint, _16.Some.0 is a prefix.
change_path(a,84,1)
change_path(a,84)
change_path(a,84,2)
a.change(84,'move_out',[])
a.change(84,'op','Call')
a.change(84,'type','&i32')
a.change(83,'place',a.b.events[85]['place'])
# The later write through x is harmless. Rebinding x would violate
# the requirement of a unique root definition for a sibling.
a.change(107,'place',dict(local=21,projection=[]))
a=trial('for_tuple_pattern_move',3,155,156,143)
a.wording('second field of','first field of',0)
a.wording('the pair’s second','the pair’s first',0)
change_path(a,156,1,0)
change_path(a,156,0,1)
change_path(a,154,1)
change_path(a,154,1,1)
change_path(a,152,1)
change_path(a,152,1,1)
m=a.d.marks[a.claim[1][0][0]]
assert m.binding.local==57
links=a.d.tokens[m.handle]
try:
    a.d.tokens[m.handle]=set()
    assert (m.handle,m.line) not in loop_declarations(a.d)
    counts['nested no token']+=1
finally:
    a.d.tokens[m.handle]=links
a=trial('shared_iter_loop_1081',9,42,43,34)
a.wording('copied through','moved through',0)
change_path(a,43,0)
change_path(a,43,'deref','deref')
a=trial('book/c4_07_first_word_loop',3,56,57,43)
change_path(a,57,1)
a.wording('second field','first field',0)
a=trial('combos/let_else_continue_loop_local_drop',8,27,28,17)
a.wording('the Option moved','the String moved',0)
a.wording('the Option moved','the Option copied',0)
summary()
