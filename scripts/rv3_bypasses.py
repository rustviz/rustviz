"""Verify both statements on a jump past the else of an if let.

Start with the rendered interval, recover an assignment to the displayed
declaration from HIR and MIR, and test a resolved read before the jump
and at the join. The imaginary predecessor must be visible to borrow
checking and unreachable via the ordinary successors.
"""
from rv3_loop_exits import local_id, one


def claimed(words):
    return any("At the join, Rust treats " in w or "At the join, no read of " in w for w in words)


def caption(name):
    return [f"On this path, {name} holds a String. At the join, Rust treats {name} as possibly unassigned. You can’t read it then.",
            f"{name} holds a String on this path. At the join, no read of {name}."]


def derive(body, hir, raw, local, name, line, end):
    ident = local_id(body, hir, raw, local, name)
    if not ident or body["vars"][local]["ty"] != "std::string::String":
        return
    owner = body["body"]

    def inside(kind):
        for row in hir[kind]:
            if int(row[4]) == owner:
                # The attachment and observation readers parse HIR
                # positions differently. Normalize just these columns.
                yield tuple(int(x) for x in row[:-1]) + (row[-1],)

    yes = one(t for t in inside("leg") if t[-1] == "if" and t[6] == 0 and t[3] == line
              and t[10] == end and ident[1] < t[7] and line < end)
    if not yes:
        return
    no = one(t for t in inside("leg") if t[-1] == "else" and t[6] == 1
             and t[4:6] == yes[4:6] and t[7:-1] == yes[7:-1])
    test = one(t for t in hir["test"] if int(t[4]) == owner and tuple(t[:4]) == yes[11:15])
    write = one(t for t in inside("operation") if t[-1] == "assign" and yes[0] < t[0] < t[1] < yes[1])
    if not no or not test or not write or no[1] != yes[8]:
        return
    pat = tuple(map(int, test[6:8]))
    lhs = one(t for t in inside("use") if t[:4] == write[6:10] and t[5:7] == ident and t[-1] == name)
    rhs = one(t for t in inside("use") if t[:4] == write[10:14] and t[5:7] == pat)
    if not lhs or not rhs:
        return
    blocks = body["blocks"]

    def span(at):
        site = body["sites"]["bb%d[%d]" % tuple(at)]
        if not site["macros"] and site["callsite"] == site["span"]:
            return tuple(site["span"])

    def exits(real):
        return one(b for b in blocks if b["real"] == real and not b["cleanup"]
                   and len(b["targets"]) == 1 and b["targets"] == b["checked_targets"]
                   and span(b["end"]) == yes[7:9])

    split = one(b for b in blocks if b["real"] and not b["cleanup"]
                and len(b["targets"]) == 1 and len(b["checked_targets"]) == 2
                and span(b["end"]) == pat)
    jump, other = exits(True), exits(False)
    if not split or not jump or not other or jump["targets"] != other["targets"]:
        return
    missing = one(p for p in split["checked_targets"] if p not in split["targets"])
    join, = jump["targets"]
    if (not missing or split["targets"][0] not in split["checked_targets"]
            or not blocks[join[0]]["real"] or blocks[join[0]]["cleanup"]):
        return
    stores = [e for e in body["events"] if e["k"] == "Assignment"
              and e["place"] == dict(local=local, projection=[]) and not blocks[e["at"][0]]["cleanup"]]
    store = one(e for e in stores if e["op"] == "Use" and span(e["at"]) == lhs[:2])
    if not store or len(stores) != 1:
        return

    def reaches(start, stop, real, via):
        pending = [(start[0], False)]
        seen = set()
        found = False
        while pending:
            i, wrote = pending.pop()
            if (i, wrote) in seen:
                continue
            seen.add((i, wrote))
            b = blocks[i]
            if b["real"] != real or i == join[0]:
                return False
            wrote |= i == store["at"][0]
            if b == stop:
                if wrote != via:
                    return False
                found = True
                continue
            pending.extend((j, wrote) for j, _ in b["targets"] if not blocks[j]["cleanup"])
        return found

    if (not reaches(split["targets"][0], jump, True, True)
            or not reaches(missing, other, False, False)):
        return
    return dict(definition=ident[0], before=yes[1] - 1, after=yes[8],
                cuts=[split["end"], missing, store["at"], jump["end"], other["end"], join])


def verified(proof, name, probe):
    if not proof:
        return False
    a, z = proof["before"], proof["after"]
    return (probe(a, a, name, proof["definition"]) == "ok"
            and probe(z, z, name, proof["definition"]) == "E0381")


