"""Additional raw-argument readings. Match both styles at reachable targets.

Start at a call with a written, numbered argument. An NLL end can locate a
sentence, but does not identify the referent behind an operand.
"""
from dataclasses import dataclass
from rv3_borrows import issued, edge_matches, erased
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import anchors, on_site, qualifier, resolved_use
from rv3_inventory import loc, region_points
from rv3_link_index import subscript
from rv3_observe import only, quote
from rv3_paths import written_row


@dataclass
class Input:
    c: object
    j: int
    slot: int
    defs: tuple
    text: str
    ty: str
    comparison: bool


def label(b, c):
    start, stop = c.written[:2]
    peers = [n for n in b.kind["CallResult"] if n != c.result
             and b.events[n].get("callee") == c.block["callee"]
             and written_row(b, n) == written_row(b, c.result)]
    if not peers:
        return c.target()
    if any(b.site(n)["span"][0] == start for n in peers):
        return
    s = b.d.source[start:stop].decode()
    if all(b.source(n, "span") != s for n in peers) and len(s.encode()) <= 76 and len(s.split()) <= 4:
        if all(x.isalnum() or x in "_ :(),&.[]*" for x in s):
            return s
    # Only ASCII positions have a simple character/display correspondence.
    before = b.d.source[:start].rsplit(b"\n", 1)[-1]
    if all(32 <= k < 127 for k in before):
        return c.target() + f" at column {len(before) + 1}"


def before(b, end, stops, l=None):
    """Which normal histories reach a specified cut, and from which definitions?"""
    if not stops or end in stops:
        return
    pending, visiting, closed = [(end, False)], set(), set()
    reached = set()
    while pending:
        here, leave = pending.pop()
        if here in stops:
            reached.add(here)
            continue
        if here in closed:
            continue
        if leave:
            visiting.remove(here)
            closed.add(here)
            continue
        if here in visiting or here == (0, 0):
            return None
        visiting.add(here)
        if l is not None and here != end and any(b.events[k]["place"]["local"] == l for k in b.at[loc(here)]):
            return None
        bb, pos = here
        pred = [(bb, pos - 1)] if pos else b.pred.get(here)
        if not pred:
            return None
        pending.append((here, True))
        pending.extend((p, False) for p in pred)
    if reached != stops:
        return None
    return closed


def complete(b, j, defs):
    """Require each private definition to supply this use once on every normal path."""
    e=b.events[j]
    end=tuple(e["at"])
    stops={tuple(b.events[n]["at"]) for n in defs}
    if len(stops)!=len(defs):
        return False
    closed=before(b,end,stops,e["place"]["local"])
    if closed is None:
        return False
    for point in closed | stops:
        if point == end:
            continue
        successors = set(edges(b, list(point)))
        if not successors or not successors <= closed:
            return False
    return True


def route(b, c, pos):
    j = c.args.get(pos)
    if (j is None or not c.written or c.written[-1] != "call"
            or c.written_position(pos) != (pos, len(c.block["arguments"]))
            or c.written[2] != c.written[3] or c.site["macros"]
            or c.block.get("call_source")!="Normal" or c.target() not in c.names()
            or not c.argument(pos-1) or list(c.argument(pos-1)[:2])!=c.block["arguments"][pos-1]["span"]):
        return
    m = b.events[j]
    p = m["place"]
    l = p["local"]
    if (m["k"] != "Move" or m["op"] != "Call" or m["ordinal"] != pos
            or not m["copy_type"] or len(m["move_out"]) != 1
            or p["projection"] or not b.scratch(l) or only(b.users[l]) != j
            or not b.v[l]["ty"].startswith(("*const ", "*mut "))
            or b.v[l]["ty"] != erased(m["type"])):
        return
    standard = c.block["callee"] in ("std::ptr::eq", "core::ptr::eq")
    if standard and (c.written[-2] != 2 or not m["type"].startswith("*const ")):
        return
    name = label(b, c)
    defs = tuple(b.defs[l])
    if not name or len(defs) not in (1, 2) or not complete(b, j, defs):
        return
    span = c.argument(pos-1)[:2]
    legs = set()
    for i in defs:
        e, site = b.events[i], b.site(i)
        src = e.get("input")
        if (e["k"] != "Assignment" or e["op"] != "RawPtr" or e["place"] != p
                or e["type"] != m["type"] or not src or src["projection"][-1:] != ["deref"]
                or site["macros"] or site["span"] != site["callsite"]):
            return
        if len(defs) == 1:
            if b.definition(j) != i or site["span"] != list(span):
                return
        else:
            u,v = site["span"]
            arm = only(a for a in b.d.hir["leg"] if a[4] == b.owner and a[7:9] == span
                       and a[0] <= u < v <= a[1] and a[-1] in ("if", "else"))
            if not arm:
                return
            legs.add((arm[5], arm[6], arm[-1]))
    if len(defs) > 1 and (len({x[0] for x in legs}) != 1 or {(n,k) for _,n,k in legs} != {(0,"if"), (1,"else")}):
        return
    mime = b.v[l]["ty"]
    ty = mime.removesuffix("std::string::String") + "String" if mime.endswith(" std::string::String") else mime
    return Input(c, j, pos, defs, name, ty, standard)


