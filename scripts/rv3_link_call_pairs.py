"""One return arrow spelling out both a call's input and its output.

When the calls have the same name, "another" denotes the inner call.
They must be separate written applications and the full inner result
must be the operand at the stated position of the outer application.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import anchors, on_site, qualifier, ref_kind
from rv3_link_arguments import receipt
from rv3_link_branch_products import record
from rv3_link_nested import argument, ordinary, producer
from rv3_link_patterns import path_to
from rv3_observe import READS, only, quote
from rv3_paths import written_row
from rv3_receipts import binding_end
from rv3_results import parameter


def supply(b, c, j):
    e = b.events[j]
    p = e["place"]
    l = p["local"]
    pos = e["ordinal"]
    i = b.definition(j)
    if (i is None or b.events[i]["k"] != "CallResult" or b.events[i]["place"] != p
            or not pos or c.args.get(pos) != j or b.events[i]["fields"]
            or not b.scratch(l) or p["projection"] or e["fields"] or only(b.defs[l]) != i
            or sole(b, i, READS) != j or b.site(j) != c.site):
        return
    number = c.written_position(pos)
    slot = c.argument(pos - 1)
    receiver = (slot and pos == 1 and c.written[-1] == "method" and c.block.get("method")
                and c.written[0] == slot[0] and slot[1] <= c.written[6])
    if not slot or not (number or receiver):
        return
    inner = call(b, i)
    if not inner or inner.result != i or i == c.result:
        return
    words = argument(b, c, i, j)
    if words:
        return i, *words
    # An external function can have several parameters but no local
    # formal names. Check the written number, including receiver syntax.
    if (not number or parameter(c, pos) or number[1] <= 1
            or e["k"] != "Move" or not e["move_out"] or not path_to(b, i, j)
            or e["type"] != b.events[i]["type"] or e["copy_type"] != b.v[l]["copy_type"]
            or erased(e["type"]) != b.v[l]["ty"] or list(slot[:2]) != inner.site["callsite"]
            or c.block["arguments"][pos - 1] != inner.site):
        return
    src = producer(b, inner)
    if src:
        return i, src, f"argument {number[0]} of {c.target()}"


def destination(b, c, t, name):
    k = c.result
    m = t.m
    p = b.events[k]["place"]
    l = p["local"]
    key = b.binding(m, m.endpoints[1])
    pat = b.v[l].get("pattern")
    if (not key or not pat or not b.v[l]["user"] or b.v[l]["arg"]
            or only(j for j in b.defs[l] if written_row(b, j) == m.line) != k
            or p["projection"] or b.events[k]["fields"] or m.endpoints[0] or m.line != m.end
            or m.symbols[0] != c.target() or m.symbols[1].partition("@")[0] != name
            or not on_site(b, k, m) or binding_end(b, k, key) != m.line
            or b.v[l]["ty"] != erased(b.events[k]["type"])
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return
    return only(r for r in b.d.hir["initializer"] if r[4] == b.owner and r[:2] == c.written[:2]
                and r[6:10] == b.d.decls[key] and list(r[10:12]) == pat["span"]
                and r[10] <= key.start < key.stop <= r[11] < r[0])


def arrow(b, c, j, i, fn, label):
    k = c.result
    l = b.events[k]["place"]["local"]
    callee = c.target()
    copy = b.events[j]["copy_type"]
    action, verb = ("passed to", "pass") if copy else ("moved into", "move")
    source = f"another {fn} result" if fn == callee else f"{fn}’s result"
    what = ref_kind(b.v[l])
    noun = f"{what} reference" if what else "return value"
    x, y = c.written[:2]
    branch = any(h[4] == b.owner and h[0] <= x < y <= h[1] for h in b.d.hir["leg"])
    for t, name in anchors(b, l, roles=(), ends=(1,)):
        m = t.m
        if not destination(b, c, t, name) or not on_site(b, i, m) or not on_site(b, j, m):
            continue
        # A qualified call can use its resolved short function name
        # in the sentence. Its arrow must still bear the written symbol.
        for spelling in c.names():
            if not label.endswith(callee) or spelling != callee and fn in (callee, spelling):
                continue
            dest = label[:-len(callee)] + spelling
            hit = receipt(b, t, k, quote(f"{name} receives {spelling}’s {noun}, with {source} {action} {dest}."),
                          quote(f"{name} gets {spelling}’s result ({verb} {source} to {dest})."))
            if (hit and (m.lane or bool(t.words[0][hit[1][0]][0]) == branch)
                    and all(qualifier(b, n)(m, seq, a, w)
                            for n in (i, j) for seq, (a, w) in zip(t.words, hit[1:], strict=True))):
                yield hit


def call_pairs(b):
    if not any(t.m.role == "arrow" and ", with " in t.m.words[0] for t in b.target):
        return
    for k in b.kind["CallResult"]:
        if not b.root(b.events[k]["place"]["local"]):
            continue
        c = call(b, k)
        if not ordinary(b, c) or c.result != k:
            continue
        for j in c.args.values():
            value = supply(b, c, j)
            if not value:
                continue
            i, fn, label = value
            hit = only(arrow(b, c, j, i, fn, label))
            if hit:
                record(b, [i, j, k], [hit], "argument and return on a single call arrow", [])
