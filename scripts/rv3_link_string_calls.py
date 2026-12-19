"""String receivers on a selected branch or through a Box.

Check the entire call interval and the reference installed in argument
one. A single irrefutable match arm needs no condition. For a condition
ending in a block, follow the actual Boolean passed to each switch.
Both the source dot and the call marker must show the same account.
"""
from rv3_arguments import sole
from rv3_borrows import mut_required
from rv3_calls import call
from rv3_contact import access_name, column, on_site, resolved_use
from rv3_link_branch_products import record
from rv3_link_issuance import subject
from rv3_link_nested import ordinary
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_phases import phases, same_row, uninterrupted
from rv3_link_updates import dot
from rv3_observe import READS, only, quote
from rv3_paths import check_path, direct_outcome, outcomes
from rv3_receipts import inputs
from rv3_transfers import noncopy, using


STRING = "std::string::String"


def tested(b, case):
    if case[:2] != ("bool", True):
        return
    k, to = case[2:4]
    block = b.blocks[k]
    if direct_outcome(b, k, to) != case or block.get("invalid") or len(block["targets"]) != 2:
        return
    p = block["tested"]
    stage = only(b.defs[p["local"]])
    if stage is None or p["projection"] or not b.scratch(p["local"]):
        return
    read, branch = using(b, stage), sole(b, stage)
    if read is None or branch is None:
        return
    arg, sw = b.events[read], b.events[branch]
    local = arg["place"]["local"]
    use, span = b.site(read), b.site(branch)
    name = b.root(local)
    if (not name or arg["place"]["projection"] or arg["fields"] or not arg["copy_type"]
            or arg["k"] != "Copy" or arg["type"] != "bool" or b.v[local]["ty"] != "bool"
            or b.events[stage]["type"] != "bool" or b.events[stage]["place"] != p
            or sw["place"] != p or sw["type"] != "bool" or sw["at"] != block["end"]
            or sw["op"] != "SwitchInt" or b.definition(branch) != stage
            or b.site(stage) != use or use["macros"] or span["macros"]
            or use["span"] != use["callsite"] or span["span"] != span["callsite"]
            or b.source(read) != name or not resolved_use(b, local, use["span"], True)):
        return
    a, z = span["span"]
    x, y = use["span"]
    if ((a, z) != (x, y) and not (a < x < y < z and b.d.source[a:x].startswith(b"{")
                                 and b.d.source[y:z].strip() == b"}")):
        return
    return a, z, name, [read, stage, branch]


def branch(b, ph, m):
    c = ph.invoke
    a, z = c.written[:2]
    arms = [leg for leg in b.d.hir["leg"] if leg[4] == b.owner and leg[0] <= a < z <= leg[1]]
    cases = outcomes(b, b.events[ph.reserve]["at"][0])
    if any(outcomes(b, b.events[n]["at"][0]) != cases for n in ph.cuts()):
        return
    if not arms:
        if not cases and not m.lane and all(check_path(b, n, m, "") for n in ph.cuts()):
            return "", [], "straight"
        return
    arm = only(arms)
    if not arm or arm[6] or m.lane and m.lane != f"{arm[5]}.0":
        return
    if arm[-1] == "match":
        if (not cases and not m.lane and only(h for h in b.d.hir["leg"] if h[4:6] == arm[4:6]) == arm
                and only(h for h in b.d.hir["match"] if h == arm[7:11])
                and not any(h[4:6] == arm[4:6] for h in b.d.hir["guard"])
                and all(check_path(b, n, m, "") for n in ph.cuts())):
            return "", [], "match"
        return
    if arm[-1] != "if" or len(cases) not in (1, 2):
        return
    edges = [tested(b, case) for case in cases]
    if not all(edges):
        return
    edges.sort()
    if arm[11:13] != (edges[0][0], edges[-1][1]):
        return
    if len(edges) == 2:
        if b.d.source[edges[0][1]:edges[1][0]].strip() != b"&&":
            return
        # Both taken branches must lead to the call, in source order.
        first, second = (b.events[e[3][-1]]["at"][0] for e in edges)
        if not any(k == first and ans for _, ans, k, *_ in outcomes(b, second)):
            return
    cue = "When " + " and ".join(e[2] + " is true" for e in edges) + ", "
    return cue, [n for edge in edges for n in edge[3]], "if"


def box(b, n, m, key):
    e = b.events[n]
    p = e["place"]
    l = key.local
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and u[0] == b.site(n)["span"][0]
               and u[5:7] == (key.start, key.stop) and u[-1] == key.name)
    d = only(b.defs[l])
    if (d is None or b.events[d]["k"] != "CallResult" or not path_to(b, d, n)
            or not use or not resolved_use(b, l, list(use[:2]), True)
            or use[:2] not in b.d.tokens[m.handle] or column(b, l, m) != key.name):
        return
    c = call(b, d)
    if (not c or not ordinary(b, c) or c.result != d or c.target() != "Box::new" or set(c.args) != {1}
            or c.block["callee"] != "std::boxed::Box::<T>::new" or c.block["callee"] != b.events[d]["callee"]
            or b.events[d]["type"] != b.v[l]["ty"] or not b.events[d]["successor"]):
        return
    q = c.args[1]
    a = b.definition(q)
    if (a is None or not noncopy(b.events[q]) or sole(b, a, READS) != q or b.events[q]["fields"]
            or b.events[q]["type"] != b.events[a]["type"] or b.events[q]["repr"] != b.events[a]["repr"]
            or b.v[l]["ty"] != "std::boxed::Box<" + b.events[q]["type"] + ">"):
        return
    if p["projection"] == ["deref"] and b.events[q]["type"] == STRING:
        if not e["fields"] and list(use[:2]) == b.site(n)["span"] and b.source(n) == key.name:
            return "*" + key.name, [a, q, d]
        return
    shape = b.events[a].get("aggregate")
    field = only(e["fields"])
    if not shape or shape["kind"] != "struct" or not field or field not in shape["fields"]:
        return
    pos = shape["fields"].index(field)
    value = (inputs(b, a) or {}).get(pos)
    name = key.name + "." + field
    if (value is None or not member(b, a, value) or b.events[value]["type"] != STRING
            or not noncopy(b.events[value]) or p["projection"] != ["deref", {"field": pos}]
            or b.source(n) != name or not only(v for v in b.d.hir["field"] if v[4] == b.owner
                    and list(v[:2]) == b.site(n)["span"] and v[6:8] == use[:2] and v[-1] == field)):
        return
    return name, [value, a, q, d]