def reference(b, a, i):
    src = b.events[i]["input"]
    if src["projection"] != ["deref"]:
        return
    l = src["local"]
    v = b.v[l]
    mut = a.ty.startswith("*mut ")
    if (not v["ref"] or v["immutable_ref"] == mut
            or v["ty"] != ("&mut " if mut else "&") + erased(b.events[i]["type"]).split(" ", 1)[1]):
        return
    return l


def address(b, a, i):
    """Check the immediately preceding reference assignment and its issue."""
    l = reference(b, a, i)
    if l is None or not b.scratch(l):
        return
    ref = only(b.defs[l])
    if ref is None or not b.reaches(ref, i):
        return
    issue = issued(b, ref)
    # Only the explicit reference at this expression, never a receiver
    # auto-borrow. issued() checks its Ref assignment and borrow kind.
    if issue is None or b.events[ref].get("auto_ref") is not False:
        return
    e = b.events[issue]
    bb, k = b.events[i]["at"]
    span = b.site(i)["span"]
    if (e["at"] != [bb, k - 1] or e["store"] != {"local": l, "projection": []}
            or b.site(issue)["span"] != span or b.site(issue)["macros"]
            or not only(t for t in b.d.hir["address"] if t[4] == b.owner and list(t[:2]) == span)):
        return
    # Check the loan's *own* region in both inventories. An indexed
    # region exit alone does not establish the points before the exit.
    table = "inferred" if e["loan"] is None else "indexed"
    data = b.raw[table].get(str(e["region"]))
    if not data:
        return
    live = set(region_points(data))
    if not {(bb, k-1), (bb, k)} <= live or (bb, k+1) in live:
        return
    p = e["place"]
    if not p["projection"]:
        prefix = "&" if e["kind"] == "Shared" else "&mut "
        if b.v[l]["ty"] != prefix + b.v[p["local"]]["ty"]:
            return
    end = only(n for n in b.peers([bb,k], "LoanEnd", e["place"])
               if b.events[n]["successor"] == [bb,k+1] and edge_matches(b, issue, n))
    if end is not None:
        return issue, ref, end


def borrow_view(t):
    """Require a point and inspect the entire combined hover in each style.

    An unnamed path on a neighboring sentence leaves the scope of
    the borrowing clauses ambiguous, even if one matches in isolation.
    """
    return (t.m.end == t.m.line and len(t.words) == len(t.m.words) == 2
            and all("on this path, " not in text.lower() for text in t.m.words)
            and not any("on this path, " in prefix.lower()
                        for seq in t.words for prefix, _ in seq))


def paired(b, a, i, t, full, brief):
    if not (on_site(b, i, t.m) and t.m.line == written_row(b, a.j)):
        return
    return t.match(full, brief, context=qualifier(b, i))


def convert(b, a, i, views, origin, short, ids, reason, via=(), *, cue=None, adjacent=None):
    d = f"{a.ty} for argument {a.slot} of {a.text}."
    for t in views:
        if ids and not borrow_view(t):
            continue
        hit = paired(b, a, i, t, quote(f"Rust converts {origin} to {d}"), quote(short + " as " + d))
        if hit:
            if adjacent and not adjacent(t, hit):
                continue
            if cue and any(seq[at][0]!=cue for seq,(at,_) in zip(t.words,hit[1:],strict=True)):
                continue
            before = len(b.conclusions)
            b.record([*ids, i, a.j], [hit], reason, via=[a.c.result, *via])
            if len(b.conclusions) != before:
                return True
    return False


def matching_loans(b, a, i):
    """Only the end itself, or the other input of this exact invocation."""
    from rv3_pointers import at_address, displayed
    for n, k, store in at_address(b, i):
        for t, _ in displayed(b, n, [n,i,a.j]):
            yield t, [n,k,store]
    if a.slot != 1 or not a.comparison:
        return
    other = route(b, a.c, 2)
    if not other or len(other.defs) != 1:
        return
    second, = other.defs
    ref = address(b, other, second)
    if not ref:
        return
    k, store, end = ref
    x = b.events[k]
    if (x["loan"] is None or x["kind"] != "Shared" or not b.reaches(i,k)
            or not resolved_use(b,x["place"]["local"],b.site(k)["span"],False)):
        return
    for t,_ in displayed(b,k,[k,store,second,end,other.j]):
        yield t, [k,store,second,end,other.j]


def field_name(b, i):
    from rv3_contact import field_at
    src=b.events[i]["input"]
    path=src["projection"][:-1]
    l=src["local"]
    f=only(h for h in b.d.hir["field"] if h[4]==b.owner and list(h[:2])==b.site(i)["span"])
    if (not f or len(path)!=1 or not isinstance(path[0],dict) or set(path[0])!={"field"}
            or not resolved_use(b,l,list(f[6:8]),True)):
        return
    key=only(set(v for v in b.addressed.values() if v.local==l and v.body==b.body))
    if not key:
        return
    slot=path[0]["field"]
    declared=field_at(b.d.members[key],(slot,))
    if declared!=str(f[-1]) and not (declared is None and b.v[l]["ty"].startswith("(") and str(f[-1])==str(slot)):
        return
    s=b.source(i,"span")
    if s==b.root(l)+"."+str(f[-1]):
        return s


