"""Typed function and closure conversions in the independent HIR pass."""
from rv3_borrows import erased, issued
from rv3_calls import call
from rv3_contact import anchors, on_site, resolved_use, qualifier
from rv3_observe import only, quote, READS
from rv3_pointer_calls import label, complete


def coercion(b,i):
    e=b.events[i]
    l=e["place"]["local"]
    site=b.site(i)
    if (e["k"]!="Assignment" or e["op"]!="Cast" or e["place"]["projection"]
            or site["macros"] or site["span"]!=site["callsite"]
            or not b.v[l]["copy_type"] or b.v[l]["ty"]!=erased(e["type"])):
        return
    h=only(h for h in b.d.hir["pointer_cast"] if h[4]==b.owner and list(h[:2])==site["span"])
    if not h or " ".join(map(str,h[8:]))!=b.v[l]["ty"] or h[6] not in ("item","closure"):
        return
    return h


def application(b,i):
    """One actual operand. A diverging call can have no result event."""
    e=b.events[i]
    l=e["place"]["local"]
    if not b.scratch(l) or only(b.defs[l])!=i:
        return
    j=only(b.users[l])
    if j is None or b.definition(j)!=i or not complete(b,j,[i]):
        return
    m=b.events[j]
    pos=m.get("ordinal")
    if (m["k"]!="Move" or m["op"]!="Call" or m["place"]!=e["place"]
            or not pos or len(m["move_out"])!=1 or not m["copy_type"] or m["type"]!=e["type"]):
        return
    block=b.blocks[m["at"][0]]
    args=block.get("arguments")
    if (block.get("call_source")!="Normal" or block["end"]!=m["at"] or not block.get("callee")
            or not args or not 1<=pos<=len(args) or args[pos-1]["span"]!=b.site(i)["span"]):
        return
    operands=list(b.peers(m["at"],READS))
    c=call(b,j)
    if c:
        if (not c.written or c.written[-1]!="call" or c.written[2]!=c.written[3] or c.site["macros"]
                or c.args.get(pos)!=j or c.written_position(pos)!=(pos,len(args))):
            return
        text=label(b,c)
        via=[c.result]
    else:
        if (list(b.peers(m["at"],"CallResult")) or any(not b.blocks[x[0]]["cleanup"] for x in block["targets"])
                or b.site(j)["macros"] or only(n for n in operands if b.events[n]["ordinal"]==pos)!=j):
            return
        h=only(b.applications.get(tuple(b.site(j)["span"]),()))
        if not h or h[-2:]!=(len(args),"call") or h[2]!=h[3]:
            return
        q=only(row for row in b.d.hir["argument"] if row[4:7]==(b.owner,h[5],pos-1))
        if not q or list(q[:2])!=b.site(i)["span"]:
            return
        text=b.d.source[h[6]:h[7]].decode()
        if text.split("::")[-1]!=block["callee"].split("::")[-1]:
            return
        if any(r!=h and r[2]==h[2] and r[4]==b.owner and b.d.source[r[6]:r[7]].decode()==text
               for r in b.d.hir["application"]):
            return
        via=[]
    if text:
        return j,f"argument {pos} of {text}",via,operands


def closure(b,i,def_id):
    """Recover the staged copy and the exact zero-capture HIR closure."""
    e=b.events[i]
    move=only(b.peers(e["at"],"Move"))
    if move is None:
        return
    v=b.events[move]
    if (v["op"]!="Cast" or v["ordinal"]!=0 or len(v["move_out"])!=1
            or not v["copy_type"] or v["place"]["projection"]):
        return
    d=b.definition(move)
    if d is None:
        return
    block,k=e["at"]
    s=b.events[d]
    if (s["k"]!="Assignment" or s["op"]!="Use" or s["type"]!=v["type"]
            or s["at"]!=[block,k-1] or b.site(d)["span"]!=b.site(i)["span"]):
        return
    j=only(b.peers(s["at"],"Copy"))
    if j is None:
        return
    copy=b.events[j]
    l=copy["place"]["local"]
    if (copy["op"]!="Use" or copy["type"]!=s["type"] or copy["place"]["projection"] or not copy["copy_type"]
            or b.site(j)["span"]!=b.site(i)["span"] or not resolved_use(b,l,b.site(j)["span"],True)):
        return
    made=only(b.defs[l])
    if made is None or (b.events[made].get("aggregate") or {})!={"arity":0,"kind":"closure","owner":def_id}:
        return
    if b.root(l)==b.source(i,"span"):
        return l,[made,j,d,move]


