"""Loan ends on a failed condition, at the physical end of an if
without an else or the entry of a written let-else failure block.

For the implicit leg rustc can attach the successor to the end of
the if. This is neither an arbitrary line in that if nor evidence
from the positive arm. Read the test, the outgoing edge, the HIR
bounds and both styles on that exact failure leg.
"""
from rv3_borrows import erased, issued, issue_store
from rv3_calls import call
from rv3_contact import access_name, resolved_use
from rv3_end_origins import switch
from rv3_inventory import loc
from rv3_link_branch_ends import decision, names, unique
from rv3_link_call_ends import continuous
from rv3_link_o_options import fixed_input
from rv3_observe import LEND, WRITERS, only, quote
from rv3_paths import check_path
from rv3_receipts import inputs
from rv3_transfers import using


def fixed_receiver(b, j, p):
    """Identify a fixed Option receiver for conservative callers and controls."""
    if p["projection"]:
        return
    maker = only(z for z in b.defs[p["local"]] if b.events[z]["place"] == p and b.reaches(z, j))
    if maker is None or b.events[maker]["k"] != "CallResult":
        return
    c = call(b, maker)
    if (not c or c.block["callee"] not in {"std::option::Option::<T>::" + fn
                                           for fn in ("as_ref", "as_mut", "take")}
            or set(c.args) != {1}):
        return
    u = c.args[1]
    a = b.definition(u)
    if a is None or b.events[a]["op"] != "Ref":
        return
    i = only(q for q in b.peers(b.events[a]["at"], LEND) if issue_store(b, q) == a)
    if i is None:
        return
    route = [maker, u, a, i]
    place = b.events[i]["place"]
    path = place["projection"]
    if len(path) == 1 and isinstance(path[0], dict) and "field" in path[0]:
        root = only(z for z in b.defs[place["local"]] if not b.events[z]["place"]["projection"]
                    and b.reaches(z, i))
        if root is None:
            return
        arg = (inputs(b, root) or {}).get(path[0]["field"])
        if arg is None:
            return
        route.extend([root, arg])
        i = arg
        place = b.events[i]["place"]
    fixed = fixed_input(b, i, place)
    if fixed and fixed[0] == "Some":
        return route + fixed[1]


def returns_some(b, j, p):
    """Check a single Some return for the fixed-input regression cases."""
    if p["projection"]:
        return False
    n = only(i for i in b.defs[p["local"]] if b.events[i]["place"] == p and b.reaches(i, j))
    if n is None or b.events[n]["k"] != "CallResult" or not (c := call(b, n)):
        return False
    body = only(d for d in b.d.bodies.values() if d["name"] == c.block["callee"])
    if (not body or c.result != n or not c.written or c.block.get("call_source") != "Normal"
            or not body["vars"][0]["ty"].startswith("std::option::Option<")
            or body["vars"][0]["ty"] != erased(b.events[n]["type"])):
        return False
    out = only(e for e in body["events"] if e["k"] in WRITERS | LEND and e["place"]["local"] == 0)
    if (not out or out["place"]["projection"] or out["at"][0] or out.get("op") != "Aggregate"
            or erased(out["type"]) != body["vars"][0]["ty"] or not (agg := out.get("aggregate"))):
        return False
    return (agg["kind"], agg["adt"], agg["name"], agg["variant"]) == ("enum", "Option", "Some", 1)


def source(b, j):
    """The exact Option whose discriminant flows into SwitchInt."""
    p = b.events[j]["input"]
    l = p["local"]
    span = b.site(j)["span"]
    # A discriminant describes the alternatives rustc checks. Prove
    # the scrutinee identity without predicting the constructor.
    if b.root(l):
        if resolved_use(b, l, span, True):
            return []
        return
    a = only(b.defs[l])
    if a is None or not b.scratch(l) or not b.reaches(a, j) or b.site(a)["span"] != span:
        return
    w = b.events[a]
    if w["place"]["projection"] or erased(w["type"]) != b.v[l]["ty"]:
        return
    if w["op"] == "Ref":
        i = issued(b, a)
        if i is not None and p["projection"] == ["deref"] and only(
                h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == tuple(span)):
            return [i, a]
        return
    app = only(h for h in b.d.hir["application"] if h[4] == b.owner and h[:2] == tuple(span))
    if not app:
        return
    if w["op"] == "Aggregate":
        # The result of a call can feed a written Some constructor.
        # Verify both calls and the slot, even on the checked None leg.
        if (p["projection"] or app[-2:] != (1, "call") or w["k"] != "Assignment"
                or w["aggregate"] != dict(kind="enum", adt="Option", name="Some", variant=1,
                                           fields=["0"], arity=1, constants=[], destructor=False)):
            return
        args = inputs(b, a)
        arg = only(h for h in b.d.hir["argument"] if h[4:] == (*app[4:6], 0))
        if not arg or not args or set(args) != {0}:
            return
        u = args[0]
        read = b.events[u]
        r = b.definition(u)
        if (read["k"] != "Move" or read["place"]["projection"] or not read["move_out"]
                or b.v[l]["ty"] != "std::option::Option<" + erased(read["type"]) + ">"
                or r is None or not (c := call(b, r)) or c.result != r or not c.written
                or c.written[:2] != arg[:2] or b.events[r]["type"] != read["type"]
                or c.site["macros"] or c.block.get("call_source") != "Normal"):
            return
        return [a, u, r]
    if w["k"] == "CallResult" and w["successor"] and call(b, a):
        return [a]


