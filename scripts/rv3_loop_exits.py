"""Independently verify a possible move *after* a loop.

An unconditional read on the neighbouring row can compile. The return on
that row might be skipped, or a for body can assign before the break.
Find both alternatives in the actual compiler graph, resolve the jump
destination in HIR, and try a read on each side of the distinction.
No sidecar witnesses or claim identifiers are inputs.
"""
from collections import defaultdict

NOTICE = "After the loop, Rust treats "


def one(seq):
    vals = list(seq)
    if len(vals) == 1:
        return vals[0]


def claimed(words):
    return any(w.startswith(NOTICE) or w.endswith(("No read then.", "You can’t read it then.")) for w in words)


def caption(name):
    first = f"{NOTICE}{name} as possibly moved."
    return [first + " You can’t read it then.", first + " No read then."]


def local_id(r, hir, source, local, name):
    if not isinstance(local, int) or not 0 < local < len(r["vars"]):
        return
    var = r["vars"][local]
    bind = one(v for v in var.get("names", ()) if v["name"] == name
               and v["place"] == {"local": local, "projection": []})
    if not bind or var.get("copy_type"):
        return
    loc = bind["source"]
    a, z = loc["span"]
    definition = one((x,y) for x,y,_,_,own,_,sym in hir["definition"]
                     if a <= x < y <= z and int(own)==r["body"] and sym==name
                     and source[x:y]==name.encode())
    if loc["callsite"] == [a,z] and not loc["macros"] and not loc["lowering"]:
        return definition


def propagate(body, local):
    """Before each reachable site, track the originating move or intact
    storage. An uninitialized declaration cannot introduce a live path.
    """
    events = defaultdict(list)
    for e in body["events"]:
        if e["place"]["local"] == local and not e["place"]["projection"]:
            events[tuple(e["at"])].append(e)
    fresh = None if body["vars"][local].get("arg") else "absent"
    pending = [((0, 0), fresh)]
    states = defaultdict(set)
    exits = defaultdict(set)
    edges = defaultdict(set)
    while pending:
        point, value = pending.pop()
        if value in states[point]:
            continue
        states[point].add(value)
        i, j = point
        block = body["blocks"][i]
        for event in sorted(events[point], key=lambda e: e["k"] != "Move"):
            k = event["k"]
            if k == "Move" and event.get("move_out") and not event.get("copy_type"):
                value = point
            elif k in ("Assignment", "CallResult"):
                value = None
            elif k in ("ScopeEnd", "DropSite"):
                value = "absent"
        exits[point].add(value)
        if j == block["end"][1]:
            targets = {tuple(n) for n in block["targets"] if n[0] not in block.get("invalid", ())
                       and body["blocks"][n[0]]["real"] and not body["blocks"][n[0]]["cleanup"]}
        else:
            targets = {(i, j + 1)}
        edges[point] = targets
        pending.extend((n, value) for n in targets)
    return states, exits, edges, events


def bypass_read(d, m, binding, work, sysroot, driver):
    """A loop-exit lane can run past a write inside the body. Identify
    the actual false edge independently, check its uninterrupted path
    to the break join, and ask rustc before and after the loop.
    """
    from rv3_outcome_claims import edited_read
    import os
    b, name = binding, binding.name
    if (m.role != "branch_line" or m.column != name or not m.lane.endswith(".1")
            or m.words != [f"{name} may have been moved out on an earlier path, so you can’t read it here.",
                           f"{name} may have moved. No read here."]):
        return
    raw = d.bodies[b.body]
    if local_id(raw, d.hir, d.source, b.local, name) != (b.start, b.stop):
        return
    loop = one((a, z, lo, hi, key) for a,z,lo,hi,owner,key,*_ in d.hir["cycle"]
               if owner == b.body and m.lane.split("/")[-1] == f"{key}.1"
               and lo < m.line < m.end == hi and (a,z,lo,hi) in d.hir["loop"]
               and (a,z,lo,hi) in d.hir["stmt"])
    if not loop:
        return
    a,z,lo,hi,key = loop
    test = one((l,h) for start,end,x,y,owner,_,index,p,q,_,_,l,h,*rest in d.hir["leg"]
               if (start,end,x,y,owner,index,p,q,rest[-1]) == (a,z,lo,hi,b.body,1,a,z,"else")
               and a < l < h < z)
    jump = one((l,h) for l,h,line,last,owner,_,dest,kind in d.hir["jump"]
               if (owner,dest,kind) == (b.body,key,"break")
               and a < l < h < z and m.line <= line <= last < m.end)
    if not test or not jump or not any((l,h,owner)==(*test,b.body) for l,h,_,_,owner,*_ in d.hir["use"]):
        return
    states, exits, edges, _ = propagate(raw, b.local)
    split = one(block for block in raw["blocks"] if block.get("real") and not block["cleanup"]
                and block.get("switch") and raw["sites"]["bb{}[{}]".format(*block["end"])]["span"] == list(test))
    if not split or len(split["switch"])!=1 or split["switch"][0][0]!="0":
        return
    at = tuple(split["end"])
    nonbody = split["switch"][0][1]
    values = states[at]
    if (len(values)!=2 or None not in values or "absent" in values
            or edges[at]!={(nonbody,0),(split["otherwise"],0)}):
        return
    end = tuple(raw["blocks"][nonbody]["end"])
    if not all(states[nonbody,j]==exits[nonbody,j]==values
               for j in range(end[1]+1)):
        return
    join = one(edges[end])
    if not join or states[join]!=values:
        return
    other = one(q for q,targets in edges.items() if q!=end and join in targets)
    if not other or exits[other]!={None}:
        return
    # It is the skipped arm that performed a write. Walk both ways
    # into the join, rejecting a backedge or another exit.
    open_blocks = {split["otherwise"]}
    seen = set()
    while open_blocks:
        i = open_blocks.pop()
        if i in seen:
            continue
        seen.add(i)
        stop = tuple(raw["blocks"][i]["end"])
        if not edges[stop] or i in (at[0],nonbody):
            return
        open_blocks.update(t for t,j in edges[stop] if (t,j)!=join)
    if other[0] not in seen:
        return
    cmd = ["rustc","--edition","2024","--crate-name","rv","--crate-type","lib",
           "-Awarnings","--emit=metadata","--error-format=json","-o",
           str(work/f"bypass{os.getpid()}.rmeta"),"-"]
    probe = edited_read(work, sysroot, cmd, driver, d.source)
    if probe(*test,name,b.start)!="E0382" or probe(z,z,name,b.start)!="E0382":
        return
    return dict(split=at, bypass=nonbody, join=join, also=other, subject=b.local)


