"""Check restrictions on field reborrows from the source side.

Reconstruct the source gaps from real edges. For each, walk *backwards*
to an issue, a real end, or entry. Refuse an ambiguous join or a second
definition of the reference on an intervening path. This traversal uses
the raw exported loan operations. The separate stroke reader also has a
borrowck cursor, and checks index, mode and complete projection with it.
"""
from bisect import bisect_right
from collections import defaultdict

def label(p):
    return "bb%d[%d]" % tuple(p)


def captured_member(body,r):
    """Verify that a mutable temporary is stored in a closure slot."""
    if r["kind"]!="Mut { kind: ClosureCapture }" or r["store"]["projection"]:
        return
    v=body["vars"][r["store"]["local"]]
    if not v["ref"] or v["immutable_ref"] or not v["ty"].startswith("&mut ") or v["copy_type"]:
        return
    b,j=r["at"]
    if body["blocks"][b]["end"][1]<j+2:
        return
    a=body["sites"][label((b,j))]
    if a["macros"] or a!=body["sites"][label((b,j+1))]:
        return
    refs=[e for e in body["events"] if e["k"]=="Assignment" and e["at"]==[b,j]
          and e["op"]=="Ref" and e["place"]==r["store"]]
    news=[e for e in body["events"] if e["k"]=="Assignment" and e["at"]==[b,j+1]
          and (e.get("aggregate") or {}).get("kind")=="closure"]
    inputs=[e for e in body["events"] if e["k"]=="Move" and e["at"]==[b,j+1]
            and e.get("op")=="Aggregate" and e["place"]==r["store"] and not e["copy_type"]]
    if (len(refs)==len(news)==len(inputs)==1 and refs[0]["type"]==inputs[0]["type"]
            and 0<=inputs[0]["ordinal"]<news[0]["aggregate"]["arity"]):
        return (b,j+1),(b,j+2)