def returned(b,a,i,l):
    """Call result converted after the producer's normal return."""
    p=only(b.defs[l])
    if p is None or not b.reaches(p,i):
        return
    x=b.events[p]
    if (x["k"]!="CallResult" or x["place"]!={"local":l,"projection":[]}
            or b.v[l]["ty"]!=erased(x["type"]) or b.site(p)["span"]!=b.site(i)["span"]):
        return
    c=call(b,p)
    if (not c or c.result!=p or not c.written or c.target() not in c.names()
            or c.block.get("call_source")!="Normal" or bool(c.block.get("method"))!=(c.written[-1]=="method")):
        return
    name=b.source(i,"span")
    full=quote(f"Rust converts {name}’s returned reference to {a.ty} for {a.text} (argument {a.slot}).")
    brief=quote(f"Reference from {name} as {a.ty} for argument {a.slot} of {a.text}.")
    def record(t,via,why):
        hit=paired(b,a,i,t,full,brief)
        if hit:
            size=len(b.conclusions)
            b.record([p,i,a.j],[hit],why,via=[a.c.result,*via])
            return len(b.conclusions)>size
    for t,via in matching_loans(b,a,i):
        if record(t,via,"reference result converted to raw argument"):
            return
    # The physical target may also be the producer's own receiver.
    j=c.args.get(1)
    if j is None:
        return
    d=b.definition(j)
    if d is None:
        return
    k=issued(b,d)
    if k is None:
        k=only(b.peers(b.events[d]["at"],"Copy"))
    if k is None or b.events[k]["place"]["projection"]:
        return
    z=b.events[k]["place"]["local"]
    arg=c.argument(0)
    if not arg or not resolved_use(b,z,list(arg[:2]),True):
        return
    views=[t for t,_ in anchors(b,z,("dot","call"),(0,)) if on_site(b,k,t.m)]
    for t in views:
        if record(t,[j,d,k],"receiver and converted result of that application"):
            return


def direct_interval(b, k, name, t, hit):
    """The conversion and both ends of the written borrow share one hover."""
    from rv3_borrows import mut_required
    q=b.events[k]
    shared=q["kind"]=="Shared"
    kind="immutable" if shared else "mutable"
    if not t.m.binding or t.m.binding.local!=q["place"]["local"] or t.m.binding.body!=b.body:
        return False
    why="requires mut on "+name if not shared and mut_required(b,t.m,q["place"]) else ""
    label=f"The {kind} borrow of {name}"
    before=(label+" starts here"+(f" ({why})" if why else "")+".",
            f"{name} borrowed ({kind}"+(f", {why}" if why else "")+").")
    after=(label+" ends here.",label+" ends.")
    for seq,(i,width),start,end in zip(t.words,hit[1:],before,after,strict=True):
        if (not i or i+width>=len(seq) or seq[i-1]!=("",start)
                or seq[i+width]!=("",end)):
            return False
    return True


def checked_normal(b, k):
    block = b.blocks[k]
    if (not block["checked"] or not block["real"] or block["cleanup"] or block.get("invalid")
            or any(t not in block["checked_targets"] or t[1] for t in block["targets"])):
        return
    normal = [n for n, _ in edges(b, block["end"])]
    if normal and block.get("failure_macro"):
        return
    if not all(b.blocks[n]["real"] and b.blocks[n]["checked"] for n in normal):
        return
    if block.get("switch"):
        cases = {n for _, n in block["switch"]} | {block["otherwise"]}
        if cases != set(normal) or len(cases) != len(normal):
            return
    return normal


def assertion_reporter(b, split, arm):
    # This proof needs only the generated nonreturning reporter, not
    # the polarity of the test. In particular assert!(!x) may invert it.
    test, stop = b.blocks[split], b.blocks[arm]
    if (stop.get("failure_macro") != "assert_macro" or stop.get("panic_target") != "Panic"
            or stop.get("callee") != "core::panicking::panic" or stop.get("panic") is not False
            or checked_normal(b, arm) != [] or stop["targets"] != stop["checked_targets"]
            or test.get("switch") != [["0", test["targets"][0][0]]]
            or not test.get("tested") or test["tested"]["projection"]
            or b.v[test["tested"]["local"]]["ty"] != "bool"
            or test["targets"] != test["checked_targets"]
            or test["targets"] != [[test["switch"][0][1], 0], [test["otherwise"], 0]]):
        return False
    site = b.sites[loc(stop["end"])]
    x, y = site["callsite"]
    left, right = b.sites[loc(test["end"])]["callsite"]
    tests = list(b.peers(test["end"], {"Move", "Copy"}, test["tested"]))
    return bool(len(tests) == 1 and b.events[tests[0]].get("op") == "SwitchInt"
                and site["macros"] and x <= left < right <= y
                and only(key for (owner, key), h in b.d.legs.items()
                         if owner == b.owner and h[-1] == "if"
                         and h[:2] == h[4:6] == h[8:10] == (x, y)))