def derive(r, hir, raw, local, name, row, end):
    loop = one((a, z) for a,z,lo,hi in hir["loop"] if lo < row < hi == end)
    if not loop:
        return
    a, z = loop
    jumps = [(lo, hi, first, last) for lo,hi,first,last,x,y,*_ in hir["exits"]
             if (int(x), int(y)) == loop and (lo,hi) != loop]
    jump = one(jumps)
    if not jump or not (a < jump[0] < jump[1] < z and jump[3] <= row):
        return
    if not one(v for v in hir["jump"] if tuple(v[:4]) == jump and int(v[4]) == r["body"] and v[-1] == "break"):
        return
    bind = local_id(r,hir,raw,local,name)
    if not bind or bind[1] > a:
        return
    states, out, edges, events = propagate(r, local)
    def site(q):
        return r["sites"]["bb%d[%d]" % q]
    def source(q):
        return tuple(site(q)["span"])
    def use(q):
        u,v = source(q)
        return one(x for x in hir["use"] if x[0] <= u < v <= x[1] and int(x[4]) == r["body"]
                   and (int(x[5]),int(x[6])) == bind and x[-1] == name)
    def terminal(q):
        return list(q) == r["blocks"][q[0]]["end"]
    incoming = defaultdict(set)
    for q, targets in edges.items():
        for u in targets:
            incoming[u].add(q)
    moves = [q for q in states if any(e["k"] == "Move" and e.get("move_out")
             and not e.get("copy_type") for e in events[q])]
    join = None
    if jump[3] < row:
        # The assignment is a loop expression with a return in its
        # trailing body. Use the let boundary, not the inner if's end.
        after = one(int(x[7]) for x in hir["initializer"] if tuple(x[:2]) == loop and int(x[4]) == r["body"])
        tail = one((u,v) for u,v,l,h in hir["return"] if jump[1] < u < v <= z and l == h == row)
        arg = one((u,v) for u,v,_,_ in hir["if"] if jump[0] < u < v <= jump[1])
        if not (after and tail and arg and after >= z):
            return
        ret = one(q for q in states if source(q) == tail)
        if ret is None or states[ret] != {None} or out[ret] != {None}:
            return
        store = one(e for e in r["events"] if tuple(e["at"]) == ret and e["k"] == "Assignment"
                    and e["place"] == {"local":0, "projection":[]} and e.get("unit"))
        if not store:
            return
        move = one(q for q in moves if arg[0] <= source(q)[0] < source(q)[1] <= arg[1])
        if move is None or not use(move):
            return
        arms = {q for q in states if terminal(q) and source(q) == arg}
        if len(arms) != 2 or any(len(edges[q]) != 1 for q in arms):
            return
        join = one(set.union(*(edges[q] for q in arms)))
        if (not join or incoming[join] != arms or
                {frozenset(out[q]) for q in arms} != {frozenset([move]),frozenset([None])}):
            return
        before = tail[0]
        kind = "break operand"
        detail = dict(legs=sorted(arms), skipped=ret)
    else:
        # A desugared for has one implicit break at the loop's own
        # span. The explicit one follows a whole-place assignment.
        empty = one(v for v in hir["exits"] if tuple(v[:2]) == loop and (int(v[4]),int(v[5])) == loop)
        after = one(v[1] for v in hir["stmt"] if tuple(v[:2]) == loop)
        taken = one(q for q in states if terminal(q) and source(q) == jump[:2])
        if (not empty or not after or not taken or out[taken] != {None}):
            return
        join = one(edges[taken])
        if not join:
            return
        zero = one(incoming[join] - {taken})
        if (not zero or not terminal(zero) or tuple(site(zero)["callsite"]) != loop or
                "Desugaring(ForLoop)" not in site(zero)["lowering"]):
            return
        move = one(q for q in moves if q in out[zero] and source(q)[1] < a)
        if not move or not use(move):
            return
        write = one(q for q in states if a < source(q)[0] < source(q)[1] < jump[0]
                    and any(e["k"] == "Assignment" for e in events[q]))
        if not write or not use(write):
            return
        def runs(start, stop):
            path = []
            while start != stop:
                if start is None or start in path:
                    return []
                path.append(start)
                start = one(edges[start])
            return path
        def check(q):
            if not terminal(q) or not r["blocks"][q[0]].get("switch") or len(edges[q]) != 2:
                return False
            if "Desugaring(ForLoop)" not in site(q)["lowering"]:
                return False
            x,y = edges[q]
            return ((runs(x, zero) and write in runs(y, taken))
                    or (runs(y, zero) and write in runs(x, taken)))
        switch = one(q for q in states if check(q))
        if not switch:
            return
        before = jump[0]
        kind = "exhaustion"
        detail = dict(switch=switch,empty=zero,write=write,filled=taken)
    if join[1] or states[join] != {move,None}:
        return
    return dict(kind=kind,loop=loop,definition=bind[0],move=move,before=before,
                after=after,join=join,**detail)