def boundaries(raw,body,lo,hi,local=None):
    incoming=defaultdict(set)
    gaps=defaultdict(set)
    start=[0]+[i+1 for i,c in enumerate(raw) if c==10]
    for block in body["blocks"]:
        if not block["real"] or block["cleanup"]:
            continue
        b,last=block["end"]
        for j in range(last+1):
            p=b,j
            site=body["sites"][label(p)]
            finish=bisect_right(start,site["callsite"][1])
            links=block["targets"] if j==last else [(b,j+1)]
            for q in map(tuple,links):
                target=body["blocks"][q[0]]
                if target["cleanup"] or not target["real"]:
                    continue
                incoming[q].add(p)
                begins=body["sites"][label(q)]["line"]
                if finish<begins:
                    for n in (finish,begins-1):
                        if lo<=n<hi:
                            gaps[n].add(q)
    if not gaps and hi==lo+1 and local is not None:
        # A whole-block span on the implicit unit result doesn't
        # advance the source row. Find the real end of this exact
        # slot on the following edge. Include both cuts, so an
        # intervening loan end or move invalidates a claim.
        for event in body["events"]:
            if event["k"]!="ScopeEnd" or event.get("place")!=dict(local=local,projection=[]):
                continue
            b,i=event["at"]
            if i<2 or incoming[b,i]!={(b,i-1)} or incoming[b,i-1]!={(b,i-2)}:
                continue
            end=body["sites"][label((b,i))]
            result=body["sites"][label((b,i-1))]
            earlier=body["sites"][label((b,i-2))]
            if (end.get("ends_slot")!=local or end["line"]!=hi or
                    any(s["macros"] for s in (end,result,earlier)) or
                    bisect_right(start,earlier["callsite"][1])!=lo or
                    not result["callsite"][0]<=earlier["callsite"][0]
                        <earlier["callsite"][1]<result["callsite"][1]==end["callsite"][1]):
                continue
            prior=[e for e in body["events"] if e["at"]==[b,i-1]]
            if (len(prior)==1 and prior[0]["k"]=="Assignment" and prior[0].get("unit")
                    and prior[0].get("constant") and prior[0]["place"]["local"]!=local):
                gaps[lo].update(((b,i-1),(b,i)))
    if local is not None and body["vars"][local]["arg"]:
        if not gaps and hi==lo+1:
            # The last expression of a for body may have type unit.
            # Its implicit result precedes destruction of an iteration
            # slot. The incoming reference must still hold at both.
            for event in body["events"]:
                if not (event["k"]=="Assignment" and event.get("constant")
                        and event.get("unit") and event["place"]["local"]!=local):
                    continue
                b,j=event["at"]
                if (not j or incoming[b,j]!={(b,j-1)} or incoming[b,j+1]!={(b,j)}
                        or not body["blocks"][b]["real"] or body["blocks"][b]["cleanup"]):
                    continue
                earlier,result,end=(body["sites"][label((b,i))] for i in (j-1,j,j+1))
                if (end.get("ends_slot") in (None,local) or "Desugaring(ForLoop)" not in end["lowering"]
                        or any(x["macros"] for x in (earlier,result,end))
                        or bisect_right(start,earlier["callsite"][1])!=lo
                        or bisect_right(start,end["callsite"][1])!=hi
                        or not end["callsite"][0]<=result["callsite"][0]<=earlier["callsite"][0]
                               <earlier["callsite"][1]<result["callsite"][1]==end["callsite"][1]):
                    continue
                gaps[lo].update(((b,j),(b,j+1)))
        if lo in gaps and hi-1 in gaps and len(gaps)<hi-lo:
            # A multi-line closure's statements are not executed at
            # creation. Check the typed store into the closure and the
            # next point in the parent, never a later call of the body.
            candidates=[]
            for r in body["loans"]:
                if r["place"]["local"]!=local:
                    continue
                pair=captured_member(body,r)
                site=body["sites"][label(r["at"])]
                if pair and site["line"]==lo and bisect_right(start,site["callsite"][1])==hi-1:
                    candidates.append(pair)
            if len(candidates)==1:
                for n in range(lo+1,hi-1):
                    if n not in gaps:
                        gaps[n].update(candidates[0])
    if len(gaps)!=hi-lo or not gaps:
        return None
    return incoming,sorted(set().union(*gaps.values()))


def status(incoming,point,issue,ends,writes):
    work=[point]
    seen=set()
    found=set()
    while work:
        q=work.pop()
        if q in seen:
            continue
        seen.add(q)
        if q==(0,0) or not incoming[q]:
            found.add(False)
        for p in incoming[q]:
            if (p,q) in ends or p in writes:
                found.add(False)
            elif p==issue:
                found.add(True)
            else:
                work.append(p)
    return next(iter(found)) if len(found)==1 else None


def restrictions(body,raw,local,lo,hi):
    var=body["vars"][local]
    if not var["ref"] or var["immutable_ref"] or not var["user"]:
        return None
    refs=[r for r in body["loans"] if r["place"]["local"]==local]
    if not any(r["kind"].startswith("Mut") and any(isinstance(x,dict) and "field" in x
               for x in r["place"]["projection"]) for r in refs):
        return None
    graph=boundaries(raw,body,lo,hi,local)
    if not graph:
        return None
    incoming,points=graph
    root=dict(local=local,projection=[])
    writes={tuple(x["at"]) for x in body["events"]
            if x["k"] in ("Assignment","Move","CallResult") and x.get("place")==root}
    live=[]
    for r in refs:
        k=r["loan"]
        issue=tuple(r["at"])
        ends={(tuple(e["at"]),tuple(e["successor"])) for e in body["events"]
              if e["k"]=="LoanEnd" and e.get("loan")==k and not e["imaginary"]}
        states={status(incoming,t,issue,ends,writes) for t in points}
        if states=={False}:
            continue
        if states!={True} or body["sites"][label(issue)]["macros"]:
            return None
        path=r["place"]["projection"]
        token=("Mutable" if r["kind"]=="Mut { kind: Default }"
               or var["arg"] and captured_member(body,r) else
               "Shared" if r["kind"]=="Shared" else None)
        if (not token or len(path)<2 or not isinstance(path[-1],dict)
                or set(path[-1])!={"field"} or path[:-1]!=["deref"]*(len(path)-1)):
            return None
        issued=[e for e in body["events"] if e["k"]=="Borrow" and e["at"]==r["at"]
                and e["loan"]==k and e["place"]==r["place"] and e["store"]==r["store"]]
        if len(issued)!=1 or len(issued[0]["fields"])!=1:
            return None
        live.append((token,k,str(issued[0]["fields"][0]),r))
    if not 1<=len(live)<=2 or len({x[2] for x in live})!=len(live):
        return None
    live.sort(key=lambda x:(x[0]!="Mutable",x[1]))
    if live[0][0]!="Mutable":
        return None
    return points,live


