"""Keep each end at the selected entry, including its parent,
actual loop close, slice length check and receiver of the if-let."""
from observe_case import Trial,summary,replace,sys
from rv3_end_origins import placement,distinguish
for num,owner,n,expected,wrong,token,edit in [
        (61,20,91,"else entry on false","51.0/75.1","flag is false","flag is true"),
        (148,22,232,"loop exit within an arm","81.0","(n < 3) is false","n < 3"),
        (202,18,207,"else entry on false","20.1/185.0","on L41","on L45"),
        (442,20,500,"empty slice arm","472.1","slice is empty","slice is nonempty"),
        (2323,15,98,"let-else failure entry","82.1","matching None","matching Some"),
        (3217,12,174,"else entry on None","114.0","In the None arm","In the Some arm")]:
    def dots(b):
        for k,v in b.participants.items():
            b.participants[k]=[t for t in v if t.m.role=="dot"]
        distinguish(b)
    a=Trial(dots,"generated/seed97001_%06d"%num,owner,n,tag="generated-"+sys.argv[1])
    ix=a.claim[1][0][0]
    m=a.d.marks[ix]
    assert placement(a.b,n,m)==expected,(num,placement(a.b,n,m))
    a.detach(0)
    a.wording(token,edit,0)
    a.change(n,"successor",[0,0])
    a.reject([(a.d.marks,ix,replace(m,lane=wrong))],"alternative arm or parent")
    a.reject([(a.d.marks,ix,replace(m,line=m.line+1,end=m.line+1))],"interior")
    if num==202:
        a.wording("s.len() > 1","x.len() > 1",0)
        a.wording("is false","is true",0)
        direct=Trial(distinguish,"generated/seed97001_000202",owner,n,
                     tag="generated-"+sys.argv[1],carrier="call")
        other=direct.d.marks[ix]
        direct.reject([(direct.d.marks,ix,replace(other,lane=wrong))],"shared call wrong arm")
    if num==148:
        a.reject([(a.d.strokes,i,(replace(u,line=u.line+1),z)) for i,(u,z) in enumerate(a.d.strokes)
                  if u.handle==m.handle and u.binding==m.binding and (u.line,u.end)==(47,51)],"wrong loop extent")
    if num==442:
        a.change(n,"imaginary",True)
summary()
