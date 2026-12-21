"""One overwritten field via a call and a copy of a fn pointer, or via ?.

Use the exact old projection in the retained graph, the assignment,
the producer of both sides, and the *same* drawn participant. Neither the
pointer's target function nor a borrow of the producer's input is inferred.
"""
from rv3_borrows import erased
from rv3_contact import column, on_site
from rv3_destruction import verify_retained
from rv3_link_o_returned_writes import label, lhs, node, normal, retained, supplied, temporary
from rv3_link_try import alternatives, operator, read_into
from rv3_observe import READS, only, quote
from rv3_overwrites import same_place
from rv3_paths import check_path, written_row
from rv3_writes import written

STRING = "std::string::String"
POINTER = "fn() -> " + STRING
SUCCESS = "When ? succeeds, "
EXIT = "When ? takes the early exit, "


def copy_dot(b, t, read, use):
    m, d = t.m, b.d
    source = b.events[read]["place"]
    binding = d.chosen.get(m.handle)
    if (not binding or binding != m.binding or binding.body != b.body or m.role != "dot"
            or source != dict(local=binding.local, projection=[]) or m.lane
            or not on_site(b, read, m) or m.symbols != (binding.name, "")
            or m.endpoints != (m.handle, None) or m.column != binding.name
            or column(b, binding.local, m) != binding.name or m.handle not in d.axes
            or m.line not in d.baselines or m.id != f"{binding.name}@L{m.line}:dot:duplicate"
            or not {use[:2], (binding.start, binding.stop)} <= d.tokens.get(m.handle, set())
            or (binding.start, binding.stop) != use[5:7] or use[-1] != binding.name):
        return
    valid = only(u for u in b.v[binding.local]["names"] if u["place"] == source)
    if (not valid or valid["name"] != binding.name or valid["source"]["macros"]
            or valid["source"]["span"] != [binding.start, binding.stop]):
        return
    n = node(d, m)
    if (n is not None and n.get("data-rv-event") == "duplicate" and n.tag.rsplit("}", 1)[-1] == "circle"
            and n.get("data-hash") == m.handle and n.get("data-rv-var") == binding.name
            and float(n.get("cx", -1)) == d.axes[m.handle]
            and float(n.get("cy", -1)) == d.baselines[m.line]-5):
        return binding.name


def copied(b, i, op, rhs, ptr, fields):
    via = supplied(b, ptr, i)
    e = b.events[rhs]
    block = b.blocks[e["at"][0]]
    src = only(b.peers(e["at"], READS))
    if (not via or not lhs(b, b.events[i], fields, op[6:8], via.written[:2])
            or not normal(b, rhs, e["successor"]) or e["successor"][0] != b.events[ptr]["at"][0]
            or block.get("call_source") != "Normal" or block["arguments"] or e["arity"] != 0
            or e["callee"] or e["callable"] or src is None):
        return
    use = b.events[src]
    tmp = b.definition(src)
    if (tmp is None or use["k"] != "Move" or use["op"] != "Call" or len(use["move_out"]) != 1
            or not use["copy_type"] or use["ordinal"] or use["place"]["projection"]
            or use["type"] != POINTER or b.v[use["place"]["local"]]["ty"] != POINTER
            or not b.scratch(use["place"]["local"]) or b.site(src) != b.site(rhs)
            or b.events[tmp]["at"] != [e["at"][0], e["at"][1]-1]):
        return
    rd = only(b.peers(b.events[tmp]["at"], READS))
    call = only(r for r in b.d.hir["application"] if r[4] == b.owner and r[:2] == op[10:12])
    if (rd is None or not read_into(b, tmp, rd) or not call or call[-2:] != (0, "call")
            or call[2:4] != op[2:4] or call[6:8] != tuple(b.site(rd)["span"])
            or b.site(tmp) != b.site(rd) or b.site(rd)["macros"]
            or b.events[tmp]["type"] != POINTER or b.events[rd]["k"] != "Copy"
            or b.events[rd]["type"] != POINTER or not b.v[b.events[rd]["place"]["local"]]["user"]
            or b.v[b.events[rd]["place"]["local"]]["ty"] != POINTER):
        return
    binding = only(r for r in b.d.hir["use"] if r[4] == b.owner and r[:2] == call[6:8])
    if binding and b.d.source[slice(*call[:2])] == (binding[-1]+"()").encode():
        return via.target(), binding[-1], (rhs, ptr), (rd, tmp, src), (rd, binding)


