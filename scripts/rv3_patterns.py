"""Operands obtained by projecting or unwrapping an unnamed result."""
from rv3_borrows import issue_store, edge_matches
from rv3_calls import call
from rv3_contact import anchors, column, on_site, qualifier, ref_kind, resolved_use
from rv3_observe import only, quote, READS
from rv3_paths import lowered, check_path
from rv3_transfers import using, payload, noncopy


def read_through(b,i,n,l,origin):
    """A shared reference to a static, or a borrow through Index."""
    e = b.events[n]
    slot = e["place"]["local"]
    val = b.v[slot]
    if (e["k"]!="Copy" or not e["copy_type"] or not val["immutable_ref"]
            or not b.reaches(origin,n) or b.events[origin]["place"]["projection"]):
        return
    if val.get("static") and b.events[origin].get("constant"):
        item = val.get("item")
        if not item or item!=b.source(origin) or not b.v[l]["immutable_ref"]:
            return
        for t,name in anchors(b,l):
            if not on_site(b,i,t.m):
                continue
            hit = t.match(quote(name+" now holds a copy of the immutable reference in the static "+item+"."),
                          quote(name+" gets a copy of static "+item+"."),context=qualifier(b,i))
            if hit:
                b.record([i,n,origin],[hit],"copy through address of named static")
                return
        return
    if not b.scratch(slot):
        return
    c = call(b,origin)
    index = only(x for x in b.d.hir["operation"] if x[4]==b.owner and x[-1]=="index"
                 and list(x[:2])==b.site(i)["span"])
    if (not c or not index or c.block["callee"]!="std::ops::Index::index"
            or c.block.get("call_source")!="OverloadedOperator" or 1 not in c.args
            or len(c.block["arguments"])!=2
            or c.block["arguments"][1]["span"]!=list(index[10:12])):
        return
    receiver = b.definition(c.args[1])
    if receiver is None or b.site(receiver)["span"]!=list(index[6:8]):
        return
    lender = only(j for j in b.peers(b.events[receiver]["at"],"Borrow")
                  if issue_store(b,j)==receiver and b.events[j]["kind"]=="Shared")
    if lender is None or b.events[lender]["place"]["projection"]:
        return
    place = b.events[lender]["place"]
    finish = only(j for j in b.peers(e["at"],"LoanEnd",place) if edge_matches(b,lender,j))
    for t,name in anchors(b,l):
        if not on_site(b,i,t.m):
            continue
        for u,base in anchors(b,place["local"]):
            if not on_site(b,lender,u.m):
                continue
            purpose = " for "+b.source(i)+" to supply "+name+"."
            source = u.match(quote("Rust borrows "+base+" immutably"+purpose),
                             "[Ii]mmutable borrow of "+quote(base+purpose),
                             context=qualifier(b,lender))
            dest = t.match(quote(name+" now holds a copy of the value selected by indexing "+base+"."),
                           quote(name+" gets a copy from indexing "+base+"."),context=qualifier(b,i))
            if dest and not source:
                from rv3_link_index_copies import copy_purpose
                source = copy_purpose(b, origin, i, n, u, t, base, name, dest)
            if not source or not dest:
                continue
            b.record([lender,receiver,c.args[1]],[source],"receiver borrowed by indexing operation")
            b.record([i,n,origin],[source,dest],"copied the result of indexing",
                         via=(lender,))
            if finish is not None and on_site(b,finish,u.m):
                duration = u.match("[Tt]he immutable borrow of "+quote(base)+" ends here[.]",
                                   "[Tt]he immutable borrow of "+quote(base)+" ends[.]",context=qualifier(b,finish))
                if duration:
                    b.record([finish],[source,duration],"index borrow ends after the copy")
            return