def receiver(b, ph, m, kind):
    n = ph.reserve
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    key = m.binding
    if (not key or key.local != l or key.name != b.root(l) or b.v[l]["guard_ref"] or b.v[l]["ref"]
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner and h[-1] == key.name
                        and h[:2] == (key.start, key.stop))
            or not mut_required(b, m, p) or m.symbols[0].partition("@")[0].partition(".")[0] != key.name):
        return
    parent = only(h for h, col in b.d.columns.items() if col == key.name and b.binding(m, h) == key
                  and (key.start, key.stop) in b.d.tokens.get(h, ()))
    if not parent:
        return
    if p["projection"][:1] == ["deref"]:
        if kind == "straight" and (plan := box(b, n, m, key)) and access_name(b, n, m) == plan[0]:
            return plan[0], "", plan[1]
        return
    if kind == "straight" or tuple(b.site(n)["span"]) not in b.d.tokens.get(m.handle, ()):
        return
    src = subject(b, n, m)
    if (not src or b.source(n) != src or m.column != src or len(p["projection"]) != len(e["fields"])
            or (not p["projection"] and (b.v[l]["ty"] != STRING or kind != "if"))
            or len(p["projection"]) > 1 or m.symbols[0].partition(".")[2] != ".".join(e["fields"])):
        return
    return src, f" (requires mut on {key.name})", []


def words(name, actor, why, cue):
    low = "mutable" if cue else "Mutable"
    yield [cue + f"{name} borrows {actor} mutably{why} until the call returns."], [
        cue + f"{low} borrow of {actor} for {name}{why} until return."]
    if why and cue:
        yield [cue + f"the call needs a mutable reference to {actor}{why}.",
               cue + f"{name} borrows {actor} mutably.",
               cue + f"the mutable borrow of {actor} ends when {name} returns."], [
               cue + f"the call needs mutable access to {actor}{why}.",
               cue + f"mutable borrow of {actor} for {name}.",
               cue + f"the mutable borrow of {actor} ends on return from {name}."]


def evidence(b, ph):
    n = ph.reserve
    e = b.events[n]
    l = e["place"]["local"]
    c = ph.invoke
    result = b.events[c.result]
    fn = c.function
    arity = {"push": 2, "push_str": 2, "clear": 1}.get(fn)
    if (not arity or not ph.method() or ph.end is None or not uninterrupted(b, ph)
            or c.block["callee"] != STRING + "::" + fn or result["callee"] != c.block["callee"]
            or not result["unit"] or result["arity"] != arity or c.written[-2] != arity
            or result["type"] != "()" or not result["successor"] or c.block["arguments"][0] != b.site(n)
            or len(c.block["arguments"]) != arity or b.site(ph.move) != c.site
            or b.events[ph.move]["fields"] or b.events[ph.store]["fields"]
            or b.events[ph.move]["repr"] != b.events[ph.store]["repr"]
            or b.events[ph.store]["unsize_slice"] or b.site(ph.store) != b.site(n)
            or b.site(n)["lowering"] or not path_to(b, ph.reserve, ph.activate)
            or b.v[e["store"]["local"]]["ty"] != "&mut " + STRING
            or c.target() != fn or c.written[2] != c.written[3]):
        return
    for t in b.participants[l]:
        m = t.m
        if m.symbols[1] or not dot(b, n, m) or not all(on_site(b, q, m) for q in ph.cuts()):
            continue
        cause = branch(b, ph, m)
        if not cause or not (value := receiver(b, ph, m, cause[2])):
            continue
        cue, via, _ = cause
        actor, why, src = value
        glyph = only(g for g in b.lines[m.line] if g.m.role == "call" and g.m.handle == m.handle)
        if not glyph:
            continue
        a = glyph.m
        if (a.lane or a.end != m.line or a.endpoints != m.endpoints or a.binding != m.binding
                or a.column != m.column or a.symbols != m.symbols or a.words != m.words
                or not all(on_site(b, q, a) for q in ph.cuts())):
            continue
        for left, right in words(fn, actor, why, cue):
            if m.words != [" ".join(left), " ".join(right)]:
                continue
            ex = [quote(x.removeprefix(cue)) for x in left]
            br = [quote(x.removeprefix(cue)) for x in right]
            start, call_mark = t.match(ex, br), glyph.match(ex, br)
            if start and call_mark:
                yield [start, call_mark], [*via, *src, c.result, ph.end]


def string_calls(b):
    for i in b.kind["Reservation"]:
        if b.rows[i]["rule"] or b.reasons[i] or same_row(b, i) != [i]:
            continue
        ph = phases(b, i)
        if ph and (proof := only(evidence(b, ph))):
            hits, via = proof
            record(b, ph.cuts(), hits, "string method with one mutable receiver through return", via)