def reaches_match(b, split):
    # Every earlier normal path must rejoin at this match, except
    # for the direct failure arm of a compiler-identified assertion.
    # A path still on the stack is a cycle, never proof of convergence.
    finished, visiting = {split}, set()
    work = [(0, False)]
    while work:
        k, leaving = work.pop()
        if k in finished:
            continue
        if leaving:
            visiting.remove(k)
            finished.add(k)
            continue
        if k in visiting:
            return False
        children = checked_normal(b, k)
        if not children:
            return False
        if len(children) == 2:
            children = [u for u in children if not assertion_reporter(b, k, u)]
            if not children:
                return False
        work.append((k, True))
        visiting.add(k)
        work.extend((u, False) for u in children)
    return True


def checked_argument_arm(b, choice, events):
    from rv3_paths import outcomes
    _, _, split, leg, discr = choice
    normal = checked_normal(b, split)
    if (not normal or leg not in normal or len(set(normal)) < 2
            or b.blocks[split]["targets"] != b.blocks[split]["checked_targets"]
            or b.events[discr]["at"][0] != split or not reaches_match(b, split)):
        return False
    # The receiver, reborrow, conversion and call must be on that
    # same selected edge. Follow only real normal successors. Extra
    # checked successors of FalseEdge do not reach the next statement.
    point = (leg, 0)
    visited = set()
    for i in events:
        goal = tuple(b.events[i]["at"])
        if [q for q in outcomes(b, goal[0]) if q[0] == "variant"] != [choice]:
            return False
        while point != goal:
            if point in visited or not checked_normal(b, point[0]):
                return False
            visited.add(point)
            point = only(edges(b, list(point)))
            if point is None:
                return False
    exits = checked_normal(b, point[0])
    return (list(point) == b.blocks[point[0]]["end"] and exits is not None
            and len(exits) == 1)


def index_receiver(b, k, sub, name, t, hit, address, argument):
    """Check the receiver sentence beside the reborrow in both styles."""
    from rv3_paths import outcomes
    choices=[q for q in outcomes(b,b.events[k]["at"][0]) if q[0]=="variant"]
    if len(choices)>1 or (choices and not checked_argument_arm(
            b, choices[0], (sub.loan, k, address, argument))):
        return False
    cue="When Rust matches "+choices[0][1]+", " if choices else ""
    before=(f"Rust borrows {name} immutably for {sub.text}.",
            ("immutable" if cue else "Immutable")+f" borrow of {name} for {sub.text}.")
    for seq,(i,_),text in zip(t.words,hit[1:],before,strict=True):
        if (not i or seq[i-1]!=(cue,text) or not qualifier(b,sub.loan)(t.m,seq,i-1,1)):
            return False
    return True


def reference_origin(b,a,i,l):
    q=address(b,a,i)
    if not q:
        return returned(b,a,i,l)
    k,r,end=q
    issue=b.events[k]
    p=issue["place"]
    x=p["local"]
    if issue["loan"] is not None:
        if a.comparison or p["projection"] or not resolved_use(b,x,b.site(i)["span"],False):
            return
        name=b.root(x)
        if not name:
            return
        arg=("&" if issue["kind"]=="Shared" else "&mut ")+name
        if arg!=b.source(i,"span"):
            return
        views=[t for t,_ in anchors(b,x,("dot","call"),(0,1)) if on_site(b,k,t.m) and on_site(b,end,t.m)]
        return convert(b,a,i,views,arg,arg,[k,r],"borrow converted to a raw input of this function",[end],
                       adjacent=lambda t,hit:direct_interval(b,k,name,t,hit))
    if p["projection"]!=["deref"] or issue["kind"]!="Shared" or not b.v[x]["immutable_ref"]:
        return
    out=only(b.defs[x])
    if out is None or not b.reaches(out,k):
        return
    sub=subscript(b,out)
    if (not sub or sub.mutable or b.source(i,"span")!="&"+sub.text
            or b.v[x]["ty"]!=b.v[l]["ty"]):
        return
    root=b.events[sub.loan]["place"]["local"]
    views=[t for t,_ in anchors(b,root,("dot","call"),(0,1)) if on_site(b,sub.loan,t.m)]
    origin="an immutable reborrow of "+sub.text
    name=b.root(root)
    if name:
        convert(b,a,i,views,origin,"An"+origin[2:],[k,r],"reborrow of index result for raw argument",
                [out,*sub.inputs(),end],adjacent=lambda t,hit:index_receiver(b,k,sub,name,t,hit,i,a.j))


