"""Separate the two sides of a bend on the final drawing.

An end-of-borrow dot and a merge can share a source row. Projecting
both pieces down to just the row numbers loses the distinction. Recover
centres and dot positions from SVG, then use the separate rustc cursors
and the normal graph. Do not read producer witnesses or cut identifiers.
"""
from collections import defaultdict
from rv3_observe import only


def point(e, x, y):
    return float(e.get(x)), float(e.get(y))


def axis(e):
    if e.get("transform") or not e.get("points"):
        return
    vertices = [tuple(map(float, v.split(","))) for v in e.get("points").split()]
    if len(vertices) != 4:
        return
    a, b, c, d = vertices
    def mid(x,y):
        return tuple((u+v)/2 for u,v in zip(x,y))
    return mid(a,d), mid(b,c)


def corridor(b, start):
    """Up to and including the first real merge on a linear continuation."""
    seen = set()
    out = []
    q = start
    while q not in seen and q in b.site:
        seen.add(q)
        out.append(q)
        if len(b.incoming[q]) > 1:
            return out
        q = only(b.edges[q])
    return []


def release(b, m, arm):
    l = m.binding.local
    p = (str(l),)
    cases = set()
    for q,(x,z,a,h) in b.site.items():
        if a != h or a != m.end or not arm[0] <= x < z <= arm[1]:
            continue
        op = only(e for e in b.ops[q] if e["k"] in ("CallResult", "DropSite"))
        t = only(b.edges[q])
        if not op or not t or t[1] or b.incoming[t] != {q}:
            continue
        for e in b.ops[q]:
            if (e["k"] != "LoanEnd" or e.get("imaginary") or e.get("successor") != list(t)
                    or e.get("loan") not in b.f.loans or e["place"]["local"] != l):
                continue
            k = e["loan"]
            start, kind, source, holder = b.f.loans[k]
            if (kind not in ("exclusive","shared") or start not in b.site
                    or source not in (p,p+("*",)) or not b.dominates(start,q)
                    or not b.f.at(q)[3] & (1<<k) or b.f.at(t)[3] & (1<<k)):
                continue
            cases.add((q,t,k))
    case = only(cases)
    if case is None:
        return
    q,t,k = case
    path = corridor(b,t)
    if not path or len(path)<2 or any(b.f.at(r)[3] & (1<<k) for r in path):
        return
    if any(e["place"]["local"]==l for r in path[:-1] for e in b.ops[r]):
        return
    before = b.predict(p,q,False)
    if before not in ("partial","revoked") or {b.predict(p,r,False) for r in path}!={"full"}:
        return
    event = "static_reacquire" if before=="partial" else "mutable_reacquire"
    return (event, [q], path)


def released_at_entry(b,m,arm):
    """On a false switch edge into an empty else even the first
    portion is after the release. Check the edge before both pieces."""
    if arm[-1]!="else" or arm[:4] not in b.d.hir["block"]:
        return
    l=m.binding.local
    p=(str(l),)
    entry=only(q for q,site in b.site.items() if site[:2]==arm[:2] and q[1]==0)
    if not entry:
        return
    gate=only(b.incoming[entry])
    if not gate or not b.r["blocks"][gate[0]].get("switch") or b.site[gate][:2]!=arm[8:10]:
        return
    loan=only(e["loan"] for e in b.ops[gate] if e["k"]=="LoanEnd"
              and e["place"]["local"]==l and not e.get("imaginary")
              and e.get("successor")==list(entry) and e.get("loan") in b.f.loans)
    if (loan is None or b.f.loans[loan][1:3]!=("shared",p+("*",))
            or not b.f.at(gate)[3] & (1<<loan)):
        return
    path=corridor(b,entry)
    # The empty block produces the unit value of the if expression.
    # Require the compiler's unit assignment at the whole block, then
    # only a terminator before merging. A statement, call, write to
    # the subject, or explicit unit literal cannot take this route.
    result=only(b.ops[entry])
    if (len(path)!=3 or path[1]!=(entry[0],1) or b.ops[path[1]]
            or not result or result["k"]!="Assignment" or not result["constant"]
            or not result["unit"] or result["unit_literal"] or result["type"]!="()"
            or result["place"]["local"]==l or result["place"]["projection"]
            or any(b.predict(p,q,False)!="full" or b.f.at(q)[3] & (1<<loan) for q in path)):
        return
    return "static_reacquire",[entry],path


