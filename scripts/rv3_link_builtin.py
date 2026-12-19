"""Built-in indexing. Follow the subscript through the successful Assert edge.

An array of references has two different places, the selected slot and
the pointee of the reference in it. A borrow of the latter must say so.
"""
import re

from rv3_borrows import erased, issued, issue_store
from rv3_contact import column, on_site, resolved_use
from rv3_link_call_ends import continuous, move
from rv3_link_issuance import paired
from rv3_link_payloads import agreement
from rv3_link_phases import input_call, phases, uninterrupted
from rv3_link_shared import retires
from rv3_observe import LEND, READS, only, quote
from rv3_paths import check_path, written_row
from rv3_transfers import using


def direct(b, n, span):
    s = b.site(n)
    return not s["macros"] and s["callsite"] == s["span"] == list(span)


def operands(b, at, op, *, length=False):
    args = {}
    for n in b.peers(at, READS):
        e = b.events[n]
        j = e["ordinal"]
        if e["op"] != op or j in args or not e["copy_type"] or e["place"]["projection"]:
            return {}
        # The slice length in the bounds panic message is passed as
        # Operand::Move but has no MoveData entry. It is evidence for
        # the comparison only, and gets no credit from this rule.
        if length and op == "Assert" and j == 1:
            if e["k"] != "Move" or e["type"] != "usize" or e["move_out"]:
                return {}
        elif bool(e["move_out"]) != (e["k"] == "Move"):
            return {}
        args[j] = n
    return args


def metadata(b, op, base, count, passed):
    """A shared slice, or the precise raw pointer used to read a mutable slice's length."""
    meta = b.definition(count)
    if (meta is None or b.definition(passed) != meta or b.events[count]["k"] != "Copy"
            or b.events[passed]["k"] != "Move" or not direct(b, meta, op[:2])
            or any(b.events[k]["type"] != "usize" for k in (meta, count, passed))):
        return False
    m = b.events[meta]
    args = operands(b, m["at"], "Operator")
    if m["op"] != "Operator" or m["operator"] != "PtrMetadata" or set(args) != {0}:
        return False
    arg = b.events[args[0]]
    v = b.v[base]
    if v["immutable_ref"]:
        return (arg["place"] == dict(local=base, projection=[]) and arg["k"] == "Copy"
                and erased(arg["type"]) == v["ty"])
    ptr = b.definition(args[0])
    if ptr is None or arg["k"] != "Move" or not direct(b, ptr, op[:2]):
        return False
    p = b.events[ptr]
    return (p["op"] == "RawPtr" and p["input"] == dict(local=base, projection=["deref"])
            and p["type"] == arg["type"] == "*const " + v["ty"][5:])


def checked(b, n, op, idx, size, *, base=None, entry=None, variable=False):
    """Same key in the bounds test, panic data and projection. Each
    subscript must lead to the next one or to the access itself.
    """
    cut = b.events[n]["at"] if entry is None else [entry, 0]
    end = only(b.pred.get(tuple(cut), ()))
    if not end or cut[1] != 0 or not b.scratch(idx):
        return
    block = b.blocks[end[0]]
    if (not block["checked"] or block["targets"] != block["checked_targets"]
            or only(t for t in block["targets"] if not b.blocks[t[0]]["cleanup"]) != cut):
        return
    args = operands(b, end, "Assert", length=size is None)
    if set(args) != ({0, 2} if size is not None else {0, 1, 2}):
        return
    test = b.definition(args[0])
    key = b.definition(args[2])
    if test is None or key is None:
        return
    lit, cond = b.events[key], b.events[test]
    reads = operands(b, cond["at"], "Operator")
    if size is None:
        if base is None or set(reads) != {0, 1} or not metadata(b, op, base, reads[1], args[1]):
            return
    elif set(reads) != {0}:
        return
    if (cond["k"] != "Assignment" or cond["op"] != "Operator"
            or not lit["at"][0] == cond["at"][0] == end[0]
            or not lit["at"][1] < cond["at"][1] < end[1]
            or cond["operator"] != "Lt" or cond["usize"] != size or cond["type"] != "bool"
            or b.events[args[0]]["k"] != "Move" or b.events[args[0]]["type"] != "bool"
            or b.definition(reads[0]) != key or not b.reaches(key, n)
            or not all(b.events[j]["k"] == "Copy" and b.events[j]["type"] == "usize"
                       for j in (args[2], reads[0]))
            or not all(direct(b, j, op[:2]) for j in (test, args[0]))
            or lit["place"] != dict(local=idx, projection=[]) or lit["k"] != "Assignment"
            or lit["op"] != "Use" or lit["type"] != "usize" or not direct(b, key, op[10:12])):
        return
    if lit["constant"]:
        value = lit["usize"]
        if (value is not None and value >= 0 and (size is None or value < size)
                and b.source(key) == str(value) and only(h for h in b.d.hir["literal"]
                    if h[4] == b.owner and h[:2] == op[10:12])):
            return key
    elif variable:
        j = using(b, key)
        if j is None:
            return
        arg = b.events[j]
        l = arg["place"]["local"]
        if (arg["k"] == "Copy" and arg["copy_type"] and not arg["move_out"]
                and arg["type"] == b.v[l]["ty"] == "usize" and not arg["place"]["projection"]
                and b.root(l) and resolved_use(b, l, list(op[10:12]), True)):
            return key


