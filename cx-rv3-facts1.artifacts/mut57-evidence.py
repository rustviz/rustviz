"""Cross-check the mut-declaration delta with rustc's separate NLL dump.
Compare Gained ScopeEnd to StorageDead and the two halves of each drop to
the one drop terminator and its normal successor. Never count a site plus
a runtime event as two destructor calls.
"""
from observe_case import *
from collections import Counter
import json,runpy,sys,re
S=runpy.run_path(str(Path(__file__).with_name("order67-mir.py")))
tag,keys=sys.argv[1:3]
def pos(data,n):
    s=data[:n].decode()
    return str(s.count("\n")+1)+":"+str(len(s.rsplit("\n",1)[-1])+1)

counts=Counter()
destructors={}
for line in (base/keys).read_text().splitlines():
    suite,old,new,name,owner,key,k,row,prior,*_=line.split("\t")
    owner,key,row=map(int,(owner,key,row))
    assert (old,new)==("missing","stated") and prior=="[]"
    root=base/tag
    d=rb.Drawing(root,root/(name+".z"))
    b=Body(d,d.bodies[owner],list(pointer_targets(d)))
    b.prove()
    q=b.events[key]
    slot=q['place']['local']
    assert q['k']==k and q['place']==dict(local=slot,projection=[])
    claim,=[b.conclusions[n]for n in b.reasons[key]]
    target,full,short=claim[1][0]
    m=b.by_target[target].m
    h=m.handle
    assert m.line==m.end==row and m.role=='dot' and m.hit and len(claim[1])==1
    decl=m.binding
    assert d.dot_definitions[h,m.line,m.lane]==decl and decl.body==owner and decl.local==slot
    var,start,end=decl.name,decl.start,decl.stop
    a=start-4
    assert d.source[a:end].decode()=="mut "+var
    assert d.hir['editable'].count((start,end,decl.line,decl.line,1))==1
    decl_site,=[v for v in d.hir["let"] if v[4:6]==(a,end)]
    debug=b.v[slot]['names'][0]['source']
    assert debug['span']==[a,end] and not debug['macros'] and debug['callsite']==debug['span']
    raw,f=S['fetch'](dict(file=name,body=owner),tag)
    cite=pos(d.source,a)+": "+pos(d.source,end)
    match,=[t.strip() for t in f.text.splitlines()
            if f"debug {var} => _{slot};" in t and t.rstrip().endswith(":"+cite)]
    at=tuple(q["at"])
    op=f.code[at]
    if k=="ScopeEnd":
        assert op==f"StorageDead(_{slot});"
        assert full==short==[0,1]
    else:
        assert k in ("DropSite","RuntimeDrop")
        assert op.startswith(f"drop(_{slot}) -> [return: bb")
        normal,=S["successors"](f)[at]
        assert f.code[normal]==f"StorageDead(_{slot});"
        assert full==short==[0,2]
        destructors.setdefault((name,owner,at),set()).add(k)
    counts[k]+=1
    print(json.dumps(dict(file=name,body=owner,method=raw["name"],event=key,kind=k,
              hir=decl_site,declaration=d.source[a:end].decode(),debug=match,
              point=S['label'](at),instruction=op,mark=m.id,target=target,hit=m.hit,
              styles=m.words,quotes=[full,short]),ensure_ascii=False))
assert counts and all(x=={'DropSite','RuntimeDrop'} for x in destructors.values())
print(counts,'distinct drop instructions',len(destructors),file=sys.stderr)