def selected(b,i,n,l,j):
    parts = payload(b,n)
    if not parts or not b.reaches(j,n):
        return
    case,pos,v,_,tail = parts
    c = call(b,j)
    if (pos or tail or v["arity"]!=1 or not c or
            not b.scratch(b.events[n]["place"]["local"]) or not c.written):
        return
    if b.events[n]["k"]=="Copy" and b.events[n]["copy_type"]:
        phrase = "a copy from "
    elif noncopy(b.events[n]):
        phrase = "a value moved from "
    else:
        return
    for t,name in anchors(b,l):
        if not on_site(b,i,t.m):
            continue
        for fn in c.names():
            result = phrase+"the "+v["name"]+" payload of "+fn+"’s result."
            hit = t.match(quote(name+" now holds "+result),quote(name+" gets "+result),
                          context=qualifier(b,i))
            if hit:
                b.record([i,n,j],[hit],"pattern selects field of returned variant")
                return


def feed(b,index):
    """Relate a TryBranch call to the complete written operand."""
    c = call(b,index)
    if (not c or c.block.get("lang")!="TryBranch" or c.block["callee"]!="std::ops::Try::branch"
            or set(c.args)!={1} or len(c.block["arguments"])!=1):
        return
    a,z = c.site["span"]
    if (a,z,c.site["line"],c.site["line"],b.owner) not in b.d.hir["question"]:
        return
    arg = c.args[1]
    maker = b.definition(arg)
    if maker is None or b.site(maker)["span"]!=c.block["arguments"][0]["span"]:
        return
    inner = call(b,maker)
    if not inner or not inner.written or not (a<=inner.written[0]<inner.written[1]<=z):
        return
    return c,arg,inner


def residual(b,start,op,tag):
    """A failure statement must reach _0 via the actual residual call."""
    src = b.events[start]["place"]
    l = src["local"]
    for j in b.users[l]:
        if b.events[j]["k"] not in READS or b.events[j]["place"]!=src or not b.reaches(start,j):
            continue
        stage = only(k for k in b.peers(b.events[j]["at"],"Assignment") if using(b,k)==j)
        if stage is None:
            continue
        item = b.events[stage]["place"]["local"]
        for read in b.users[item]:
            if b.events[read]["k"] not in READS or b.definition(read)!=stage:
                continue
            c = call(b,read)
            if (not c or c.args.get(1)!=read or c.block.get("lang")!="FromResidual"
                    or c.block["callee"]!="std::ops::FromResidual::from_residual"
                    or b.events[c.result]["place"]!=dict(local=0,projection=[])
                    or c.site["span"]!=op.site["span"]):
                continue
            expected = "std::option::Option<" if tag=="None" else "std::result::Result<"
            if b.v[0]["ty"].startswith(expected):
                return [start,j,stage,read,c.result]


def record_residual(b, payload, path, citations, reason, via):
    """A failure clause identifies the conversion into the return place.

    It does not say how the Break payload leaves the operand or how a
    temporary reaches FromResidual. Keep that entire path as premises
    even when the payload is moved and the error type owns a resource.
    """
    e = b.events[payload]
    if not (noncopy(e) or e["k"] == "Copy" and e["copy_type"] and not e["move_out"]):
        return
    result = path[-1]
    if not b.reasons[result]:
        b.record([result], citations, reason, via=[*via, payload, *path[:-1]])


