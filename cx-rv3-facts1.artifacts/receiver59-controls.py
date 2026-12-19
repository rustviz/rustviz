"""Two-phase receiver credit has to survive an independent positive
replay and disappear when one of the *two* references changes."""
from observe_case import Trial,summary,replace,counts,rb
from rv3_receiver_reads import saved_limits,inspect_saved
import sys


def run(spec):
    name,h,n,old,new,write,read,transfer,outer,last=spec
    a=Trial(saved_limits,name,h,n)
    inspect_saved(a.d)
    assert not a.d.issues,a.d.issues
    a.detach(0)
    marks=a.d.marks
    m=a.claim[1][0][0]
    for pos in (k for k,t in enumerate(marks) if t.words==marks[m].words):
        t=marks[pos]
        for style,seq in enumerate(a.b.by_target[pos].words):
            for _,*spans in a.claim[1]:
                i,w=spans[style]
                for k in range(i,i+w):
                    token=seq[k][1]
                    assert t.words[style].count(token)==1
                    words=list(t.words)
                    words[style]=words[style].replace(token,"This is false.")
                    changed=replace(t,words=words)
                    if pos==m:
                        a.reject([(marks,pos,changed)],"remove assertion "+str(style))
                    issues=a.d.issues
                    try:
                        a.d.issues=[]
                        marks[pos]=changed
                        inspect_saved(a.d)
                        assert a.d.issues,(pos,style,token)
                        counts["flag "+t.role+" "+str(style)]+=1
                    finally:
                        marks[pos]=t
                        a.d.issues=issues
    a.wording("push","pop",0)
    a.wording("len()","capacity()",0)
    a.wording("the old reference in","the new reference in",0)
    if last is not None:
        a.change(last,"also_defines",True)
        a.wording("the new reference in","the old reference in",0)
    a.change(n,"kind","Shared")
    a.change(n+1,"auto_ref",False)
    a.change(n+2,"also_defines",True)
    a.change(old,"place",a.b.events[new]["place"])
    a.change(new,"kind","Shared")
    a.change(write,"op","Cast")
    a.change(read,"kind","Mut { kind: Default }")
    a.change(read+1,"auto_ref",False)
    a.change(transfer,"ordinal",2)
    a.change(outer,"ordinal",1)
    _,_,activation,moved,*_=a.claim[0]
    end,=[i for i in a.b.kind["LoanEnd"] if a.b.events[i]["loan"]==a.b.events[n]["loan"]
          and a.b.events[i]["at"]==a.b.events[write]["at"]]
    a.change(activation,"loan",(a.b.events[n]["loan"]+1)%len(a.raw["loans"]))
    a.change(moved,"move_out",False)
    a.change(end,"imaginary",True)
    a.change(end,"successor",a.b.events[activation]["at"])
    loan=a.b.events[n]["loan"]
    a.reject([(a.raw["loans"][loan],"activate",a.b.events[n]["at"])],"borrowck activation")
    a.reject([(a.raw["indexed"],str(a.b.events[n]["region"]),"")],"region")
    a.reject([(a.raw,"region_exits",a.raw["region_exits"]+[[a.b.events[end]["successor"],loan]])],"real expiry")
    a.reject([(a.d.hir,"use",[])],"hir")
    a.reject([(a.d.hir,"application",[])],"source of method")


run(("known_bugs/1621_two_phase_reborrow",4,98,96,101,105,109,113,120,111))
run(("nrfix2_twophase_repoint",7,21,19,24,28,32,36,43,34))
if len(sys.argv)>2:
    sys.argv[1]=sys.argv[2]
    run(("generated/proof_inputs",6,8,5,11,15,18,21,27,None))
summary()