def success(b, i, op, rhs, ptr, fields):
    """Pay for the old field and final store only. The RHS call precedes the split."""
    step = only(b.peers(b.events[ptr]["at"], READS))
    if step is None or not read_into(b, ptr, step) or b.events[step]["k"] != "Move":
        return
    temp = b.events[step]["place"]
    start = only(b.defs[temp["local"]])
    if (start is None or temp["projection"] or not b.reaches(start, step)
            or b.events[start]["place"] != temp or b.site(start) != b.site(ptr)
            or b.site(step) != b.site(ptr) or b.site(ptr)["macros"]):
        return
    n = only(b.peers(b.events[start]["at"], READS))
    if n is None:
        return
    j = only(b.defs[b.events[n]["place"]["local"]])
    if j is None or b.events[j]["k"] != "CallResult" or not (flow := operator(b, j)):
        return
    c, arg, via = flow
    path = alternatives(b, c)
    if (not path or path[0] != (start, n) or c.site["span"] != b.site(ptr)["span"]
            or not normal(b, j, b.events[j]["successor"]) or b.events[n]["k"] != "Move"
            or not lhs(b, b.events[i], fields, op[6:8], tuple(c.site["span"]))):
        return
    # Bind both switch alternatives to this exact written question,
    # including the source ranges of the synthetic arms.
    a, z = c.site["span"]
    legs = [r for r in b.d.hir["lowered"] if r[4] == b.owner and r[7:9] == (a, z)
            and r[-2] == "question" and r[2:4] == op[2:4]]
    if (len(legs) != 2 or legs[0][5] != legs[1][5]
            or {(r[6], r[-1], r[:2], r[11:13]) for r in legs}
            != {(0, "Break", (z-1, z), (z-1, z)), (1, "Continue", (a, z), (a, z))}):
        return
    producer = supplied(b, via, j)
    value = supplied(b, rhs, via)
    ty = erased(b.events[ptr]["type"])
    outer = erased(b.events[via]["type"])
    if (not producer or not value or value.written[:2] != op[10:12]
            or value.target() not in ("String::new", "String::from")
            or producer.written[:2] != (c.site["span"][0], c.site["span"][1]-1)
            or b.d.source[c.site["span"][1]-1:c.site["span"][1]] != b"?"
            or not ty.startswith("&mut ") or ty != erased(b.events[n]["type"])
            or outer not in (f"std::option::Option<{ty}>", f"std::result::Result<{ty}, ()>")):
        return
    old = b.events[rhs]["place"]
    unused = only(r for r in b.kind["DropSite"] if b.events[r]["place"] == old
                  and b.events[r]["drop_live"] and b.rows[r]["lane"] == "normal")
    if unused is None or not b.reaches(rhs, unused):
        return
    end = only(b.peers(b.events[unused]["at"], "RuntimeDrop", old))
    graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
    if (end is None or verify_retained(b, b.events[unused], b.events[end], graph) != old
            or b.events[end]["type"] != STRING or b.events[end]["fields"]
            or b.events[end]["guard"] is not None or b.events[end]["variant_gate"] is not None):
        return
    return producer.target(), value.target(), (), (rhs, via, arg, j, n, start, step, ptr), (value, unused, end)