def substantiated(proof, name, probe):
    if not proof:
        return False
    a,z = proof["before"],proof["after"]
    return (probe(a,a,name,proof["definition"]) == "ok"
            and probe(z,z,name,proof["definition"]) == "E0382")


def prove(d,m):
    b=m.binding
    if not b or m.role!="line" or m.lane or b.name!=m.column or not m.line:
        return
    r=d.bodies[b.body]
    proof=derive(r,d.hir,d.source,b.local,b.name,m.line,m.end)
    if proof and proof["definition"]==b.start:
        return proof


def locate(body, hir, raw, n, fact, nodes, records, row, end):
    """Recover the physical column including a repeated binding name."""
    from html import unescape
    if (fact["kind"] != "Access" or n.get("data-rv-kind") != "line" or n.get("data-rv-leg")
            or n.get("data-rv-state") != "full_privilege_uninit"):
        return
    ident = n.get("data-rv-var")
    name = n.get("data-rv-label",ident)
    words = [unescape(n.get("data-tooltip-" + k, "")) for k in ("text", "brief")]
    if not name or words != caption(name) or fact["place"]["name"] != name:
        return
    place = fact["place"]["id"]
    header = one(rec for rec in records if rec["body"] == body["body"]
                 and rec["fact"]["kind"] == "Caption" and "Column" in rec["fact"]["label"]
                 and rec["id"] in nodes and nodes[rec["id"]].get("data-rv-var") == ident)
    if (not header or header["fact"]["label"]["Column"]["place"]["id"] != place
            or place["projection"]):
        return
    return derive(body,hir,raw,place["local"],name,row,end)


def inspect(d, work, sysroot, driver):
    """A return or a break can be the last row beside the stroke. A
    true caption must say when the possible move restricts the read.
    Check the location even when both captions have lost their cue.
    """
    import os
    import rv3_bypasses
    from rv3_outcome_claims import edited_read
    compiler = ["rustc","--edition","2024","--crate-name","rv","--crate-type","lib",
                "-Awarnings","--emit=metadata","--error-format=json","-o",
                str(work/f"resolution{os.getpid()}.rmeta"),"-"]
    probe = None
    d.loop_results = set()
    d.bypass_results = set()
    strokes = {m.id: n for m, n in d.strokes}
    ends = {z for _,_,_,z in d.hir["loop"]}
    for m in d.marks:
        if rv3_bypasses.claimed(m.words):
            if probe is None:
                probe = edited_read(work, sysroot, compiler, driver, d.source)
            if m.id in strokes and rv3_bypasses.observe(d, m, strokes[m.id], probe):
                d.stats["resolved assignment jumps"] += 1
                d.bypass_results.add(m.id)
            else:
                d.flag(m, "assignment jump", "unproven assignment or join on this column")
            continue
        proof = prove(d,m) if m.end in ends else None
        if not proof:
            if claimed(m.words):
                d.flag(m, "loop postcondition", "no resolved loop result on this column")
            continue
        if probe is None:
            probe = edited_read(work,sysroot,compiler,driver,d.source)
        if m.words != caption(m.column) or not substantiated(proof,m.column,probe):
            d.flag(m, "loop postcondition", proof)
        else:
            d.stats["resolved loop " + proof["kind"]] += 1
            d.loop_results.add(m.id)