def stroke(n):
    return (n.get("data-rv-kind") == "line" and not n.get("data-rv-leg")
            and n.get("data-rv-jump") == "true" and n.get("data-rv-rule") == "jump"
            and n.get("data-rv-state") == "full_privilege" and not n.get("data-rv-to"))


def observe(d, m, n, probe):
    key = m.binding
    if (not key or key.name != m.column or m.role != "line" or m.lane
            or not stroke(n) or d.columns.get(m.handle) != m.column
            or m.endpoints != (m.handle, None) or m.words != caption(key.name)):
        return
    proof = derive(d.bodies[key.body], d.hir, d.source, key.local, key.name, m.line, m.end)
    return bool(proof and proof["definition"] == key.start and verified(proof, key.name, probe))


def locate(body, hir, raw, n, record, nodes, records, row, end, probe):
    from html import unescape
    fact = record["fact"]
    if (not stroke(n) or fact.get("kind") != "Access" or fact.get("access") != "Unavailable"):
        return
    ident = n.get("data-rv-var")
    name = n.get("data-rv-label", ident)
    words = [unescape(n.get("data-tooltip-" + k, "")) for k in ("text", "brief")]
    if not name or fact["place"]["name"] != name or words != caption(name):
        return
    place = fact["place"]["id"]
    header = one(rec for rec in records if rec["body"] == body["body"]
                 and rec["fact"]["kind"] == "Caption" and "Column" in rec["fact"]["label"]
                 and rec["id"] in nodes and nodes[rec["id"]].get("data-rv-var") == ident)
    if (not header or header["fact"]["label"]["Column"]["place"]["id"] != place
            or place["projection"]):
        return
    proof = derive(body, hir, raw, place["local"], name, row, end)
    return bool(proof and record.get("bypass_assignment") == ["bb%d[%d]" % tuple(p) for p in proof["cuts"]]
                and verified(proof, name, probe))


def residual_read(d, m, b, work, sysroot, driver):
    """A replacement with ? can make the local readable after the
    statement, while its separate residual arm still has no value."""
    import os
    from rv3_loop_exits import propagate
    from rv3_outcome_claims import edited_read
    name = b.name
    if (m.role != "branch_line" or not m.lane or m.line != m.end or name != m.column
            or m.words != [f"{name} may have been moved out on an earlier path, so you can’t read it here.",
                           f"{name} may have moved. No read here."]):
        return
    raw = d.bodies[b.body]
    if local_id(raw, d.hir, d.source, b.local, name) != (b.start, b.stop):
        return
    question = one((a,z) for _,_,lo,hi,owner,key,index,a,z,first,last,*rest in d.hir["lowered"]
                   if rest[-2:]==["question","Break"] and lo==hi==first==last==m.line
                   and owner==b.body and m.lane.split("/")[-1]==f"{key}.{index}")
    if not question:
        return
    dest = one((x,y) for _,_,lo,hi,owner,_,x,y,_,_,a,z,_,_,kind in d.hir["operation"]
               if (a,z)==question and kind=="assign" and owner==b.body and lo==hi==m.line)
    if not dest or d.source[slice(*dest)]!=name.encode():
        return
    stmt = one((x,y) for x,y,lo,hi in d.hir["stmt"]
               if x==dest[0] and y>=question[1] and lo==hi==m.line)
    if not stmt:
        return
    states, exits, edges, events = propagate(raw, b.local)
    def at(p):
        return raw["sites"]["bb{}[{}]".format(*p)]["span"]
    call = one(tuple(v["end"]) for v in raw["blocks"] if v.get("lang")=="FromResidual"
               and not v["cleanup"] and v["real"] and at(v["end"])==list(question))
    store = one(q for q,ev in events.items() if q in states and at(q)==list(dest)
                and any(e["k"]=="Assignment" for e in ev))
    if not call or not store or exits[store]!={None}:
        return
    values = states[call]
    if (len(values)!=2 or None not in values or "absent" in values
            or not all(states[call[0],j]==exits[call[0],j]==values for j in range(call[1]+1))):
        return
    todo, seen = [call], set()
    while todo:
        p=todo.pop()
        if p in seen:
            continue
        seen.add(p)
        if p==store or any(e["k"] in ("Assignment","CallResult") for e in events[p]):
            return
        todo.extend(edges[p])
    cmd = ["rustc","--edition","2024","--crate-name","rv","--crate-type","lib",
           "-Awarnings","--emit=metadata","--error-format=json","-o",
           str(work/f"residual{os.getpid()}.rmeta"),"-"]
    probe = edited_read(work, sysroot, cmd, driver, d.source)
    if probe(stmt[0],stmt[0],name,b.start)!="E0382" or probe(stmt[1],stmt[1],name,b.start)!="ok":
        return
    return dict(subject=b.local, assignment=store, return_site=call, term=question)