def break_cleanup(b,m,dot,arm):
    """A destructor at a brace can run as part of taking a break.
    Verify the operand, loan, guard, normal successor and both dots.
    Source row alone would select the cut before the destructor."""
    d=b.d
    h=m.binding
    p=(str(h.local),)
    jump=only(v for v in d.hir["break"] if v[2]==v[3]==m.line and arm[0]<=v[0]<v[1]<=arm[1])
    if not jump:
        return
    loop=only(v for v in b.loops if v[0]<jump[0]<jump[1]<v[1] and v[3]==m.end)
    if not loop:
        return
    value=only(q for q,(a,z,_,_) in b.site.items() if jump[0]<a<z<=jump[1]
               and any(e["k"]=="Move" and e["move_out"] for e in b.ops[q]))
    if not value:
        return
    q=only(b.edges[value])
    if not q or b.site[q][1]!=loop[1] or b.site[q][2]!=m.end:
        return
    drop=only(e for e in b.ops[q] if e["k"]=="DropSite" and e["drop_live"] and not e["replace"])
    t=only(b.edges[q])
    if not drop or not t or b.incoming[t]!={q} or drop["normal"]!=list(t):
        return
    g=drop["place"]["local"]
    loan=only(e["loan"] for e in b.ops[q] if e["k"]=="LoanEnd" and not e.get("imaginary")
              and e["place"]["local"]==h.local and e["successor"]==list(t)
              and e["loan"] in b.f.loans)
    if loan is None:
        return
    issue,kind,source,held=b.f.loans[loan]
    if (source!=p or kind!="exclusive" or len(held)!=1 or issue[0]!=q[0]
            or not issue[1]<value[1] or not b.f.at(q)[3] & (1<<loan)
            or b.f.at(t)[3] & (1<<loan)):
        return
    # The Guard stores the reborrow of the exact loan, via a
    # compiler temporary. Do not identify the guard by its name.
    writes=[(pt,e) for pt,events in b.ops.items() for e in events
            if e["k"]=="Assignment" and e["place"]==drop["place"] and pt in b.site]
    if len(writes)!=1:
        return
    put,op=writes[0]
    record=op.get("aggregate") or {}
    if (not record.get("destructor") or record.get("arity")!=1 or put[0]!=issue[0]
            or not issue[1]<put[1]<value[1]):
        return
    arg=only(e for e in b.ops[put] if e["k"]=="Move" and e["move_out"])
    if not arg or not only(e for pt in b.site if pt[0]==put[0] and issue[1]<pt[1]<put[1]
            for e in b.ops[pt] if e["k"]=="Reservation"
            and e["place"]==dict(local=int(held[0]),projection=["deref"]) and e["store"]==arg["place"]):
        return
    def shown(local):
        return only(v for v in d.marks if v.role=="dot" and v.line==m.line and v.hit
                    and v.binding and v.binding.body==h.body and v.binding.local==local)
    end=shown(h.local)
    guard=shown(g)
    if (not end or not guard or end.id!=dot.get("data-rv-id") or end.lane!=m.lane
            or not all("ends after this step." in s for s in end.words)
            or not all("dropped." in s for s in guard.words)):
        return
    if not any(e["k"]=="ScopeEnd" and e["place"]==drop["place"] for e in b.ops[t]):
        return
    if [b.predict(p,r,False) for r in (value,q,t)]!=["revoked","revoked","full"]:
        return
    return value,q,t


def transfer(b, m, arm):
    """Both alternatives reach the same inner merge. Only one
    entered the call with the unique MoveOut of the owner."""
    local = m.binding.local
    p = (str(local),)
    at = only(q for q,(a,z,l,h) in b.site.items()
              if l==h==m.end and arm[0]<=a<z<=arm[1] and any(
                  e["k"]=="Move" and e["move_out"] and e["place"]==dict(local=local,projection=[])
                  for e in b.ops[q]))
    if not at:
        return
    branch = only(b.incoming[at[0],0])
    if (not branch or not b.r["blocks"][branch[0]].get("switch")
            or not arm[0]<=b.site[branch][0]<b.site[branch][1]<=arm[1]
            or b.predict(p,branch,False)!="full" or b.predict(p,at,False)!="full"
            or b.predict(p,at,True)!="uninit"):
        return
    paths=[corridor(b,t) for t in b.edges[branch]]
    if len(paths)!=2 or any(len(path)<2 for path in paths):
        return
    join=paths[0][-1]
    if paths[1][-1]!=join or b.incoming[join]!={path[-2] for path in paths}:
        return
    send=only(path for path in paths if at in path)
    if not send or not any(e["k"]=="CallResult" for q in send[send.index(at)+1:-1] for e in b.ops[q]):
        return
    if any(b.predict(p,path[-2],False)!=("uninit" if at in path else "full") for path in paths):
        return
    following=corridor(b,only(b.edges[join]))
    after=[join,*following]
    if not following or any(b.predict(p,r,False)!="uninit" for r in after):
        return
    mask=b.f.places.get(p,0)
    for r in after:
        present,absent,dead,_=b.f.at(r)
        if (not present & mask or not absent & mask or dead & (1<<local)):
            return
    return "move branch_join",[branch,at],after