def test(b, n):
    e = b.events[n]
    k, z = e["at"][0], e["successor"][0]
    block = b.blocks[k]
    if (not switch(b, n) or len(block["targets"]) != 2 or block["targets"] != block["checked_targets"]
            or e["successor"][1] or b.site(n)["macros"] or b.site(n)["lowering"]):
        return
    other = only(t for t in block["targets"] if t != e["successor"])
    neg = decision(b, k, z)
    pos = decision(b, k, other[0]) if other and not other[1] else None
    if not neg or not pos or neg[1] != pos[1]:
        return
    steps = neg[1]
    j = steps[-1]
    w = b.events[j]
    if b.site(j)["macros"] or b.site(j)["lowering"]:
        return
    if neg[0][:2] == ("variant", "None") and pos[0][:2] == ("variant", "Some"):
        p = w["input"]
        ty = b.v[p["local"]]["ty"]
        if ([(v["index"], v["name"], v["tag"]) for v in w["variants"]]
                == [(0, "None", "0"), (1, "Some", "1")]
                and (not p["projection"] and ty.startswith("std::option::Option<")
                     or p["projection"] == ["deref"] and ty.startswith(("&std::option::Option<",
                                                                        "&mut std::option::Option<")))):
            extra = source(b, j)
            if extra is not None:
                return "None", [*steps, *extra]
    if (neg[0][:2] != ("bool", False) or pos[0][:2] != ("bool", True)
            or b.site(j)["span"] != b.site(n)["span"] or w["type"] != "bool"):
        return
    src = using(b, j)
    if src is not None:
        u = b.events[src]
        if (u["k"] == "Copy" and u["type"] == "bool" and u["copy_type"] and not u["place"]["projection"]
                and resolved_use(b, u["place"]["local"], b.site(j)["span"], True)):
            return "false", [*steps, src]
    if w["k"] == "CallResult" and w["successor"] and call(b, j) and only(
            x for x in b.d.hir["application"] if x[4] == b.owner and x[:2] == tuple(b.site(j)["span"])):
        return "false", steps


def surrounds(b, labels, span):
    for x in reversed(labels):
        outer = b.d.legs.get((b.owner, x))
        if not outer or not outer[0] <= span[0] < span[1] <= outer[1]:
            return False
        span = outer[4:6]
    return True


def location(b, n, which, j, m):
    e = b.events[n]
    end = b.sites[loc(e["successor"])]
    x, y = end["callsite"]
    span = tuple(b.site(n)["span"])
    value = tuple(b.site(j)["span"])
    lanes = m.lane.split("/")
    owner, _, part = lanes[-1].partition(".")
    if not owner or (b.owner, lanes[-1]) in b.d.legs:
        return
    if part == "0" and which == "None":
        fail = only(f for f in b.d.hir["failure"] if f[4] == b.owner and str(f[5]) == owner
                    and f[10:12] == span and f[2] == m.line)
        if (fail and surrounds(b, lanes[:-1], fail[6:8])
                and only(t for t in b.d.hir["initializer"] if t[4:] == fail[4:] and t[:2] == value)
                and (fail[0] <= x < y <= fail[1] or (x, y) == (fail[1], fail[7]) and "ends_slot" in end)):
            return "let-else failure block"
        return
    branch = b.d.legs.get((b.owner, owner + ".0"))
    if (part != "1" or not branch or branch[-1] != "if" or branch[4:8] not in b.d.hir["if"]
            or branch[1] != branch[5] or m.line != branch[3] or m.line != branch[7]
            or not surrounds(b, lanes[:-1], branch[4:6]) or end["macros"] or end["callsite"] != end["span"]):
        return
    if which == "None":
        if not only(t for t in b.d.hir["test"] if t[4] == b.owner and t[:2] == branch[8:10]
                    and t[6:8] == span and t[10:12] == value):
            return
    elif span != branch[8:10]:
        return
    if (y == branch[5] and end["line"] == m.line and (x == y or x+1 == y and "ends_slot" in end)):
        return "implicit failure at the end of the if"
    if y == branch[9] and x+1 == y and "ends_slot" in end and end["line"] == branch[11]:
        return "implicit failure after testing the if condition"


def heading(b, n, which):
    def check(m, seq, k, width):
        label = seq[k][0]
        if which == "None":
            if "None" not in label or not label.startswith(("In the ", "When ")):
                return False
        elif not (label.startswith("When ") and "false" in label):
            return False
        return check_path(b, n, m, label, edge=b.events[n]["successor"][0])
    return check


def prove(b, i, a, n, which, steps):
    q = b.events[i]
    l = q["place"]["local"]
    form = "immutable" if q["kind"] == "Shared" else "mutable"
    path = heading(b, n, which)
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or not m.lane or m.line != m.end or m.endpoints != (m.handle, None)
                or not (label := access_name(b, i, m)) or not m.binding
                or b.d.by_definition.get((b.body, m.binding.start, m.binding.stop)) != m.binding
                or not (pos := location(b, n, which, steps[1], m))):
            continue
        for suffix in names(b, i, n):
            stem = "[Tt]he " + form + " borrow of " + quote(label + suffix + " ends")
            hit = t.match(stem + r" here\.", stem + r"\.", context=path)
            if hit and unique(t, hit):
                b.record([n], [hit], "loan ends on " + pos, via=[i, a, *steps], rows={m.line: pos})
                return


def run(b):
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if (b.rows[n]["rule"] or b.reasons[n] or e["loan"] is None or not b.root(e["place"]["local"])
                or not (case := test(b, n))):
            continue
        i = only(j for j in b.kind["Borrow"] if b.events[j]["loan"] == e["loan"])
        if i is None:
            continue
        a = issue_store(b, i)
        if a is not None and issued(b, a) == i and continuous(b, i, n):
            prove(b, i, a, n, *case)