def array(b, n):
    """Resolve a lone index expression on this definition in this row."""
    q = b.events[n]
    p = q["place"]
    l, path = p["local"], p["projection"]
    if (not path or not isinstance(path[0], dict) or set(path[0]) != {"index"}
            or q["fields"] or not b.root(l) or b.v[l]["guard_ref"]):
        return
    layout = re.fullmatch(r"\[(.+); ([0-9]+)\]", b.v[l]["ty"])
    if not layout:
        return
    op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[-1] == "index"
              and h[2] == h[3] == written_row(b, n) and resolved_use(b, l, list(h[6:8]), True))
    if (not op or not direct(b, n, op[:2]) or not op[0] == op[6] < op[7] < op[10] < op[11] < op[1]
            or checked(b, n, op, path[0]["index"], int(layout[2])) is None):
        return
    return layout[1]


def behind(b, i, m):
    l = b.events[i]["place"]["local"]
    if (m.role == "dot" and m.line == m.end and m.endpoints == (m.handle, None)
            and on_site(b, i, m) and (name := column(b, l, m))):
        return "the value behind the indexed element of " + name


def shared(b, i, item):
    q = b.events[i]
    a = issue_store(b, i)
    if (a is None or issued(b, a) != i or q["store"]["projection"]
            or not b.scratch(q["store"]["local"]) or not b.events[a]["auto_ref"]
            or q["kind"] != "Shared" or not item.startswith("&")
            or b.v[q["store"]["local"]]["ty"] != "&" + (item[5:] if item.startswith("&mut ") else item[1:])
            or (q["loan"] is None) != (not item.startswith("&mut "))):
        return
    n = move(b, a, "Call")
    c = input_call(b, a, n) if n is not None else None
    if (not c or c.args.get(1) != n or len(c.block["arguments"]) != 1
            or c.written[-1] not in ("call", "method") or c.target() != c.function
            or bool(c.block.get("method")) != (c.written[-1] == "method")):
        return
    return c, (i, a, n), retires(b, i, c)


def read_call(b, i, c, cuts, end):
    if end is None or not continuous(b, i, end):
        return
    q = b.events[i]
    shared_ref = q["kind"] == "Shared"
    points = (*cuts, end)
    fn = c.function
    for t in b.participants[q["place"]["local"]]:
        actor = behind(b, i, t.m)
        if not actor or not all(on_site(b, n, t.m) for n in points):
            continue
        if shared_ref:
            start = paired(b, i, t, quote(fn + " borrows " + actor + " immutably."),
                           "[Ii]mmutable borrow of " + quote(actor + " for " + fn + "."))
        elif c.written[-1] == "method":
            start = paired(b, i, t, quote(fn + " borrows " + actor + " mutably until the call returns."),
                           "[Mm]utable borrow of " + quote(actor + " for " + fn + " until return."))
        else:
            start = paired(b, i, t, "[Tt]his call borrows " + quote(actor + " mutably."),
                           "[Mm]utable borrow of " + quote(actor + " for the call."))
        path = agreement(t, start)
        if path is None or not all(check_path(b, n, t.m, path) for n in points):
            continue
        cites = [start]
        if shared_ref or c.written[-1] == "call":
            lead = "[Tt]he " + ("immutable" if shared_ref else "mutable") + " borrow of " + quote(actor)
            leave = paired(b, i, t, lead + quote(" ends when " + fn + " returns."),
                           lead + quote(" ends on return from " + fn + "."))
            if agreement(t, leave) != path:
                continue
            cites.append(leave)
        kind = "shared" if shared_ref else "two-phase"
        b.record(points, cites, kind + " call through a reference in an array", via=[c.result])
        return


def builtin(b):
    for i in b.kind["Reservation"] + b.kind["Borrow"]:
        q = b.events[i]
        p = q["place"]
        if (b.rows[i]["rule"] or b.reasons[i] or len(p["projection"]) != 2
                or p["projection"][1] != "deref" or only(b.peers(q["at"], LEND)) != i):
            continue
        item = array(b, i)
        if not item:
            continue
        # Distinct index locals can still produce identical nouns. A
        # second issue on this row would need a different description.
        if any(j != i and b.events[j]["k"] in LEND and b.events[j]["place"]["projection"]
               and written_row(b, j) == written_row(b, i) for j in b.users[p["local"]]):
            continue
        if q["k"] == "Borrow":
            if chain := shared(b, i, item):
                read_call(b, i, *chain)
        elif item.startswith("&mut ") and b.v[q["store"]["local"]]["ty"] == item:
            ph = phases(b, i)
            if (ph and uninterrupted(b, ph) and ph.invoke.target() == ph.invoke.function
                    and (ph.method() or len(ph.invoke.block["arguments"]) == 1)):
                read_call(b, i, ph.invoke, ph.cuts(), ph.end)