def holders(b,via,operands):
    """A result column or another proven input of this exact call."""
    for n in [*via,*operands]:
        p=b.events[n]["place"]
        if p["projection"]:
            continue
        l=p["local"]
        path=[n]
        if b.scratch(l) and n in operands:
            d=b.definition(n)
            if d is None:
                continue
            k=issued(b,d)
            if k is None:
                k=only(b.peers(b.events[d]["at"],READS))
            if k is None or b.events[k]["place"]["projection"]:
                continue
            l=b.events[k]["place"]["local"]
            path.extend([k,d])
        if b.root(l) and not b.scratch(l):
            yield l,path


def captured_peer(b,i,j,operands,name,goal):
    """A diverging call may only have a captured operand on screen.

    Check the closure aggregate and exact upvar, both mutable borrows
    and the second move into this same terminator. Require both styles
    to place the complete pair *inside* the closure.
    """
    from rv3_arguments import sole
    from rv3_captures import inside
    from rv3_link_captured import creation_lane, environment
    from rv3_link_issuance import reference
    from rv3_inventory import region_points
    from rv3_paths import outcomes
    if b.raw["kind"]!="Closure" or outcomes(b,b.events[j]["at"][0]):
        return
    call=b.events[j]
    block=b.blocks[call["at"][0]]
    for n in operands:
        m=b.events[n]
        slot=m.get("ordinal")
        if (not slot or slot<=call["ordinal"] or slot>len(block["arguments"])
                or m["k"]!="Move" or m["op"]!="Call" or len(m["move_out"])!=1
                or m["copy_type"] or m["place"]["projection"]):
            continue
        d=b.definition(n)
        if d is None or sole(b,d,{"Move"})!=n:
            continue
        r=only(b.peers(b.events[d]["at"],"Reservation"))
        if r is None or reference(b,r)!=d:
            continue
        q=b.events[r]
        active=only(k for k in b.kind["Activation"] if b.events[k]["loan"]==q["loan"])
        if (q["loan"] is None or q["place"]["projection"]!=["deref"] or active is None
                or b.events[active]["at"]!=call["at"] or b.events[active]["place"]!=q["place"]
                or b.raw["loans"][q["loan"]].get("activate")!=call["at"]
                or tuple(call["at"]) not in region_points(b.raw["indexed"].get(str(q["region"]),""))):
            continue
        first=only(b.defs[q["place"]["local"]])
        if first is None:
            continue
        e=b.events[first]
        k=only(b.peers(e["at"],"Borrow"))
        if (k is None or reference(b,k)!=first or not b.reaches(i,k)
                or q["at"]!=[e["at"][0],e["at"][1]+1]
                or b.events[k]["kind"]!="Mut { kind: Default }" or b.events[k]["loan"] is None
                or b.site(k)!=b.site(r) or b.site(k)["macros"] or b.site(k)["span"]!=block["arguments"][slot-1]["span"]):
            continue
        # Both stages are compiler adjustments of this same captured
        # operand. The original borrow must still be live when the
        # reborrow is activated at the call.
        loan=b.events[k]
        points=set(region_points(b.raw["indexed"].get(str(loan["region"]),"")))
        if (e.get("auto_ref") is not True or b.events[d].get("auto_ref") is not True
                or not {tuple(q["at"]),tuple(call["at"])} <= points):
            continue
        for f in environment(b):
            if (not f.by_ref or f.through or f.immutable or f.place!=b.events[k]["place"]
                    or not all(erased(b.events[v]["type"])=="&mut "+f.ty for v in (first,d,n))):
                continue
            key=f.binding
            start,stop=b.site(k)["span"]
            u=only(h for h in b.d.hir["use"] if h[4]==b.owner and start<=h[0]<h[1]<=stop
                   and h[5:7]==(key.start,key.stop) and h[-1]==key.name)
            if not u:
                continue
            via=[k,first,r,d,active,n]
            for t in f.parent.participants[key.local]:
                mark=t.m
                if (mark.role!="dot" or mark.binding!=key or mark.endpoints!=(mark.handle,None)
                        or not mark.handle or not mark.column or b.d.columns.get(mark.handle)!=mark.column
                        or len(mark.symbols)!=2 or mark.symbols[1] or not mark.symbols[0]
                        or mark.symbols[0].partition("@")[0]!=key.name
                        or b.d.symbol_handles.get(mark.symbols[0])!=mark.handle
                        or not mark.id.startswith(mark.symbols[0]+"@L")
                        or mark.end!=mark.line or not all(on_site(b,v,mark) for v in [i,j,*via])
                        or not creation_lane(f,mark) or b.d.chosen.get(mark.handle)!=key
                        or not {u[:2],(key.start,key.stop)}<=b.d.tokens[mark.handle]):
                    continue
                words=f"the captured {key.name}"
                head=f"{name} becomes a function pointer for {goal}."
                short=f"function pointer to {name} for {goal}."
                hit=t.match(list(map(quote,[f"the mutable borrow of {words} starts here.",head])),
                            list(map(quote,[f"{words} borrowed (mutable).",short])),context=inside)
                if hit:
                    b.record([i,j],[hit],"function item passed inside a diverging closure call",
                             via=via,capture=key)
                    return