def invoked(b,branch,arg,producer,success):
    """The first call consumes or borrows the function object. The
    second one takes its result. Resolve the two slots independently."""
    i=producer.result
    c=b.events[i]
    kind=c.get("callable")
    method={"FnOnce":"call_once","Fn":"call","FnMut":"call_mut"}.get(kind)
    if (not method or c["callee"]!="std::ops::"+kind+"::"+method
            or set(producer.args)!={1,2} or producer.written[-1]!="call"
            or producer.block.get("call_source")!="Normal" or producer.site["macros"]
            or "Desugaring(QuestionMark)" not in branch.site["lowering"]):
        return
    read=producer.args[1]
    stage=b.definition(read)
    passed=b.events[read]
    use=b.events[arg]
    if (stage is None or passed["k"]!="Move" or not passed["move_out"]
            or not use["move_out"] or use["k"]!="Move" or c["type"]!=use["type"]
            or use["copy_type"]!=b.v[c["place"]["local"]]["copy_type"]
            or c["successor"]!=[use["at"][0],0] or b.events[stage]["type"]!=passed["type"]
            or only(j for j in b.users[c["place"]["local"]] if b.events[j]["k"] in READS)!=arg):
        return
    span=list(producer.written[6:8])
    if (span!=b.site(stage)["span"] or producer.block["arguments"][0]["span"]!=span
            or producer.block["arguments"][1]["span"]!=producer.site["span"]):
        return
    if kind=="FnOnce":
        start=using(b,stage)
        if start is None or not noncopy(b.events[start]) or not noncopy(passed):
            return
    else:
        start=only(b.peers(b.events[stage]["at"],("Borrow","Reservation")))
        if (start is None or issue_store(b,start)!=stage
                or (b.events[start]["kind"]=="Shared")!=(kind=="Fn")):
            return
    p=b.events[start]["place"]
    l=p["local"]
    name=b.root(l)
    if (p["projection"] or not name or producer.target()!=name
            or not resolved_use(b,l,span,True)):
        return
    action,short=("goes","Transfer of") if use["copy_type"] else ("moves","Move from")
    for t in b.overlays[0,l]:
        m=t.m
        if (m.role!="fn" or not on_site(b,i,m) or not on_site(b,arg,m)
                or not column(b,l,m,0) or m.symbols[0].split("@",1)[0]!=name):
            continue
        via=[start,stage,read,branch.result]
        if m.endpoints[1] in (None,m.endpoints[0]):
            if m.symbols[1]!=name:
                continue
        else:
            dest=b.binding(m,m.endpoints[1])
            if (not dest or dest.body!=b.body or column(b,dest.local,m,1)!=m.symbols[1]):
                continue
            # If the glyph also points to the successful recipient,
            # the binding must receive the Continue payload.
            put=only(k for k in b.defs[dest.local] if
                (j:=using(b,k)) is not None and b.events[j]["place"]==b.events[success]["place"]
                and b.reaches(success,j) and on_site(b,k,m))
            if put is None:
                continue
            via.extend((success,using(b,put),put))
        hit=t.match("[Tt]he result of "+quote(name+" "+action+" to the ? operator."),
                    quote(short+" "+name+"’s result to the ? operator."),context=qualifier(b,i))
        if hit:
            yield t,hit,via