def captions(b,m,state):
    """These conclusions assert availability or a specific restriction.
    Check both styles, including text on a covered rail."""
    key=m.binding
    name=m.column
    if not any(m.words):
        return False
    if state=="uninit":
        return m.words==[f"{name} may have been moved out on an earlier path, so you can’t read it here.",
                         f"{name} may have moved. No read here."]
    if state=="full":
        v=b.r["vars"][key.local]
        if v["ref"] and not v["immutable_ref"]:
            return m.words==[f"{name} holds a mutable reference here.",f"{name} holds a mutable reference."]
        ty=v["ty"].split("<",1)[0].rsplit("::",1)[-1]
        return not v["ref"] and not v["copy_type"] and m.words==[f"{name} owns its {ty}."]*2
    if state=="revoked":
        return (("mutable borrow" in m.words[0] or "mutably borrowed" in m.words[0])
                and ("can’t use" in m.words[0]) and ("No direct access" in m.words[1]
                or "can’t use" in m.words[1]) and all(name in t for t in m.words))
    if state=="partial":
        return all("immutable" in t.lower() or "immutably" in t for t in m.words)


def inspect(d, exported, readers, make):
    groups=defaultdict(list)
    for m,e in d.strokes:
        if m.role=="branch_line" and m.handle and m.lane and m.binding and m.line<m.end:
            groups[m.handle,m.lane,m.line,m.end].append((m,e))
    dots=defaultdict(list)
    for n in d.panel.iter():
        if n.get("data-rv-kind")=="dot" and n.get("cx") and not n.get("transform"):
            dots[n.get("data-hash"),point(n,"cx","cy")].append(n)
    verified={}
    d.bends=[]
    d.break_ends=[]
    for (handle,lane,lo,hi),items in groups.items():
        polygons=[(m,e,axis(e)) for m,e in items if e.get("points")]
        if len(polygons)==1:
            m,e,line=polygons[0]
            if not line or line[0][0]!=line[1][0] or line[0][1]>=line[1][1]:
                continue
            dot=only(dots[handle,line[0]])
            arm=d.leg(m)
            if (dot is None or dot.get("data-rv-event")!="mutable_reacquire" or not arm
                    or not any(x[2]==lo for x in d.hir["break"])):
                continue
            owner=m.binding.body
            if owner not in readers:
                readers[owner]=make(d,owner,exported[owner])
            b=readers[owner]
            cuts=break_cleanup(b,m,dot,arm)
            if cuts:
                d.break_ends.append((m.id,cuts))
                for k,n in items:
                    if n is e or k.id==m.id+"/line" and (point(n,"x1","y1"),point(n,"x2","y2"))==line:
                        if not captions(b,k,"full"):
                            d.flag(k,"break end words",[line,cuts])
                        verified[id(n)]=("after break cleanup",[(cuts[-1],False)])
                        d.stats["break cleanup pieces"]+=1
            continue
        if len(polygons)!=2 or any(not g for _,_,g in polygons):
            continue
        polygons.sort(key=lambda s:s[2][0][1])
        (a,ae,(start,mid)),(z,ze,(bend,end))=polygons
        if (not start[1]<mid[1]<end[1] or start[0]!=mid[0] or mid!=bend or mid[0]==end[0]
                or a.binding!=z.binding or a.column!=z.column or z.binding.name!=z.column):
            continue
        arm=d.leg(z)
        dot=only(dots[handle,mid])
        outer=only(dots[handle,end])
        if (not arm or dot is None or outer is None
                or outer.get("data-rv-event")!="branch_join"):
            continue
        event=dot.get("data-rv-event")
        if event not in ("move branch_join","mutable_reacquire","static_reacquire"):
            continue
        if arm[-1]=="skip" and arm[0]==arm[1] and hi==arm[3]:
            # Both pieces are the gray route outside a skipped body.
            # Keep the ordinary gray checks on every painted piece.
            expected="Gray lines skip code outside the path that skips the if body."
            if all(e.get("data-rv-state","").endswith("_gray") and m.words==[expected]*2 for m,e in items):
                d.stats["skip across end dot"]+=1
                continue
        owner=z.binding.body
        if owner not in readers:
            readers[owner]=make(d,owner,exported[owner])
        b=readers[owner]
        test=transfer if event=="move branch_join" else release
        proof=test(b,z,arm) or released_at_entry(b,z,arm)
        if (proof is None or proof[0]!=event or any(n.get("data-rv-line")!=ze.get("data-rv-line-end")
                    for n in (dot,outer))):
            d.flag(z,"unresolved bend",[lo,hi,mid,end,event])
            continue
        d.bends.append((z.id,event,proof[1],proof[2]))
        for which,(m,e,geometry) in enumerate(polygons,1):
            pts=[(q,False) for q in proof[which]]
            state=only({b.predict((str(m.binding.local),),*pt) for pt in pts})
            if not state:
                d.flag(m,"conflicting bend cuts",pts)
                continue
            for k,n in items:
                if not (n is e or k.id.startswith(m.id+"/") and n.get("data-rv-part") in ("line","side1","side2")):
                    continue
                if not captions(b,k,state):
                    d.flag(k,"bend words",[state,event,geometry,pts])
                verified[id(n)]=("bend "+("approach" if which==1 else "exit"),pts)
                d.stats["bend "+event+" pieces"]+=1
    return verified