def words(name,live):
    parts=[name+"."+s for _,_,s,_ in live]
    head=(f"{name} holds a mutable reference here. ",f"{name} holds a mutable reference. ")
    if live[-1][0]=="Shared":
        a,b=parts
        limit=f"use mutably borrowed {a}, assign to immutably borrowed {b} or borrow the whole target."
        short=f"use of mutably borrowed {a}, assignment to immutably borrowed {b} or borrow of the whole target."
        return (head[0]+f"Through {name}, you can’t "+limit,
                head[1]+f"Through {name}, no "+short)
    which=" and ".join(parts)
    noun,verb,object_=("borrow","is",which) if len(parts)==1 else ("borrows","are","either")
    action=f"{object_} through {name} or borrow"
    return (head[0]+f"While {which} {verb} mutably borrowed, you can’t use {action} the whole target.",
            head[1]+f"Mutable {noun} of {which}. No use of {action} of the whole target.")


def inspect_record(body,raw,record,lo,hi,stats,flag):
    detail=record.get("field_borrows")
    if not detail:
        if "the whole target" in record["explain"] and "mutable reference" in record["brief"]:
            flag("field restrictions",["missing field proof"])
        return
    stats["independent field records"]+=1
    p=record["fact"]["place"]
    state=restrictions(body,raw,p["id"]["local"],lo,hi)
    if (not state or record["fact"]["access"]!="ReferenceSlot" or p["id"]["projection"]
            or p["ty"]!="MutRef" or record["role"] not in ("line","branch_line")):
        flag("field restrictions",["unproved reference or interval",p,lo,hi])
        return
    points,live=state
    if (detail["cuts"]!=[label(q) for q in points] or len(live)!=len(detail["loans"])
            or (record["explain"],record["brief"])!=words(p["name"],live)):
        flag("field restrictions",["wrong duration or action",p,points,live])
    for loan,(role,k,field,original) in zip(detail["loans"],live):
        if (loan["index"]!=k or loan["issue"]!=label(original["at"]) or loan["kind"]!=role
                or not any(e["k"]=="Borrow" and e["loan"]==k and e["at"]==original["at"]
                           and loan["region"]==e["region"] for e in body["events"])
                or loan["source"]["id"]!=original["place"]
                or loan["source"]["name"]!=p["name"]+"."+field):
            flag("field restrictions",["wrong loan",loan,original])


def inspect_mark(d,m):
    binding=m.binding
    stated=any("the whole target" in s for s in m.words)
    holder=any(s.startswith(binding.name+" holds a mutable reference") for s in m.words)
    if not stated and not holder:
        return
    state=restrictions(d.bodies[binding.body],d.source,binding.local,m.line,m.end)
    if not state and not stated:
        return
    expected=words(binding.name,state[1]) if state else ("","")
    if ((m.role,bool(m.lane)) not in (("line",False),("branch_line",True))
            or m.column!=binding.name or not state):
        d.flag(m,"field restrictions",["unproved interval",binding.name,m.line,m.end])
        return
    for style,shown in enumerate(m.words):
        if shown!=expected[style]:
            d.flag(m,"field restrictions",expected[style],style)
        else:
            d.stats["field restrictions checked"]+=1