def questions(b):
    groups = {}
    for start in b.kind["Assignment"]:
        index = using(b,start)
        if index is None:
            continue
        e = b.events[index]
        p = e["place"]
        if (not p["projection"] or "downcast" not in p["projection"][0]
                or not b.scratch(p["local"])):
            continue
        dest = b.events[start]["place"]
        if (dest["projection"] or "Desugaring(QuestionMark)" not in
                b.v[dest["local"]].get("pattern",{}).get("lowering",())):
            continue
        j = only(b.defs[p["local"]])
        parts = payload(b,index)
        if j is None or not parts or not b.reaches(j,index):
            continue
        case,pos,v,_,tail = parts
        if pos or tail or v["arity"]!=1 or not lowered(b,case,"QuestionMark"):
            continue
        groups.setdefault(j,{}).setdefault(v["name"],[]).append((start,index))
    for j,arms in groups.items():
        positive = only(arms.get("Continue",()))
        negative = only(arms.get("Break",()))
        feed_in = feed(b,j)
        if not positive or not negative or not feed_in:
            continue
        c,arg,maker = feed_in
        use = b.events[arg]
        ty = use["type"]
        if ty.startswith("std::option::Option<"):
            tag,condition,returns = "None","If the option is None, ","None"
        elif ty.startswith("std::result::Result<"):
            tag,condition,returns = "Err","If the result is Err, ","an error"
        else:
            continue
        failure = residual(b,negative[0],c,tag)
        first,read = positive
        l = b.events[first]["place"]["local"]
        if len(b.defs[l])!=1:
            continue
        if b.events[maker.result].get("callable"):
            for t,hit,chain in invoked(b,c,arg,maker,first):
                b.record([maker.result,arg],[hit],"invocation result passed to question mark",via=chain)
                def applies(m,seq,k,width):
                    return seq[k][0]==condition or (bool(seq[k][0]) and check_path(b,negative[1],m,seq[k][0]))
                failed=t.match(quote("? returns "+returns+" to the caller."),
                               quote("? returns "+tag+"."),context=applies)
                if failure and failed:
                    record_residual(b, negative[1], failure, [hit, failed],
                                    "early return from invocation result", chain + [maker.result, arg])
        for r in b.users[l]:
            if (b.events[r]["k"] not in READS or b.events[r]["place"]!=b.events[first]["place"]
                    or not b.reaches(first,r)):
                continue
            i = only(k for k in b.peers(b.events[r]["at"],"Assignment") if using(b,k)==r)
            if i is None or b.events[i]["place"]["projection"]:
                continue
            dest = b.events[i]["place"]["local"]
            if not b.root(dest):
                continue
            copied = all(b.events[q]["k"]=="Copy" and b.events[q]["copy_type"] for q in (read,r))
            moved = all(noncopy(b.events[q]) for q in (read,r))
            if not copied and not moved:
                continue
            kind = ref_kind(b.v[dest])
            if kind:
                what = "the "+kind+" reference "+("copied" if copied else "moved")
            else:
                what = "a copy" if copied else "a value moved"
            for t,name in anchors(b,dest):
                if not on_site(b,i,t.m):
                    continue
                tail = what+" from the success payload of ?."
                hit = t.match(quote(name+" now holds "+tail),quote(name+" gets "+tail),
                              context=qualifier(b,i,distinguish=True))
                if hit:
                    b.record([read,first,r,i],[hit],"payload on success of the question mark")
                    break
            for t in b.overlays[1,dest]:
                if t.m.role!="fn" or t.m.endpoints[0] or not on_site(b,j,t.m) or not column(b,dest,t.m,1):
                    continue
                def appropriate(m,seq,k,width):
                    return seq[k][0]==condition or (bool(seq[k][0]) and check_path(b,negative[1],m,seq[k][0]))
                for fn in maker.names():
                    action,short = ("goes","Transfer of") if use["copy_type"] else ("moves","Move from")
                    if not use["copy_type"] and not noncopy(use):
                        continue
                    launched = t.match("[Tt]he result of "+quote(fn+" "+action+" to the ? operator."),
                                       quote(short+" "+fn+"’s result to the ? operator."),context=qualifier(b,j))
                    if not launched:
                        continue
                    b.record([maker.result,arg],[launched],"result supplied to question mark",
                         via=(i,))
                    failed = t.match(quote("? returns "+returns+" to the caller."),
                                     quote("? returns "+tag+"."),context=appropriate)
                    if failure and failed:
                        record_residual(b, negative[1], failure, [launched, failed],
                                        "residual on exact early-return path", (i, maker.result))
                    if failure and fn == "parse":
                        from rv3_link_parse_errors import parse_error
                        parse_error(b, maker, c, negative, failure, i, t, launched)
                    break


def patterns(b):
    questions(b)
    for i in b.kind["Assignment"]:
        p = b.events[i]["place"]
        l = p["local"]
        if p["projection"] or not b.root(l) or b.rows[i]["rule"] or b.reasons[i]:
            continue
        n = using(b,i)
        if n is None:
            continue
        src = b.events[n]["place"]
        k = only(b.defs[src["local"]])
        if k is None or not src["projection"]:
            continue
        if src["projection"]==["deref"]:
            read_through(b,i,n,l,k)
        elif "downcast" in src["projection"][0]:
            selected(b,i,n,l,k)


