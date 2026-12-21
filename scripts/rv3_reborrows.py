"""Reborrows projected from a match, an operator, or a reference assignment."""
import re
from rv3_arguments import sole, operator
from rv3_borrows import issue_store, edge_matches, macro_call, formatting_macro, FORMATTERS
from rv3_calls import call
from rv3_contact import anchors, column, on_site, qualifier
from rv3_observe import only, quote, READS, Body, pointer_targets
from rv3_transfers import using, payload
from rv3_writes import written


def starts(b,i,t,name):
    return t.match("[Tt]he immutable borrow of "+quote(name+" starts here."),
                   quote(name+" borrowed (immutable)."),context=qualifier(b,i))


def payload_use(b, i, j, owner, title, checked):
    """The unindexed projection and a later borrow of its result have
    independent lifetimes. The shared sentence needs the same return
    on both, checked against NLL and the indexed loan respectively.
    """
    q=b.events[i]
    dest=q["store"]["local"]
    if (q["loan"] is not None or any(r["at"]==q["at"] for r in b.raw["loans"])
            or not b.v[dest]["immutable_ref"]
            or q["place"]["projection"][-1]!={"field":0}):
        return
    n=only(k for k in b.kind["LoanEnd"] if edge_matches(b,i,k))
    if n is None:
        return
    end=b.events[n]
    mac=macro_call(b,n)
    block=b.blocks[end["at"][0]]
    if (not mac or mac[1] not in FORMATTERS or block["end"]!=end["at"]
            or block.get("callee")!=FORMATTERS[mac[1]]
            or not any(b.events[k]["successor"]==end["successor"] and b.events[k]["op"]=="Call"
                       and b.events[k]["callee"]==FORMATTERS[mac[1]]
                       for k in b.peers(end["at"],"CallResult"))):
        return
    text=b.v[dest]["ty"]=="&std::string::String"
    if text != bool(re.fullmatch(r"&'\?\d+ std::string::String",b.events[j]["type"])):
        return
    value="the "+("String" if text else "value")+" in "+owner+"’s "+title+" variant"
    call=mac[1]+"!"
    duration="when the call in "+call+" returns."
    read=only(r for r in b.users[dest] if b.events[r]["place"]==q["store"]
              and formatting_macro(b,r)==mac and b.reaches(j,r))
    shared=None
    if (read is not None and b.events[read]["loan"] is not None and mac[1]!="format"
            and b.events[read]["region"]!=q["region"]):
        setup=issue_store(b,read)
        last=only(b.peers(b.events[read]["at"],"ReferenceLastUse",q["store"]))
        finish=only(k for k in b.peers(end["at"],"LoanEnd",q["store"])
                    if edge_matches(b,read,k) and b.events[k]["successor"]==end["successor"])
        if (setup is not None and last is not None and finish is not None
                and not b.events[last]["also_defines"]):
            shared=(read,setup,last,finish)
    for t,name in anchors(b,dest,("dot","call")):
        if t.m.end!=t.m.line:
            continue
        if not on_site(b,i,t.m):
            # A let-else binds only upon successful completion of
            # the let. Require the HIR declaration and exact binding,
            # and do not use this as an alternative instruction row.
            decl=b.d.decls.get(t.m.binding)
            if (not decl or t.m.lane or decl[3]!=t.m.line or t.m.role!="dot"
                    or not b.v[dest].get("pattern")
                    or not any(row[:4]==decl and list(row[4:6])==b.v[dest]["pattern"]["span"]
                               for row in b.d.hir["let"])
                    or b.site(i)["span"]!=[t.m.binding.start,t.m.binding.stop]):
                continue
        def condition(m,seq,k,size):
            tag=re.fullmatch(r"In the (\w+) arm, ",seq[k][0])
            if tag and tag[1]!=title:
                return False
            # A formatting use may repeat the arm on the binding,
            # use, and return. The last-use sentence inherits the
            # immediately preceding use. Check every explicit path
            # at its own event, including both ends on the return.
            if shared and size==4:
                head=seq[k][0]
                if (head in (f"In the {title} arm, ",f"In the {title}({name}) arm, ")
                        and [s[0] for s in seq[k:k+size]] == [head,head,"",head]):
                    return all(qualifier(b,event)(m,seq,k+pos,1) for pos,event in
                               ((0,i),(1,shared[0]),(3,n),(3,shared[-1])))
            return qualifier(b,i)(m,seq,k,size)
        def match(full,brief):
            hit=t.match(full,brief,context=condition)
            if checked is not None:
                from dataclasses import replace
                for style,form in enumerate((full,brief)):
                    if replace(t,words=[t.words[style]]*2).match(form,form,context=condition):
                        checked.add((t.target,style))
            return hit
        held=quote(f"{name} holds an immutable reference to {value}.")
        pair=[held,quote("That borrow ends "+duration)]
        whole=quote(f"{name} immutably borrows {value} until the call in {call} returns.")
        hit=match(pair,pair) or match(whole,whole)
        if hit:
            yield hit,(),(n,)
        if shared and all(on_site(b,k,t.m) for k in shared):
            action=quote(f"{call} borrows {name} immutably")
            both=quote(f"Both borrows end when {call} returns.")
            hit=match([held,action+r" for formatting\.",quote(f"This is the last direct use of {name}."),both],
                      [held,action+r"\.",quote(f"Last direct use of {name}."),both])
            if hit:
                yield hit,shared,(n,)