def static_source(b,a,i):
    """Distinguish a static reference element from &STATIC itself."""
    src=b.events[i]["input"]
    projection=src["projection"][:-1]
    ids=[i,a.j]
    via=[]
    if not projection:
        addr=address(b,a,i)
        if not addr:
            return
        k,r,end=addr
        issue=b.events[k]
        if issue["loan"] is not None or issue["kind"]!="Shared" or issue["place"]["projection"]!=["deref"]:
            return
        base=issue["place"]["local"]
        ids.extend([k,r])
        via.append(end)
        at=k
    elif (len(projection)==2 and projection[0]=="deref" and isinstance(projection[1],dict)
          and set(projection[1])=={"index"}):
        base=src["local"]
        at=i
    else:
        return
    v=b.v[base]
    origin=only(b.defs[base])
    if origin is None or not b.reaches(origin,at) or not v.get("static") or v.get("thread_local"):
        return
    item=v.get("item_body")
    dec=b.d.bodies.get(item,{}).get("static_item")
    x=b.events[origin]
    if (not dec or dec["mutable"] or v.get("item")!=dec["name"] or x.get("static_address")!=item
            or x["op"]!="Use" or not x["constant"] or x["place"]!={"local":base,"projection":[]}):
        return
    ids.append(origin)
    name=dec["name"]
    if projection:
        index=projection[1]["index"]
        z=only(b.defs[index])
        if z is None or not b.reaches(z,i) or not b.scratch(index):
            return
        e=b.events[z]
        if e["op"]!="Use" or not e["constant"] or e.get("usize") is None or e["type"]!="usize":
            return
        op=only(h for h in b.d.hir["operation"] if h[4]==b.owner and h[-1]=="index" and list(h[:2])==b.site(i)["span"])
        if not op or list(op[10:12])!=b.site(z)["span"]:
            return
        text=name+"["+str(e["usize"])+"]"
        if b.source(i,"span")!=text:
            return
        via.append(z)
    else:
        if (b.source(i,"span")!="&"+name or not v["immutable_ref"]
                or v["ty"]!=b.v[src["local"]]["ty"]):
            return
        text="the reborrow &"+name
    return text,ids,via


def identifies_call(b,a,i,l):
    """Check whether a plain named argument distinguishes its call."""
    name=b.root(l)
    if not name or b.source(i,"span")!=name:
        return False
    for result in b.kind["CallResult"]:
        if (result==a.c.result or b.events[result].get("callee")!=a.c.block["callee"]
                or written_row(b,result)!=written_row(b,a.c.result)):
            continue
        c=call(b,result)
        if not c:
            return False
        peer=route(b,c,a.slot)
        if not peer or len(peer.defs)!=1:
            return False
        other,=peer.defs
        local=reference(b,peer,other)
        if local is None or local==l or not b.root(local) or b.root(local)==name:
            return False
        if b.source(other,"span")!=b.root(local) or not resolved_use(b,local,b.site(other)["span"],True):
            return False
    return True


def together(b,a,i,l):
    second=route(b,a.c,2)
    if (not second or len(second.defs)!=1 or second.ty!=a.ty or second.text!=a.text
            or not b.root(l) or not resolved_use(b,l,b.site(i)["span"],True)):
        return
    z,=second.defs
    if not b.reaches(i,z):
        return
    source=static_source(b,second,z)
    if not source:
        return
    text,ids,via=source
    limit=only(b.peers(b.events[i]["at"],"ReferenceLastUse",dict(local=l,projection=[])))
    if limit is None:
        return
    for t,who in anchors(b,l,("dot","call")):
        if (who!=b.root(l) or not all(on_site(b,n,t.m) for n in (i,z,a.j))
                or not borrow_view(t)):
            continue
        hit=paired(b,a,i,t,quote(f"Rust converts {who}, then {text}, to {a.ty} for {a.text}."),
                       quote(f"First {who}, then {text}, as {a.ty} for {a.text}."))
        if (not hit and b.events[i]["at"][0]==b.events[a.j]["at"][0] and text.startswith("the reborrow &")
                and identifies_call(b,a,i,l)):
            tail=quote(f"The reborrow {b.source(z,'span')} supplies the second {a.ty}.")
            mini=quote(f"Second {a.ty} from the reborrow {b.source(z,'span')}.")
            for subject in ("the current reference in "+who,"the reference in "+who):
                dest=f"the first raw pointer for {a.c.target()}."
                hit=paired(b,a,i,t,[quote(f"The last direct use of {subject} forms {dest}"),tail],
                                [quote(f"Last direct use of {subject} for {dest}"),mini])
                if hit:break
        if hit:
            b.record([i,a.j,*ids],[hit],"two raw inputs including the exact static source",via=[a.c.result,limit,*via])
            return


def alternatives(b,a):
    from rv3_pointers import displayed
    ids=[]
    hits=[]
    via=[a.c.result]
    word="first" if a.slot==1 else "second"
    for i in a.defs:
        row=address(b,a,i)
        if not row:
            return
        k,ref,end=row
        e=b.events[k]
        p=e["place"]
        if (e["loan"] is None or e["kind"]!="Shared" or p["projection"]
                or not resolved_use(b,p["local"],b.site(k)["span"],False)):
            return
        found=[]
        for t,x in displayed(b,k,[k,ref,i,end]):
            if not borrow_view(t):
                continue
            if len(a.defs)>1:
                if x!=b.root(p["local"]) or "&"+x!=b.source(i,"span"):
                    continue
                d=f"{a.ty} for argument {a.slot} of {a.text}."
                hit=t.match(quote(f"Rust converts &{x} to {d}"),quote(f"&{x} as {d}"),
                            context=qualifier(b,i,distinguish=True))
            else:
                dest=f"the {word} raw pointer for {a.text}"
                hit=paired(b,a,i,t,quote(f"Rust borrows {x} immutably until it forms {dest}."),
                           quote(f"{x} borrowed immutably until {dest} is ready."))
            if hit:
                found.append(hit)
        if not found:
            return
        ids.extend([k,ref,i])
        if len(a.defs)>1:
            via.append(end)
        else:
            ids.append(end)
        hits.append(found[0])
    # The single movement at the join needs both conditional sentences.
    if len({(h[0],h[1][0],h[2][0]) for h in hits})==len(hits):
        b.record([*ids,a.j],hits,"each addressed arm of a raw input",via=via)


