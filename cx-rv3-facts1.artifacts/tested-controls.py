"""Change the result, switch, guard, field, outcome and physical path."""
from observe_case import Trial,summary,replace,sys
from rv3_end_origins import distinguish,chain_binding


def isolate(role):
    def run(b):
        for index in (b.participants,b.overlays):
            for k,views in index.items():
                index[k]=[v for v in views if v.m.role==role]
        distinguish(b)
    return run


for n,issue,result,read,choice,name in [
        (66,50,61,64,"None","first"),(70,50,61,64,"Some","first"),
        (96,80,91,94,"None","last"),(100,80,91,94,"Some","last")]:
    for role in (["dot","arrow"] if choice=="Some" else ["dot"]):
        a=Trial(isolate(role),"known_bugs/1686_nested_chain",3,n)
        assert chain_binding(a.b,n)[1][1]==choice
        a.change(issue,"kind","Mut")
        a.change(result,"place",dict(local=0,projection=[]))
        a.change(read,"input",dict(local=0,projection=[]))
        a.change(n,"successor",[0,0])
        a.wording(name+" returns",("last" if name=="first" else "first")+" returns",0)
        a.wording("returns "+choice,"returns "+("None" if choice=="Some" else "Some"),0)
        z=a.claim[1][0][0]
        m=a.d.marks[z]
        if role=="dot":
            a.detach(0)
            prefix=m.lane[:-1]
            a.reject([(a.d.marks,z,replace(m,lane=prefix+("1" if choice=="Some" else "0")))],"opposite lane")
        else:
            peer=next(q for q in a.d.marks if q.role==role and q.line==m.line and q.id.startswith(("x2>" if name=="last" else "y2>")))
            a.reject([(a.d.marks,z,replace(m,endpoints=peer.endpoints))],"other binding")


for role in ("dot","call"):
    for i,fail,success,first,second,slot in [
            (8,87,94,"a","b",0),(24,62,69,"b","a",1),(40,73,80,"b","a",0)]:
        a=Trial(isolate(role),"combos/option_box_or_pat_with_guard_on_pair",3,fail)
        assert set(a.claim[0])=={i,i+1,i+2,fail,success}
        a.change(i,"place",dict(local=1,projection=[dict(field=1-slot),dict(downcast=1),dict(field=0)]))
        a.change(i,"kind","Mut")
        a.change(fail,"successor",[0,0])
        a.change(success,"successor",[0,0])
        a.change(success,"loan",6 if i==8 else 0)
        a.wording("for "+first+" ends","for "+second+" ends",0)
        a.wording("on both paths","on one path",0)
        a.wording("pair."+str(slot),"pair."+str(1-slot),0)
        z=a.claim[1][0][0]
        m=a.d.marks[z]
        a.reject([(a.d.marks,z,replace(m,lane="4.0" if first=="a" else "4.1"))],"wrong match arm")
        if role=="dot":
            a.detach(0)


if len(sys.argv)<3:
    for role in ("dot","call"):
        for n,method in [(338,"first"),(376,"last")]:
            a=Trial(isolate(role),"generated/seed97001_000415",23,n,tag="generated-"+sys.argv[1])
            z=a.claim[1][0][0]
            m=a.d.marks[z]
            assert m.line==50
            a.reject([(a.d.marks,z,replace(m,line=47,end=47))],"earlier loop")
            a.wording(method+" returns None",method+" returns Some",0)
summary()