def proof(b, i):
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    if (len(p["projection"]) != 2 or p["projection"][0] != "deref" or not e["replace"]
            or not e["glue"] or e["glue_paths"] != [p] or e["tracked"] or e["drop_live"]
            or e["drop_origins"] or e["initialized"] or e["absent"] or e["arrivals"]
            or not b.scratch(l) or not b.v[l]["ref"] or b.v[l]["immutable_ref"]
            or not b.v[l]["ty"].startswith("&mut ") or not normal(b, i, e.get("normal"))):
        return
    a = same_place(b, i)
    if a is None or not (group := retained(b, i, a)):
        return
    n, ref, move = group
    op = written(b, a)
    site = b.site(i)
    fields = b.events[a]["fields"]
    rhs = b.definition(move)
    ptr = only(j for j in b.defs[l] if not b.events[j]["place"]["projection"])
    if (not op or op[-1] != "assign" or op[2] != op[3] or op[2] != written_row(b, i)
            or site != b.site(a) or site["macros"] or site["span"] != site["callsite"]
            or list(op[6:8]) != site["span"] or not label(fields) or len(fields) != 1
            or ptr is None or not b.reaches(ptr, i) or rhs is None
            or b.events[rhs]["k"] != "CallResult" or b.site(rhs)["macros"]
            or b.site(rhs)["span"] != list(op[10:12]) or b.site(rhs)["span"] != b.site(rhs)["callsite"]
            or b.events[rhs]["place"] != b.events[move]["place"] or not b.events[rhs]["repr"]["glue"]
            or not b.scratch(b.events[rhs]["place"]["local"])
            or not erased(b.events[move]["type"]) == erased(b.events[rhs]["type"]) == STRING
            or any(q[4] == b.owner and q[2] == op[2] and q[-1] == "assign" and q != op
                   for q in b.d.hir["operation"])):
        return
    trial = copied if b.events[ptr]["k"] == "CallResult" else success
    chain = trial(b, i, op, rhs, ptr, fields)
    if not chain:
        return
    name, target, inputs, via, anchor = chain
    drops, writes = (i, n), (*inputs, a, ref, move)
    slot = label(fields)

    def cite(t):
        m = t.m
        if not on_site(b, i, m) or any(len(seq) != 2 for seq in t.words):
            return
        headmark = only(u.m for u in b.target if u.m.role == "header" and u.m.handle == m.handle)
        if (not headmark or not headmark.hit or headmark.column != m.column
                or headmark.symbols != m.symbols or headmark.endpoints != (m.handle, None)
                or not m.binding or headmark.binding != m.binding):
            return
        if inputs:
            rd, binding = anchor
            if copy_dot(b, t, rd, binding) != target:
                return
            route = f"through {name}’s returned reference"
            head = (f"This copies the value in {target}.", f"Copy from {target}.")
            path, prefix, start = "", "", "Old"
        else:
            value, unused, end = anchor
            if (not temporary(b, i, value, t)
                    or not all(check_path(b, j, m, EXIT) for j in (unused, end))):
                return
            route = f"through the reference in {name}’s result"
            head = ("Rust drops this temporary here.", "this temporary dropped.")
            path, prefix, start = SUCCESS, EXIT, "old"
        full = f"Rust drops the old String in {slot} reached {route}, then moves {target}’s result there."
        brief = f"{start} String dropped in {slot} {route}, then {target}’s result moved there."
        if (not all(check_path(b, j, m, path) for j in drops + writes)
                or any(seq != [(prefix, first), (path, text)] or m.words[style] != prefix+first+" "+path+text
                       for style, (seq, first, text) in enumerate(zip(t.words, head, (full, brief), strict=True)))):
            return
        return t.match(quote(full), quote(brief))

    hit = only(h for t in b.lines[op[2]] if (h := cite(t)))
    if hit:
        return drops, writes, via, [hit]


def run(b):
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (record := proof(b, i)):
            continue
        drops, writes, via, hits = record
        if not any(b.reasons[n] or b.rows[n]["rule"] for n in drops):
            b.record(drops, hits, "old field through an indirect return", via=writes + via)