def expanded_uses(b, exits):
    """Resolve each expanded '?' separately. Start at the two matching
    residual writes and work back through their Break payloads."""
    checked = {}
    for n in b.kind["Assignment"]:
        src=using(b,n)
        if src is None:
            continue
        p=b.events[src]["place"]
        if p["projection"]!=[{"downcast":1},{"field":0}]:
            continue
        selected=payload(b,src)
        item=only(b.defs[p["local"]])
        if (not selected or selected[2]["name"]!="Break" or item is None or not b.reaches(item,src)):
            continue
        c=call(b,item)
        if (not c or c.block.get("lang")!="TryBranch" or set(c.args)!={1}
                or c.block["callee"]!="std::ops::Try::branch" or len(c.site["macros"])!=1
                or "Desugaring(QuestionMark)" not in c.site["lowering"]):
            continue
        path=residual(b,n,c,"None")
        if not path:
            continue
        out=tuple(b.events[path[-1]]["at"])
        departure=exits.get(out)
        if (not departure or b.site(path[-1])!=c.site or tuple(c.site["callsite"])!=departure.span
                or (*departure.span,departure.line,departure.line,b.owner) not in b.d.hir["question"]):
            continue
        user=c.args[1]
        make=b.definition(user)
        inner=call(b,make) if make is not None else None
        arg=b.events[user]
        if (not inner or arg["k"]!="Move" or not arg["move_out"]
                or arg["type"]!=b.events[make]["type"] or not arg["type"].startswith("std::option::Option<")
                or b.events[make]["successor"]!=arg["at"] or arg["place"]!=b.events[make]["place"]
                or c.block["arguments"][0]!=inner.site or inner.site["macros"] or inner.block.get("call_source")!="Normal"):
            continue
        span=inner.site["span"]
        forms=[w for w in b.d.hir["application"] if list(w[:2])==span and w[4]==b.owner]
        callee=only({w[6:8] for w in forms})
        if (not callee or not departure.span[0]<=span[0]<span[1]<=departure.span[1]
                or not all(w[-1]=="call" and w[-2]==b.events[make]["arity"] for w in forms)):
            continue
        name=b.d.source[callee[0]:callee[1]].decode()
        if name.split("::")[-1]!=inner.function or out in checked:
            return
        checked[out]=(b.events[make]["at"][0], c.site["macros"][0], name, callee)
    return checked


