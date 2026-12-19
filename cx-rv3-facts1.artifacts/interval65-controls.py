"""Adverse replays on compiler inputs, named bindings and real browser text."""
from collections import Counter
from copy import deepcopy
from dataclasses import replace
import json,re,shutil,subprocess,sys,tempfile,zlib
from pathlib import Path
from xml.sax.saxutils import escape
from observe_case import Body,rb,base,pointer_targets,only
from links.svg_replays import words
import rv3_interval_order as sequence
import rv3_previous_loop as loop
import rv3_trait_objects as obj

def inputs(root, name, body):
    d=rb.Drawing(root,root/(name+'.rs.z'))
    return Body(d,d.bodies[body],list(pointer_targets(d)))

def alter(svg,m,fn):
    pattern=r'<[^<>]*\bdata-rv-id="(?:'+'|'.join(map(re.escape,{m.id,escape(m.id)}))+r')"[^<>]*>'
    out,n=re.subn(pattern,lambda r:fn(r[0]),svg)
    assert n==1 and out!=svg,m.id
    return out

loans=[
    ('advanced_deref2',3,27,66),
    ('book/c8_01_vec_new_push',3,15,50),
    ('arm_one_line_borrow_return_710',3,33,72),
    ('vfix5_chain_operand_conditions',16,1,2),
]
types=[
    ('rv3_issues/1704_fnonce_field_and_arg_reassign',5,32,30),
    ('ref_cast_borrow_1175',6,209,200),
    ('shapes/v13b_f01_dyn_box_largest',18,78,48),
    ('rv3_issues/1635_transitive_outlives',3,8,3),
    ('dyn_unsize_ref_var_947',6,9,4),
]
passes=[
    ('for_iterator_drop',3,359,360),
    ('for_iterator_drop',3,185,186),
    ('for_iterator_drop',3,186,186),
    ('for_iterator_drop',3,263,265),
    ('call_in_iter_loop',3,438,440),
]


def selected(b,i,n):
    sequence.borrows(b)
    return only(t.m for a,c,t,_,_ in sequence.separate(b)if (a,c)==(i,n))


def ordinary(root, trials):
    for name,body,i,n in loans:
        orig=inputs(root,name,body)
        for mut in ["control","wrong place","imaginary","wrong edge","wrong issue","wrong assignment",
                    "wrong key","repeat","duplicate","hidden","line","lane","binding","role",
                    "bad start 0","bad start 1","bad end 0","bad end 1","path 0","path 1"]:
            b=deepcopy(orig)
            q,e=b.events[i],b.events[n]
            m0=selected(deepcopy(orig),i,n)
            assert m0,(name,i,n)
            target=only(t for t in b.target if t.m.id==m0.id)
            twins=[t for t in b.target if t.m.handle==m0.handle and t.m.line==m0.line
                   and t.m.lane==m0.lane and t.m.role in ("dot","call") and t.m.words==m0.words]
            if mut=="wrong place":e["place"]={"local":0,"projection":[]}
            if mut=="imaginary":e["imaginary"]=True
            if mut=="wrong edge":e["successor"]=[0,0]
            if mut=="wrong issue":
                if q["loan"] is not None:
                    b.raw["loans"][q["loan"]]["at"]=[0,0]
                else:e["issue"]=[0,0]
            if mut=="wrong assignment":q["store"]={"local":0,"projection":[]}
            if mut=="wrong key":
                if q["loan"] is not None:e["loan"]+=500
                else:e["region"]+=500
            if mut=="repeat":target.words[0].extend(target.words[0][:])
            if mut=="duplicate":b.kind["LoanEnd"].append(n)
            if mut=="line":target.m=replace(target.m,line=target.m.line+100,end=target.m.end+100)
            if mut=="lane":target.m=replace(target.m,lane="other:3")
            if mut=="binding":target.m=replace(target.m,binding=None)
            if mut=="role":target.m=replace(target.m,role="line")
            if mut=="hidden":
                for t in b.d.marks:
                    if t.id==target.m.id or(t.role=='call'and t.handle==target.m.handle and t.line==target.m.line):
                        t.hit=False
                b=Body(b.d,b.raw,list(pointer_targets(b.d)))
            if mut.startswith(("bad","path")):
                style=int(mut[-1])
                positive=deepcopy(orig)
                sequence.borrows(positive)
                pair=only((left,right)for a,c,_,left,right in sequence.separate(positive)if (a,c)==(i,n))
                start=pair[int('end'in mut)][1+style][0]
                heading,clause=target.words[style][start]
                target.words[style][start]=(("In the None arm, ",clause)if mut.startswith("path")else(heading,"Elsewhere."))
            # Both hits can speak the same merged text. Change the same
            # premise on both, keeping independent unrelated marks intact.
            if mut!="hidden":
                for t in twins:
                    if t is target:continue
                    if mut=="line":t.m=replace(t.m,line=t.m.line+100,end=t.m.end+100)
                    if mut=="lane":t.m=replace(t.m,lane="other:3")
                    if mut=="binding":t.m=replace(t.m,binding=None)
                    if mut=="role":t.m=replace(t.m,role="line")
                    if mut=="repeat" or mut.startswith(("bad","path")):t.words=deepcopy(target.words)
            got=selected(b,i,n)
            assert bool(got)==(mut=="control"),(name,i,n,mut,got and got.id)
            trials["ordinary",mut]+=1
        print("ordinary",name,body,i,n,flush=True)