def straight(d,m,e,*,owner):
    """Recover the visual extent from header axis and printed baselines.

    The reservation brush and the live-holder brush may both have
    full permission in a record. Distinguish them on the visible line
    and hit polygon. Branch connectors have their own reader.
    """
    x=d.axes.get(m.handle)
    start=d.baselines.get(m.line)
    end=d.baselines.get(m.end)
    if (m.role!="line" or x is None or not start or not end or start>=end
            or "tooltip-trigger" not in e.get("class","").split()
            or any(n.get("transform") for n in e.iter())):
        return False
    y,z=start-5,end-5
    def coord(n,keys):
        return tuple(float(n.get(k,"nan")) for k in keys)
    def prop(n,key):
        return dict((a.strip(),b.strip()) for a,b in (v.split(":",1)
                    for v in n.get("style","").split(";") if ":" in v)).get(key)
    def match(n,kind,u):
        return (n.tag.split("}")[-1]=="line" and n.get("data-hash")==m.handle
                and kind in n.get("class","").split() and prop(n,"stroke-dasharray")=="none"
                and coord(n,("x1","y1","x2","y2"))==(u,y,u,z))
    try:
        if e.tag.split("}")[-1]=="line":
            return not owner and not len(e) and match(e,"solid",x)
        rails=1 if owner else 2
        if e.tag.split("}")[-1]!="g" or len(e)!=rails+1:
            return False
        hit=e[-1]
        left,right=x-1.75,x+1.75
        corners=[tuple(map(float,p.split(","))) for p in hit.get("points","").split()]
        if (hit.tag.split("}")[-1]!="polygon" or hit.get("data-hash")!=m.handle
                or prop(hit,"pointer-events")!="fill"
                or corners!=[(left,y),(left,z),(right,z),(right,y)]):
            return False
        if owner:
            return match(e[0],"solid",x)
        return match(e[0],"hollow",left) and match(e[1],"hollow",right)
    except (TypeError,ValueError):
        return False


def verified_gaps(reader,m,observed,points):
    # The ordinary stroke query samples one side of a long interval.
    # Rebuild *all* gaps directly from the independent normal graph,
    # cross-check the raw export and also require that exact first sample.
    gaps=set()
    for q,targets in reader.edges.items():
        if q not in reader.site:
            continue
        end=reader.site[q][3]
        for t in targets:
            if t not in reader.site:
                continue
            start=reader.site[t][2]
            if end<start and (m.line<=end<m.end or m.line<start<=m.end):
                gaps.add(t)
    kind,primary=reader.points(m)
    if not gaps and kind=="scope" and m.end==m.line+1:
        for t,after in primary:
            if (after or not t[1] or not any(e["k"]=="ScopeEnd"
                    and e["place"]==dict(local=m.binding.local,projection=[]) for e in reader.ops[t])):
                return False
            before=(t[0],t[1]-1)
            if reader.incoming[t]!={before} or not any(e["k"]=="Assignment"
                    and e.get("constant") and e.get("unit") for e in reader.ops[before]):
                return False
            gaps.update((before,t))
    return (gaps==set(points) and observed and
            set(observed)==set(primary) and
            all(not after and t in gaps for t,after in observed))