def by_pattern(b,i,j,checked=None):
    q = b.events[i]
    l = q["place"]["local"]
    dest = q["store"]["local"]
    piece = payload(b,i)
    if (not piece or piece[1]!=1 or piece[2]["arity"]!=1 or piece[-1]
            or q["place"]["projection"][0]!="deref" or not b.root(dest)):
        return
    title = piece[2]["name"]
    if b.root(l):
        for t in b.overlays[1,dest]:
            if t.m.role!="arrow" or not on_site(b,i,t.m):
                continue
            source = column(b,l,t.m,0)
            name = column(b,dest,t.m,1)
            if not source or not name:
                continue
            desc = "the "+title+" part of *"+source
            hit = t.match(quote(name+" receives an immutable reference to "+desc+"."),
                          quote(desc+" borrowed for "+name+" (immutable)."),context=qualifier(b,i))
            if hit:
                b.record([i,j],[hit],"reference to selected payload behind named reference")
                return
        return
    first = only(b.defs[l])
    if first is None or not b.scratch(l) or not b.reaches(first,i):
        return
    issue = only(k for k in b.peers(b.events[first]["at"],"Borrow") if issue_store(b,k)==first)
    if (issue is None or b.events[issue]["kind"]!="Shared" or b.events[issue]["place"]["projection"]
            or not any(h[4]==b.owner and list(h[:2])==b.site(issue)["span"] for h in b.d.hir["address"])):
        return
    src = b.events[issue]["place"]["local"]
    if checked is not None:
        name=b.root(src)
        if name:
            for hit,_,_ in payload_use(b,i,j,name,title,checked):
                checked.add((hit[0],"pair"))
        return
    for t,owner in anchors(b,src):
        if not on_site(b,issue,t.m):
            continue
        root = starts(b,issue,t,owner)
        if not root:
            continue
        b.record([issue,first],[root],"immutable borrow of match input")
        for hit,shared,ends in payload_use(b,i,j,owner,title,None):
            m=b.by_target[hit[0]].m
            if m.role!="dot" or not on_site(b,i,m):
                continue
            b.record([i,j],[root,hit],"pattern reference through borrowed scrutinee",
                     via=(issue,*ends))
            if shared:
                b.record(shared,[root,hit],"formatting a pattern reference until the same return",
                         via=(issue,i,j,*ends))
            return