def held_address(b,a,i,l):
    from rv3_pointers import held, at_address, displayed, created_for
    name=b.root(l)
    if not name or not resolved_use(b,l,b.site(i)["span"],True):
        return
    word="first" if a.slot==1 else "second"
    for t,who in anchors(b,l,("dot","call")):
        if who!=name:
            continue
        hit=paired(b,a,i,t,quote(f"Rust passes {name} as {a.ty} to {a.text} (argument {a.slot})."),
                   quote(f"{name} as {a.ty} for argument {a.slot} of {a.text}."))
        if hit:
            b.record([i,a.j],[hit],"held reference converted for this raw argument",via=[a.c.result],
                     related=[l])
            return
    # Reuse the established wording after the cross-block route proof.
    if not b.reasons[i]:
        held(b,i,l,a.c,a.j,word,a.text)
    if b.reasons[i]:
        return
    # A simultaneous end can mention the correct input even in the
    # absence of a separate last-direct-use sentence.
    for t,via in matching_loans(b,a,i):
        hit=paired(b,a,i,t,quote(f"Rust passes {name} as {a.ty} to {a.text} (argument {a.slot})."),
                   quote(f"{name} as {a.ty} for argument {a.slot} of {a.text}."))
        if hit:
            b.record([i,a.j],[hit],"held reference converted as a loan ends",via=[a.c.result,*via],
                     related=[l])
            return
    for end,k,ref in at_address(b,i):
        who,path=created_for(b,ref,end)
        why=" created for "+who if who else ""
        for t,subject in displayed(b,end,[end,i,a.j]):
            head="The immutable borrow of "+subject+why+" ends "
            hit=paired(b,a,i,t,quote(head+f"as Rust uses {name} to form the {word} raw pointer for {a.text}."),
                       quote(head+f"at the {word} raw pointer from {name} for {a.text}."))
            if hit:
                b.record([i,a.j],[hit],"named reference used for this raw argument",
                         via=[a.c.result,k,ref,*path,end],related=[l])
                return


def initial_field(b,i,k,ref):
    """Prove an original initializer, without inferring the current field value."""
    from rv3_receipts import inputs
    q=b.events[k]
    raw=b.events[i]
    src=raw.get("input")
    if not src or len(src["projection"])!=2 or src["projection"][1]!="deref":
        return
    part=src["projection"][0]
    if not isinstance(part,dict) or set(part)!={"field"}:
        return
    root=src["local"]
    init=only(b.defs[root])
    slot=part["field"]
    if (init is None or not b.v[root]["user"] or b.site(init)["macros"]
            or not before(b,tuple(raw["at"]),{tuple(b.events[init]["at"])})):
        return
    dest=b.events[init]
    if (dest["place"]!={"local":root,"projection":[]} or not dest.get("aggregate")
            or dest["aggregate"]["kind"] not in ("tuple","struct")):
        return
    send=(inputs(b,init) or {}).get(slot)
    if send is None:
        return
    m=b.events[send]
    j=b.definition(send)
    if m["k"]!="Move" or len(m["move_out"])!=1 or j is None or b.events[j]["type"]!=m["type"]:
        return
    reborrow=issued(b,j)
    if reborrow is None or issued(b,ref)!=k:
        return
    v=b.events[reborrow]
    x=q["store"]["local"]
    block,stmt=q["at"]
    if (v["kind"]!="Shared" or v["loan"] is not None or v["at"]!=[block,stmt+1]
            or v["place"]!={"local":x,"projection":["deref"]}
            or q["loan"] is None or q["kind"]!="Shared" or q["store"]["projection"]
            or q["place"]["projection"] or not b.scratch(x) or only(b.defs[x])!=ref
            or b.site(j)["span"]!=b.site(k)["span"] or b.site(k)["macros"]):
        return
    a,z=b.site(init)["span"]
    c,d=b.site(k)["span"]
    if not a<=c<d<=z:
        return
    who=b.root(q["place"]["local"])
    if who and b.source(k,"span")=="&"+who:
        return who,[init,send,j,reborrow]