def functions(b):
    if not b.d.hir["pointer_cast"]:
        return
    for i in b.kind["Assignment"]:
        h=coercion(b,i)
        if not h:
            continue
        x=b.source(i,"span")
        e=b.events[i]
        l=e["place"]["local"]
        if b.v[l]["user"] and h[6]=="item":
            for t,name in anchors(b,l):
                if name!=b.root(l) or not on_site(b,i,t.m):
                    continue
                hit=t.match([quote(f"{name} now holds a function pointer."),quote(f"Rust converts the function {x} to this pointer.")],
                            [quote(f"{name} holds a function pointer."),quote(f"Pointer to {x}.")],context=qualifier(b,i))
                if hit:
                    b.record([i],[hit],"named function pointer from reified item")
                    break
            continue
        arg=application(b,i)
        if not arg:
            continue
        j,goal,via,operands=arg
        if h[6]=="item":
            head=f"Rust converts {x} to a function pointer for {goal}."
            short=f"Function pointer to {x} for {goal}."
            if not via:
                captured_peer(b,i,j,operands,x,goal)
                continue
            views=holders(b,via,operands)
        else:
            copy=closure(b,i,h[7])
            if not copy:
                continue
            head=f"Rust converts the copy of {x} to a function pointer for {goal}."
            short=f"Copy of {x} as a function pointer for {goal}."
            views=[copy]
        for l,path in views:
            matches=[]
            for t,name in anchors(b,l,("dot","call"),(0,1)):
                if name!=b.root(l) or not on_site(b,i,t.m) or not on_site(b,j,t.m):
                    continue
                hit=t.match(quote(head),quote(short),context=qualifier(b,i))
                if hit:
                    matches.append(hit)
            if matches:
                b.record([i,j],matches[:1],"typed coercion into written function pointer argument",
                         via=[*via,*path],related=[l])
                break