def expanded_drop(b, i, departures):
    """A shared destructor reached from two expansions of the same
    argument. A bool constant selects one occurrence before the join."""
    if (len(departures)!=2 or any(not x or not x.residual for x in departures)
            or len({(x.span,x.line)for x in departures})!=1):
        return
    uses=expanded_uses(b,{x.write:x for x in departures})
    if not uses or len(uses)!=2:
        return
    (first,origin,fn,token),(other,*same)=uses.values()
    if [origin,fn,token]!=same or first==other:
        return
    exit=next(iter(departures))
    lo,hi=exit.span
    mac=origin[1]
    if not b.d.source[lo:hi].decode().startswith(mac+"!"):
        return
    for j in b.kind["Assignment"]:
        e=b.events[j]
        bb,k=e["at"]
        q=b.blocks[bb]
        if (type(e.get("bool")) is not bool or e["type"]!="bool" or e["op"]!="Use"
                or not e["constant"] or not e["place"]==q.get("tested") or q["end"]!=[bb,k+1]
                or b.site(j)["macros"]!=[origin] or tuple(b.site(j)["callsite"])!=exit.span):
            continue
        skip=only({first,other}&{a for a,_ in q["targets"]})
        if (skip is None or b.pred[skip,0]!={tuple(q["end"])} or len(q["targets"])!=2):
            continue
        real=dict(q["switch"]).get(str(int(e["bool"])),q["otherwise"])
        if real==skip or [real,0] not in q["targets"]:
            continue
        live=other if skip==first else first
        seen=set()
        while real not in seen and real!=live:
            seen.add(real)
            edges=b.blocks[real]["targets"]
            if len(edges)!=1:
                break
            real=edges[0][0]
        if real==live:
            break
    else:
        return
    inside="In the "+mac+"! macro, "
    failed="If "+fn+" returns None in the "+mac+"! macro, "

    def reads(t,heading,body):
        return t.match(quote(body),quote(body),context=lambda m,s,j,width:s[j][0]==heading)

    observed=[]
    for label,prefix,words in ((fn,inside,"Rust skips this call to "+fn+"."),
                               (fn,inside,"Rust checks the result of "+fn+"."),
                               ("↩",inside,"this early return is skipped."),
                               ("↩",failed,"this function returns None.")):
        hit=only(h for t in b.lines[exit.line] if t.m.role=="fn" and not t.m.lane
                 and t.m.symbols==(label,"") and (label=="↩" or token in b.d.tokens.get(t.m.handle,()))
                 and (h:=reads(t,prefix,words)))
        if not hit:
            return
        observed.append(hit)
    if observed[0][0]==observed[1][0] or observed[2][0]!=observed[3][0]:
        return
    for t,name in anchors(b,b.events[i]["place"]["local"]):
        if t.m.line!=exit.line or t.m.lane:
            continue
        drop=reads(t,failed,name+" goes out of scope and Rust drops it.")
        omit=reads(t,inside,"the skipped exit doesn’t drop "+name+".")
        if drop and omit:
            return [drop,omit],observed


def inspect(d):
    from rv3_observe import Body, pointer_targets
    from rv3_words import clauses
    if not any("! macro, " in w or " to the ? operator." in w for m in d.marks for w in m.words):
        return
    targets=list(pointer_targets(d))
    pending=set()
    accepted=set()

    def accept(links):
        for h,*ranges in links:
            for style,(k,size) in enumerate(ranges):
                accepted.update((h,style,pos) for pos in range(k,k+size))

    for h,m in enumerate(d.marks):
        for style,words in enumerate(m.words):
            for k,part in enumerate(clauses(words)):
                if "! macro, " in part:
                    pending.add((h,style,k))
    for raw in d.bodies.values():
        if not any(block.get("lang")=="TryBranch" for block in raw["blocks"]):
            continue
        b=Body(d,raw,targets)
        for j in b.kind["CallResult"]:
            if b.events[j]["callee"]!="std::ops::Try::branch":
                continue
            parts=feed(b,j)
            if not parts or not b.events[parts[2].result].get("callable"):
                continue
            fn=parts[2].target()
            for h,m in enumerate(d.marks):
                if m.line!=parts[2].site["line"]:
                    continue
                if (any(" to the ? operator." in w for w in m.words)
                        and (fn in m.symbols or any(" "+fn+"’s result " in w for w in m.words))):
                    pending.update((h,t,k) for t,w in enumerate(m.words) for k in range(len(clauses(w))))
        questions(b)
        for _,hits,kind in b.conclusions:
            if "invocation result" in kind:
                accept(hits)
        if any("! macro, " in d.marks[h].words[t] for h,t,_ in pending):
            from rv3_destruction import drops
            from rv3_departures import routes
            drops(b)
            for indices,hits,kind in b.conclusions:
                if kind=="early destructor in repeated question argument":
                    i=indices[0]
                    accept(hits)
                    accept(expanded_drop(b,i,routes(d,raw).origins(b.events[i]["at"]))[1])
    d.stats["verified invocation and expansion clauses"]+=len(pending&accepted)
    for h,t,k in sorted(pending-accepted):
        m=d.marks[h]
        d.stats["!question operand"]+=1
        d.issues.append(dict(file=d.name,issue="question operand",line=m.line,column=m.id,
                             target=h,style=t,clause=k,words=m.words))