def end_of_field(b,a,i,name):
    """An earlier borrow ends on the address, and the second argument
    issues a separate borrow of its source. Never use that coincidence
    to infer the value of the field.
    """
    from rv3_pointers import at_address, displayed
    if (a.slot!=1 or not a.comparison or len(a.defs)!=1
            or a.ty not in ("*const String","*const i32","*const &i32")):
        return
    l=b.events[i]["input"]["local"]
    first=tuple(b.events[i]["at"])
    seen=set()
    todo=list(edges(b,list(first)))
    while todo:
        here=todo.pop()
        if here in seen:
            continue
        seen.add(here)
        for n in b.at.get(loc(here),()):
            e=b.events[n]
            if e["k"] in ("ScopeEnd","LoanEnd","ReferenceLastUse"):
                continue
            if any(p and p["local"]==l for p in (e["place"],e.get("input"),e.get("store"))):
                return
        todo.extend(edges(b,list(here)))
    other=route(b,a.c,2)
    if not other or len(other.defs)!=1 or other.ty!=a.ty:
        return
    second,=other.defs
    new=address(b,other,second)
    if not new:
        return
    borrow,slot,stop=new
    q=b.events[borrow]
    if (q["kind"]!="Shared" or q["loan"] is None or q["place"]["projection"]
            or not b.reaches(i,borrow) or not resolved_use(b,q["place"]["local"],b.site(borrow)["span"],False)):
        return
    for end,k,ref in at_address(b,i):
        old=b.events[k]
        if old["place"]!=q["place"] or old["loan"]==q["loan"]:
            continue
        at=tuple(b.events[end]["at"])
        if at!=first or b.events[end].get("successor")!=[at[0],at[1]+1]:
            continue
        for t,x in displayed(b,end,[end,i,a.j,second]):
            if x!=b.root(q["place"]["local"]):
                continue
            old_input=initial_field(b,i,k,ref)
            prior=[]
            long=[quote(f"Rust converts {name} to {a.text}’s first {a.ty} to compare addresses."),
                  quote(f"This is {name}’s last direct use.")]
            short=[quote(f"Last direct use of {name} as {a.text}’s first {a.ty} for comparing addresses.")]
            if old_input:
                who,prior=old_input
                if who!=x or not resolved_use(b,q["place"]["local"],b.site(k)["span"],False):
                    continue
                long=[quote(f"Rust still tracks {name}’s original &{who}."),
                      quote(f"{name}’s last direct use forms {a.text}’s first {a.ty} to compare addresses.")]
                short.insert(0,quote(f"Original &{who} for {name} still tracked."))
            hit=paired(b,a,i,t,long,short)
            if hit:
                b.record([i,a.j],[hit],"last direct use of a field as an address for comparison",
                         via=[a.c.result,k,ref,end,borrow,slot,second,stop,other.j,*prior],related=[l])
                return True


def guard_variant(b, ref, i):
    # The same physical dot can carry both Left and Right.
    # Require one selected enum discriminant of this *same* root
    # and the downcast of exactly that variant in the guard loan.
    from rv3_paths import outcomes
    src=ref["place"]
    parts=src["projection"]
    if (len(parts)!=2 or not all(isinstance(p,dict) for p in parts)
            or set(parts[0])!={"downcast"} or set(parts[1])!={"field"}):
        return
    for kind,name,_,_,n in outcomes(b,b.events[i]["at"][0]):
        if (kind!="variant" or n is None or
                before(b,tuple(b.events[i]["at"]),{tuple(b.events[n]["at"])}) is None):
            continue
        test=b.events[n]
        if (test.get("op")!="Discriminant" or test["input"]!=dict(local=src["local"],projection=[])):
            continue
        option=only(v for v in test["variants"] if v["index"]==parts[0]["downcast"]
                    and v["name"]==name and 0<=parts[1]["field"]<v["arity"])
        if option:
            yield n,f"When Rust matches {name}, "


def projected(b,a,i):
    src=b.events[i]["input"]
    l=src["local"]
    name=field_name(b,i)
    if name and end_of_field(b,a,i,name):
        return
    premises=[]
    cue=None
    if not name and src["projection"]==["deref","deref"] and b.v[l].get("guard_ref"):
        store=only(b.defs[l])
        if store is None or not b.reaches(store,i):
            return
        # A guard local is a view, distinct from the successful
        # binding. It need not own a column. Join its definition
        # to the exact pattern and the resolved use inside that
        # pattern's guard. No reliance on a post-guard read.
        q=issued(b,store)
        put=b.events[store]
        slot=put["place"]
        view=only(b.peers(put["at"],"GuardView",slot))
        v=b.v[l]
        name=b.root(l)
        if (q is None or view is None or not name or not v["immutable_ref"]
                or slot!=dict(local=l,projection=[]) or not a.ty.startswith("*const ")
                or v["ty"]!="&&"+erased(b.events[i]["type"]).split(" ",1)[1]
                or erased(put["type"])!=v["ty"] or put["op"]!="Ref"):
            return
        ref=b.events[q]
        region=region_points(b.raw["indexed"].get(str(ref["region"]),""))
        pat=b.site(view)
        use=b.site(i)
        if (ref["kind"]!="Shared" or ref["loan"] is None or ref["store"]!=slot
                or not all(tuple(b.events[n]["at"]) in region for n in (q,i))
                or pat!=b.site(q) or pat!=b.site(store) or pat!=v["source"]
                or any(s["macros"] or s["span"]!=s["callsite"] for s in (pat,use))
                or name!=b.source(i,"span") or name!=b.source(view,"span")
                or not only(d for d in v["names"] if d["place"]==slot and d["name"]==name
                            and d["source"]==pat)):
            return
        start,stop=pat["span"]
        x,y=use["span"]
        if (not only(h for h in b.d.hir["definition"] if h[4]==b.owner
                     and h[:2]==(start,stop) and h[-1]==name)
                or not only(h for h in b.d.hir["guard"] if h[4]==b.owner
                            and h[7]<=start<stop<=h[8]<=h[0]<=x<y<=h[1])
                or not only(h for h in b.d.hir["use"] if h[4]==b.owner
                            and h[:2]==(x,y) and h[5:7]==(start,stop) and h[-1]==name)):
            return
        chosen=only(guard_variant(b,ref,i))
        if not chosen:
            return
        test,cue=chosen
        premises.extend([q,store,view,test])
    if not name:
        return
    for t,via in matching_loans(b,a,i):
        if convert(b,a,i,[t],name,name,[],"projected reference used for this raw argument",[*premises,*via],cue=cue):
            return