def typed(root,trials):
    for name,body,n,start in types:
        b=inputs(root,name,body)
        match=[(m,c)for m in b.d.marks if m.hit and 'trait object'in m.words[0]
               for c in obj.claims(b,m) if c[1]==n and c[2]==start]
        assert match,(name,body,n,start)
        m0=match[0][0]
        for mut in ('control','type','input','identity','operation','row','role'):
            b=inputs(root,name,body)
            m=only(m for m in b.d.marks if m.id==m0.id)
            if mut=="type":b.events[n]["type"]="&'?9 (dyn Other + '?4)"
            if mut=="input":
                a=only(b.peers(b.events[n]['at'],{"Copy","Move"}))
                b.events[a]['type']="&'?9 (dyn Other + '?4)"
            if mut=="identity":
                if b.events[start]["k"]=="CallResult":b.events[start]["callee"]="unrelated"
                else:b.d.hir["use"]=[]
            if mut=="operation":b.events[n]["op"]="Aggregate"
            if mut=="row":m=replace(m,line=m.line+1,end=m.end+1)
            if mut=="role":m=replace(m,role="line")
            assert bool(list(obj.claims(b,m)))==(mut=="control"),(name,n,mut)
            trials["type",mut]+=1
        print("type",name,body,n,start,flush=True)


def prior(root,trials):
    original=inputs(root,"call_in_iter_loop",3)
    both=[m for m in original.d.marks if m.hit and m.line==15 and m.role in ("dot","call")
          and m.binding and m.binding.local==79]
    assert len(both)==2 and all(w.startswith("After both iterators run out, ")
                                for m in both for w in m.words)
    trials["loop","two earlier iterators"]+=1
    for name,body,i,n in passes:
        orig=inputs(root,name,body)
        m0,ev=next((m,c)for m in orig.d.marks if m.hit and 'runs out of items' in m.words[0]
                    for c in loop.inputs(orig,m) if c[2:]==(i,n))
        line,call,k,to=ev[0]
        for mut in ('control','next','earlier extent','later extent','operand','iterator','source','role','row'):
            b=deepcopy(orig)
            m=only(m for m in b.d.marks if m.id==m0.id)
            if mut=="next":b.blocks[b.events[call]["at"][0]]["lang"]=None
            if mut=="earlier extent":b.site(call)["callsite"]=[0,1]
            if mut=="later extent":b.site(n)["callsite"]=[0,1]
            if mut=="operand":b.blocks[k]["tested"]=None
            if mut=="iterator":b.blocks[b.events[n]["at"][0]]["lang"]=None
            if mut=="source":
                if i!=n:b.d.hir["use"]=[]
                else:b.d.temp_bindings.clear()
            if mut=="role":m=replace(m,role="line")
            if mut=="row":m=replace(m,line=m.line+1,end=m.end+1)
            assert bool([q for q in loop.inputs(b,m)if q[2:]==(i,n)])==(mut=="control"),(name,i,n,mut)
            trials["loop",mut]+=1
        print("loop",name,ev,flush=True)


if __name__=="__main__":
    root=base/sys.argv[1]
    counts=Counter()
    ordinary(root,counts)
    typed(root,counts)
    prior(root,counts)
    print("compiler and placement replays",sum(counts.values()),dict(sorted(counts.items())))