def holder_state(reader,m,place,state,observed,e):
    """A loan through a reference field restricts the pointee. Require
    all the actual borrowck cuts and both captions to distinguish this
    from a direct reborrow of the whole target. Keep the original
    diagnostic on any disagreement.
    """
    if ((m.role,bool(m.lane)) not in (("line",False),("branch_line",True)) or len(place)!=1
            or reader.f.shape.get(place)!="mut" or not m.binding):
        return
    name=m.binding.name
    claimed=any("the whole target" in v for v in m.words)
    if not claimed and not any(v.startswith(name+" holds a mutable reference") for v in m.words):
        return
    answer=restrictions(reader.r,reader.d.source,m.binding.local,m.line,m.end)
    if not answer:
        if claimed:
            reader.d.flag(m,"unsupported field claim",m.words)
        return
    points,live=answer
    if not verified_gaps(reader,m,observed,points):
        reader.d.flag(m,"field cut mismatch",[points,observed])
        return
    if (m.role=="line" and not straight(reader.d,m,e,owner=False)
            or m.role=="branch_line" and not reader.d.leg(m)):
        reader.d.flag(m,"field holder geometry",[m.line,m.end])
        return
    cuts=reader.f
    pad={}
    for role,k,_,ref in live:
        mode={"Shared":"shared","Mutable":"exclusive"}[role]
        path=ref["place"]["projection"]
        member=place+("*",)*(len(path)-1)+(str(path[-1]["field"]),)
        pad[k]=(tuple(ref["at"]),mode,member)
    mask=cuts.places.get(place)
    if not mask:
        return
    for t in points:
        init,gone,dead,loans=cuts.at(t)
        if not init&mask or gone&mask or dead&(1<<int(place[0])):
            return
        scope={k:v[:3] for k,v in cuts.loans.items() if v[2][:1]==place and loans&(1<<k)}
        if scope!=pad:
            reader.d.flag(m,"field loan conflict",[t,scope,pad])
            return
    if state!="full" or m.column!=name or tuple(m.words)!=words(name,live):
        reader.d.flag(m,"field permission",[points,pad,words(name,live),state])
        return
    reader.d.stats["checked field permissions"]+=1
    return frozenset(pad)


def returned_state(reader,m,p,e,state):
    """A release caption and its brush must agree. Verify actual
    activation and return, then the state at every following location
    up to and including the first operation at the next printed step.
    """
    if not m.binding or len(p)!=1 or m.lane or m.role!="line":
        return
    if not any("has returned, ending its mutable borrow" in v or " returned. L" in v for v in m.words):
        return
    from rv3_borrow_intervals import ended
    d=reader.d
    b=m.binding
    candidates=[]
    for ref in reader.r["loans"]:
        if ref["place"]!=dict(local=b.local,projection=[]):
            continue
        method=ended(d.hir,reader.r,ref,d.source,m.line,m.end)
        if not method:
            continue
        k=ref["loan"]
        call=tuple(ref["activate"])
        if call not in reader.site or len(reader.edges[call])!=1:
            continue
        normal,=reader.edges[call]
        if (reader.incoming[normal]!={call} or normal[1]!=0
                or reader.f.loans[k][:3]!=(tuple(ref["at"]),"reserved",p)
                or not reader.f.at(call)[3]&(1<<k)):
            continue
        follow=[]
        for j in range(reader.r["blocks"][normal[0]]["end"][1]+1):
            t=normal[0],j
            if reader.f.at(t)[3]&(1<<k) or reader.predict(p,t,False)!="full":
                break
            follow.append(t)
            if reader.site[t][2]==m.end:
                candidates.append([method,k,follow])
                break
            if any(op.get("place",{}).get("local")==b.local and op["k"]!="LoanEnd"
                   for op in reader.ops[t]):
                break
    if len(candidates)!=1:
        d.flag(m,"return state unknown",candidates)
        return
    if state!="full" or m.column!=b.name or not straight(d,m,e,owner=True):
        d.flag(m,"post-return ownership",[candidates,state])
    else:
        d.stats["checked owner on normal return"]+=1


def inspect_return_record(body,record,hi,stats,flag):
    endpoint=record.get("owner_after_call")
    if not endpoint:
        return
    proof=record.get("completed_method") or {}
    place=record["fact"]["place"]
    observed=None
    for block in body["blocks"]:
        b,last=block["end"]
        if block["real"] and not block["cleanup"] and label((b,0))==proof.get("normal"):
            for index in range(last+1):
                q=label((b,index))
                if body["sites"][q]["line"]==hi:
                    observed=q
                    break
    if (not observed or observed!=endpoint or place["id"]["projection"]
            or record["role"]!="line" or place["ty"]!="Value"
            or ":line:full_privilege" not in record["mark"]):
        flag("return interval",["ownership end",endpoint,observed])
    else:
        stats["normal return endpoints"]+=1