def copied_result(b,c):
    """Read a copied raw pointer at its unique position and a typed
    result on normal return. No fact about the result's pointee."""
    q=c.result
    r=b.events[q]
    target=r["place"]
    d=target["local"]
    raw=b.v[d]["ty"]
    if (not raw.startswith(("*const ","*mut ")) or target["projection"] or not b.scratch(d)
            or not c.written or c.written[-1]!="call" or c.written_position(1)!=(1,1)
            or c.written[2]!=c.written[3] or c.site["macros"] or c.block.get("call_source")!="Normal"
            or c.target() not in c.names() or not r["successor"] or raw!=erased(r["type"])
            or only(x for x in b.defs[d] if b.events[x]["place"]==target)!=q):
        return
    j=c.args.get(1)
    arg=c.argument(0)
    if j is None or not arg or list(arg[:2])!=c.block["arguments"][0]["span"]:
        return
    m=b.events[j]
    slot=m["place"]
    l=slot["local"]
    if (m["k"]!="Move" or m["op"]!="Call" or m["ordinal"]!=1 or not m["copy_type"]
            or slot["projection"] or not b.scratch(l) or len(m["move_out"])!=1
            or only(b.users[l])!=j or b.v[l]["ty"]!=raw or erased(m["type"])!=raw):
        return
    i=b.definition(j)
    if i is None or only(b.defs[l])!=i:
        return
    x=b.events[i]
    bb,pos=r["at"]
    if (x["k"]!="Assignment" or x["op"]!="Use" or x["at"]!=[bb,pos-1]
            or x["place"]!=slot or m["type"]!=x["type"] or b.site(i)["macros"]
            or b.site(i)["span"]!=list(arg[:2])):
        return
    k=only(b.peers(x["at"],"Copy"))
    if k is None:
        return
    copy=b.events[k]; source=copy["place"]
    local=source["local"]
    name=b.root(local)
    who=label(b,c)
    if (copy["op"]!="Use" or copy["ordinal"]!=0 or not copy["copy_type"] or not who or not name
            or source["projection"] or b.v[local]["ty"]!=raw or erased(copy["type"])!=raw
            or not resolved_use(b,local,list(arg[:2]),True) or b.source(i,"span")!=name):
        return
    ty=raw.removesuffix("std::string::String")+"String" if raw.endswith(" std::string::String") else raw
    for t,view in anchors(b,local,("dot","call"),(0,)):
        if view!=name or not all(on_site(b,n,t.m) for n in (i,k,j,q)):
            continue
        prior=quote(f"Copy from {name} to {c.function}.")
        hit=t.match([prior,quote(f"Here {who} takes a {ty} as argument 1 and returns a {ty}.")],
                    [prior,quote(f"{who} takes {ty} as argument 1 and returns {ty}.")],context=qualifier(b,i))
        if hit:
            b.record([q],[hit],"copied raw argument and typed pointer result",via=[k,i,j],related=[local])
            return


def additional(b):
    for j in b.kind["Move"]:
        e=b.events[j]
        if e["op"]!="Call" or not e["type"].startswith(("*const ","*mut ")) or not e["ordinal"]:
            continue
        c=call(b,j)
        if not c or c.args.get(e["ordinal"])!=j:
            continue
        if len(c.args)==1 and b.events[c.result]["type"].startswith(("*mut ","*const ")):
            copied_result(b,c)
        a=route(b,c,e["ordinal"])
        if not a:
            continue
        if len(a.defs)>1:
            if a.comparison:alternatives(b,a)
            continue
        i,=a.defs
        l=reference(b,a,i)
        if l is None:
            projected(b,a,i)
        elif b.scratch(l):
            reference_origin(b,a,i,l)
            if a.comparison and a.text!=c.target() and not b.reasons[i]:
                alternatives(b,a)
        elif a.comparison:
            if a.slot==1:together(b,a,i,l)
            held_address(b,a,i,l)
