"""Read two restrictions from MIR and HIR before looking for a caption.

An address adjustment on a macro result needs both intermediate Refs,
the resolved conversion and the final named destination. A binding
through a variant must restrict the owner on that same arm. Require
the text on an actual hit, including the endpoints of its stroke.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issue_store, issued
from rv3_calls import call
from rv3_link_address import reaches_call
from rv3_link_deref import includes
from rv3_link_issuance import reference
from rv3_observe import Body, only, pointer_targets


def address(b, n):
    """A unique shared borrow passed to Deref::deref as its receiver."""
    c = call(b, n)
    if (not c or c.result != n or c.block.get("call_source") != "OverloadedOperator"
            or not c.block.get("method") or set(c.args) != {1} or len(c.block["arguments"]) != 1):
        return
    span = c.site["span"]
    if (c.site["macros"] or span != c.site["callsite"] or c.block["arguments"][0] != c.site
            or not only(t for t in b.d.hir["address"] if t[4] == b.owner and list(t[:2]) == span)):
        return
    expr = only(t for t in b.d.hir["initializer"] if t[4] == b.owner and list(t[:2]) == span)
    if not expr or expr[2] != expr[3]:
        return
    m = c.args[1]
    read = b.events[m]
    a = b.definition(m)
    if (a is None or sole(b, a) != m or read["k"] != "Move" or not read["move_out"]
            or not read["copy_type"] or read["place"] != b.events[a]["place"]
            or read["type"] != b.events[a]["type"]):
        return
    i = issued(b, a)
    if (i is None or reference(b, i) != a or b.events[i]["kind"] != "Shared"
            or b.site(i) != c.site or not includes(b, i, n) or not reaches_call(b, i, c)):
        return
    p = b.events[i]["place"]
    t = only(b.defs[p["local"]])
    if (p["projection"] != ["deref"] or t is None or sole(b, t) != i or b.events[t]["auto_ref"]
            or erased(b.events[t]["type"]) != erased(read["type"])):
        return
    j = issued(b, t)
    if (j is None or reference(b, j) != t or b.events[j]["kind"] != "Shared"
            or b.site(j) != c.site or not includes(b, j, n)):
        return
    w = b.definition(j)
    if w is None or sole(b, w) != j or b.events[w]["place"] != b.events[j]["place"]:
        return
    return expr, w, erased(read["type"])


def destination(b, n, expr, ty):
    """The converted reference reaches this exact let-pattern binding."""
    k = sole(b, n, {"Borrow"})
    if k is None:
        return
    j = issue_store(b, k)
    return (j is not None and issued(b, j) == k and b.events[k]["kind"] == "Shared"
            and b.events[k]["place"] == dict(b.events[n]["place"], projection=["deref"])
            and b.site(k) == b.site(n) and erased(b.events[n]["type"]) == ty
            and erased(b.events[j]["type"]) == ty and not b.events[j]["place"]["projection"]
            and b.root(l := b.events[j]["place"]["local"]) and b.v[l]["ty"] == ty
            and b.v[l]["source"]["span"] == list(expr[10:12]))


def produced(b, n):
    match = address(b, n)
    if not match:
        return
    expr, w, src = match
    callsite = call(b, w)
    if not callsite or callsite.result != w:
        return
    e = b.events[w]
    local = e["place"]["local"]
    ty = b.v[local]["ty"]
    site = callsite.site
    if (b.v[local]["source"] != site or len(site["macros"]) != 1 or site["line"] != expr[2]
            or not expr[0] < site["callsite"][0] < site["callsite"][1] <= expr[1]
            or erased(e["type"]) != ty or src != "&" + ty):
        return
    name = site["macros"][0][1]
    if name == "format" and e["callee"] == "std::hint::must_use" and ty == "std::string::String":
        target = "str"
    elif (name == "vec" and e["callee"] in ("std::boxed::box_assume_init_into_vec_unsafe",
                                          "std::vec::from_elem")
          and ty.startswith("std::vec::Vec<") and ty.endswith(">")):
        item = ty[len("std::vec::Vec<"):-1]
        if not item.isidentifier():
            return
        target = "[" + item + "]"
    else:
        return
    if destination(b, n, expr, "&" + target):
        return local, site, name + "!", target


def expect(b, marks, words, label, at):
    for mode in (0, 1):
        b.d.stats[label] += 1
        bad = next((m for m in marks if m.words[mode] != words[mode]), None)
        if bad or not any(m.hit for m in marks):
            anchor = bad or next(iter(marks), None) or next(iter(b.d.marks), None)
            if not anchor:
                from rv3_readback import Mark
                anchor = Mark("", "", 0, 0, "", ["", ""], [], None, "")
            b.d.flag(anchor, label, (b.body, at, words[mode], len(marks)), mode)


def result(b, n):
    found = produced(b, n)
    if not found:
        return
    local, site, name, target = found
    row = site["line"]
    views = [t.m for t in b.participants[local]
             if t.m.role == "dot" and t.m.line == t.m.end == row and not t.m.lane
             and t.m.endpoints == (t.m.handle, None) and t.m.binding
             and t.m.binding == b.d.temp_bindings.get(t.m.handle)
             and t.m.binding == b.binding(t.m, t.m.handle) and t.m.binding.local == local
             and t.m.binding.name == t.m.column
             and [t.m.binding.start, t.m.binding.stop] == site["callsite"]]
    words = (f"The immutable borrow of {name}’s result starts here. Rust calls Deref on the result of {name} "
             f"and gets an immutable reference to {target}.",
             f"{name}’s result borrowed (immutable). Deref on the result of {name} "
             f"returns an immutable reference to {target}.")
    expect(b, views if len(views) == 1 else [], words, "macro result coercion", (local, n, row))


def projected(b, i):
    e = b.events[i]
    p = e["place"]
    local = p["local"]
    root = b.root(local)
    if not root or e["kind"] != "Shared" or e["loan"] is None or b.v[local]["copy_type"]:
        return
    ty = b.v[local]["ty"]
    some = [{"downcast": 1}, {"field": 0}]
    option = "std::option::Option<std::string::String>"
    if ty == option and p["projection"] == some:
        names = [root]
    elif ty == "(" + option + ", std::string::String)" and p["projection"] == [{"field": 0}, *some]:
        names = [root, root + ".0"]
    else:
        return
    a = issue_store(b, i)
    l = e["store"]["local"]
    name = b.root(l)
    if (a is None or issued(b, a) != i or not name or e["store"]["projection"]
            or only(b.defs[l]) != a or b.v[l]["ty"] != "&std::string::String"):
        return
    site = b.site(i)
    x, z = site["span"]
    leg = only(t for t in b.d.hir["leg"] if t[4] == b.owner and t[-1] in ("match", "if")
               and t[11] <= x < z <= t[12])
    if (not leg or site["macros"] or site["span"] != site["callsite"]
            or b.v[l]["source"] != site or not only(t for t in b.d.hir["binding"]
            if t[4:] == (name, "ref") and x <= t[0] < t[1] <= z)):
        return
    # Exclude a guard's own access. The interval must end at the
    # unique use in this body, via the original holder.
    j = only(j for j in b.users[l] if b.events[j]["k"] in ("Copy", "Move", "Borrow", "Reservation")
             and leg[0] <= b.site(j)["span"][0] < b.site(j)["span"][1] <= leg[1])
    if (j is None or b.events[j]["k"] != "Borrow" or b.events[j]["kind"] != "Shared"
            or b.events[j]["place"] != e["store"] or not b.reaches(a, j) or not includes(b, i, j)):
        return
    row, end = site["line"], b.site(j)["line"]
    if end <= row:
        return
    return local, names, name, row, end, f"{leg[5]}.{leg[6]}"


def painted_interval(strokes):
    # The two parallel sides enclose the actual hit polygon. A
    # neighbouring diagonal connector cannot witness this interval.
    sides = [e for _, e in strokes if "hollow" in e.get("class", "").split()
             and e.get("x1") == e.get("x2") and e.get("y1") != e.get("y2")]
    if len(sides) != 2:
        return False
    corners = {(e.get("x" + i), e.get("y" + i)) for e in sides for i in "12"}
    return (len(corners) == 4 and any(m.hit and e.tag.rsplit("}", 1)[-1] == "polygon"
            and {tuple(q.split(",")) for q in e.get("points", "").split()} == corners for m, e in strokes))


def declaration(b, i, holder, row):
    # Two MIR locals in a guard can describe just one written
    # binding. Use distinct HIR definition ranges, not the count
    # of locals or the fact that a header contains a line number.
    d = b.d
    decls = {(x, z) for x, z, _, _, body, _, name in d.hir["definition"]
             if body == b.owner and name == holder}
    if len(decls) <= 1:
        return ""
    l = b.events[i]["store"]["local"]
    key = only(k for k in d.bindings[holder] if k.body == b.body and k.local == l
               and k.line == row and (k.start, k.stop) in decls)
    line = only(n for n, physical in d.physical.items() if physical == row)
    if not key or not line or not any((key.start, key.stop) in d.tokens[h]
            for h, values in d.declared.items() if key in values):
        return None
    same = sum(d.source[:x].count(b"\n") + 1 == row for x, _ in decls)
    col = len(d.source[:key.start].decode().rsplit("\n", 1)[-1]) + 1
    return f"L{line}:C{col}" if same > 1 else f"L{line}"


def restriction(b, i):
    found = projected(b, i)
    if not found:
        return
    local, names, holder, row, end, lane = found
    where = declaration(b, i, holder, row)
    for owner in names:
        strokes = [(m, e) for m, e in b.d.strokes if m.column == owner and m.binding
                   and (m.binding.body, m.binding.local) == (b.body, local)
                   and m.role == "branch_line" and m.endpoints == (m.handle, None)
                   and (m.line, m.end, m.lane) == (row, end, lane)]
        views = [m for m, _ in strokes] if painted_interval(strokes) else []
        field = "the String in " + names[-1]
        words = (f"While {holder} borrows {field} immutably, you can’t move, replace or mutably borrow "
                 f"{owner} or reassign that part.",
                 f"During {holder}’s immutable borrow of {field}, you can’t move, replace or mutably borrow {owner}.")
        if where is None:
            views = []
        elif where:
            words = (words[0] + f" {holder} was declared on {where}.", words[1] + f" {holder} from {where}.")
        expect(b, views, words, "projected holder restriction", (local, i, row, end, lane, owner))


def inspect(d):
    targets = None
    for raw in d.bodies.values():
        macro = any(e.get("callee") == "std::ops::Deref::deref" for e in raw["events"])
        variant = any(e["k"] == "Borrow" and {"downcast": 1} in e["place"]["projection"]
                      and e["loan"] is not None and e["kind"] == "Shared" for e in raw["events"])
        if not macro and not variant:
            continue
        if targets is None:
            targets = list(pointer_targets(d))
        b = Body(d, raw, targets)
        if macro:
            for n in b.kind["CallResult"]:
                if b.events[n].get("callee") == "std::ops::Deref::deref":
                    result(b, n)
        if variant:
            for i in b.kind["Borrow"]:
                restriction(b, i)