def inspect(d):
    """Re-read the two styles on each actual target, including calls
    whose hover text is shared with the definition dot.
    """
    candidates=set()
    for h,m in enumerate(d.marks):
        if not m.hit:
            continue
        for style,w in enumerate(m.words):
            if "this assert_eq! fails, " in w or "this assert_ne! fails, " in w:
                d.flag(m,"assertion reporter","failure-only boundary in ordinary explanation",style)
            if ("Both borrows end when " in w or "That borrow ends when the call in " in w
                    or "the String in " in w and " variant" in w and " immutably borrows " in w):
                candidates.add(h)
    if not candidates:
        return
    targets=list(pointer_targets(d))
    checked=set()
    for raw in d.bodies.values():
        b=Body(d,raw,targets)
        for i in b.kind["Borrow"]:
            e=b.events[i]
            if (e["kind"]!="Shared" or e["store"]["projection"]
                    or not b.v[e["place"]["local"]]["immutable_ref"]):
                continue
            j=issue_store(b,i)
            if j is not None:
                by_pattern(b,i,j,checked)
    d.stats["pattern reference checks"]+=len(candidates)
    for h in sorted(candidates):
        if (h,"pair") in checked:
            continue
        for style in [s for s in range(2) if (h,s) not in checked] or [0,1]:
            d.flag(d.marks[h],"pattern reference","unconfirmed type, path, use or return",style)


def forwarded(b,i,j):
    q = b.events[i]
    l = q["place"]["local"]
    if q["place"]["projection"]!=["deref"] or not b.root(l):
        return
    n = sole(b,j)
    if n is None:
        return
    read = b.events[n]
    if read["k"]=="Borrow" and read["kind"]=="Shared" and not read["place"]["projection"]:
        # A comparison takes a reference to this reborrow.
        ref = issue_store(b,n)
        arg = sole(b,ref,READS) if ref is not None else None
        c = call(b,arg) if arg is not None else None
        if not c or operator(b,c) not in (">",">=","<","<=","==","!="):
            return
        pos = b.events[arg]["ordinal"]
        if pos not in (1,2) or c.block["arguments"][pos-1]["span"]!=b.site(i)["span"]:
            return
        for t,name in anchors(b,l):
            if not on_site(b,i,t.m):
                continue
            hit = starts(b,i,t,"*"+name)
            if hit:
                b.record([i,j],[hit],"reborrow used by comparison")
                return
    elif read["k"] in READS and b.definition(n)==j and read["copy_type"]:
        store = only(k for k in b.peers(read["at"],"Assignment") if using(b,k)==n)
        if store is None:
            return
        out = b.events[store]["place"]
        op = written(b,store)
        if (not op or op[-1]!="assign" or list(op[10:12])!=b.site(i)["span"]
                or out["projection"] or not b.v[out["local"]]["immutable_ref"]):
            return
        dest = out["local"]
        for t in b.overlays[0,l]:
            if t.m.role!="arrow" or not on_site(b,i,t.m):
                continue
            src = column(b,l,t.m,0)
            name = column(b,dest,t.m,1)
            if not src or not name:
                continue
            hit = t.match(quote(name+" receives an immutable reference to *"+src+"."),
                          quote("*"+src+" borrowed for "+name+" (immutable)."),context=qualifier(b,i))
            if not hit:
                continue
            for dot,label in anchors(b,dest):
                if label!=name or not on_site(b,store,dot.m):
                    continue
                text = " an immutable reborrow through "+src+"."
                cite = dot.match(quote(name+" now holds"+text),quote(name+" gets"+text),
                                 context=qualifier(b,store))
                if cite:
                    b.record([i,j,n,store],[hit,cite],"reborrow supplied to reference assignment")
                    return


def reborrows(b):
    from rv3_bound_refs import bindings
    bindings(b)
    for i in b.kind["Borrow"]:
        q = b.events[i]
        if (b.rows[i]["rule"] or b.reasons[i] or q["kind"]!="Shared"
                or not q["place"]["projection"] or not b.v[q["place"]["local"]]["immutable_ref"]
                or q["store"]["projection"] or not b.v[q["store"]["local"]]["immutable_ref"]):
            continue
        j = issue_store(b,i)
        if j is not None:
            by_pattern(b,i,j)
            forwarded(b,i,j)
