"""Rebuild both assignment orders and their underlying edges after
changing a premise. Use the independent event list and pointer hits."""
from observe_case import rb,sys,base,Body,pointer_targets,replace,counts,summary,Trial
from rv3_overwrites import sequence,series,step,attached,same_place,plain_drop,ord_name
from rv3_destruction import drops

def read(name,body,column,line):
    root=base/sys.argv[1]
    d=rb.Drawing(root,root/(name+".rs.z"))
    ts=list(pointer_targets(d))
    b=Body(d,d.bodies[body],ts)
    m,=[t.m for t in ts if t.m.role=="dot" and t.m.column==column and t.m.line==line]
    return b,m

def test(rule,table,key,bad,what):
    before=table[key]
    assert rule() and bad!=before
    try:
        table[key]=bad
        assert not rule(),(key,before,bad,what)
        counts[what]+=1
    finally:
        table[key]=before

for name,body,col,line,pairs in [
    ("edition2024/assignment_review_p4",9,"a",14,[(31,32),(40,41)]),
    ("known_bugs/1645_move_then_two_reassigns",3,"s",7,[(6,7),(14,15)]),
    ("rv3_issues/1723_five_calls_one_line",4,"s",3,[(2,3),(10,11),(18,19),(26,27)]),
    ("edition2024/assignment_replacements_p4",19,"pair.right",66,[(14,15),(36,37)])]:
    b,m=read(name,body,col,line)
    assert series(b,m)==[(i,j,col)for i,j in pairs]
    for words in m.words:
        assert sequence(b,m,words)
        counts["positive"]+=1
        for field,bad in [('column','x'),('line',m.line+1),('end',m.end-1),
                          ('binding',replace(m.binding,body=body+1)),('hit',None),('role','fn')]:
            assert not sequence(b,replace(m,**{field:bad}),words)
            counts[field]+=1
    def check():
        return all(sequence(b,m,text)for text in m.words)
    for pos,(i,j) in enumerate(pairs):
        q=ord_name(pos)
        e=b.events[i]
        after="After the "+q+" reassignment, "
        before="Before the "+q+" reassignment, "
        assert step(b,j,m,after) and not step(b,i,m,after) and not step(b,j,m,before)
        counts["confused time"]+=2
        assert not step(b,j,m,"After the "+ord_name((pos+1)%len(pairs))+" reassignment, ")
        counts["wrong ordinal"]+=1
        test(check,e,"normal",[0,0],"drop continuation")
        test(check,e,"replace",False,"replacement")
        test(check,b.pred,tuple(e["normal"]),{(0,0),tuple(e["at"])},"join")
        test(check,b.events[j],"place",dict(local=1+e['place']['local'],projection=[]),"different slot")
        if col=="pair.right":
            test(check,b.events[j],"place",dict(local=e["place"]["local"],projection=[dict(field=0)]),"other field")
            source=(13,35)[pos]
            assert step(b,source,m,after) and not step(b,(35,13)[pos],m,after)
            test(lambda:step(b,source,m,after),b.events[source],"copy_type",True,"copy")
        run=plain_drop(b,i)
        if run is None:
            test(check,e,"absent",[],"occupied")
            test(check,e,"drop_live",True,"drop retained")
        else:
            assert step(b,i,m,before)
            test(check,b.events[run],"glue",False,"missing destructor")
            test(check,b.events[run],"cleanup",True,"cleanup only")

# The RHS's last row belongs to the assignment of this exact HIR
# operand. A new binding or even a one-byte change must invalidate it.
b,m=read("known_bugs/1677_drop_holder_rhs",23,"p.h",87)
assert attached(b,38,m)=="p.h" and same_place(b,38)==39
counts["positive"]+=1
check=lambda:attached(b,38,m)=="p.h"
for line in (84,86,88):
    assert not attached(b,38,replace(m,line=line,end=line))
    counts["unrelated row"]+=1
for pos in (1,3,4,6,7,11,13):
    ops=b.d.hir["operation"]
    edited=[tuple(v+(i==pos) if isinstance(v,int) else v for i,v in enumerate(op))for op in ops]
    test(check,b.d.hir,"operation",edited,"HIR "+str(pos))
for f,body,event in [("vfix2_list_append_cursor",6,36),("vfix2_tree_insert_cursor",7,58)]:
    a=Trial(drops,f,body,event)
    a.detach(0)
    a.wording("After the loop ends on None","After the loop ends on Some",0)
    a.change(event,"normal",[0,0])
    a.change(event,"replace",False)
    a.change(6,"input",dict(local=1,projection=[]))
summary()
