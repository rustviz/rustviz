"""A fresh result passed directly to another written call.

The receipt is on the outer function glyph. Prove its code token and
output endpoint, and pair each clause with the entire HIR argument,
the MIR operand at that ordinal and its unique reaching definition.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued, macro_call
from rv3_calls import call, logo
from rv3_contact import column, on_site, qualifier
from rv3_link_arguments import receipt, temporary
from rv3_link_patterns import path_to
from rv3_observe import READS, only, quote
from rv3_results import parameter, vec_array
from rv3_transfers import noncopy, using


def ordinary(b, c):
    return (c and c.written and c.block.get("call_source") == "Normal"
            and not c.site["macros"] and not b.events[c.result].get("callable")
            and list(c.written[:2]) == c.site["span"] == c.site["callsite"]
            and c.written[2] == c.written[3] and c.target() in c.names())


def producer(b, c):
    if ordinary(b, c):
        return c.target()
    mac = macro_call(b, c.result)
    if (not mac or mac[1] != "vec" or c.block.get("call_source") != "Normal"
            or not b.events[c.result]["type"].startswith("std::vec::Vec<")):
        return
    fn = c.block["callee"]
    arity = len(c.block["arguments"])
    if ((fn == "std::boxed::box_assume_init_into_vec_unsafe" and vec_array(b, c) is not None)
            or (fn == "std::vec::from_elem" and arity == 2)
            or (fn == "std::vec::Vec::<T>::new" and not arity)):
        return "vec!"


def endpoint(b, c, m):
    """Return the instructions that connect the glyph to its column."""
    if (not logo(c, m) or m.end != m.line or m.binding or m.column or m.endpoints[0]
            or m.symbols[0] != c.target() or not on_site(b, c.result, m)):
        return
    # Multiple invocations of the same function may share a handle.
    tokens = b.d.tokens[m.handle]
    if only(x for x in b.d.hir["application"] if x[4] == b.owner and x[8] == m.line
            and x[6:8] in tokens) != c.written:
        return
    z = c.result
    if (m.endpoints[1] is None and not m.symbols[1]) or temporary(b, c, m):
        return [z]
    key = b.binding(m, m.endpoints[1])
    if (not key or key.body != b.body or column(b, key.local, m, 1) != m.symbols[1].partition("@")[0]):
        return
    p = b.events[z]["place"]
    dest = dict(local=key.local, projection=[])
    if p == dest:
        return [z]
    # An assignment can drop its old value before the final store.
    # A reference let can reborrow the returned reference.
    n = sole(b, z)
    if n is None or not path_to(b, z, n) or not on_site(b, n, m):
        return
    e = b.events[n]
    store = only(b.peers(e["at"], "Assignment"))
    if store is None or b.events[store]["place"] != dest:
        return
    if (using(b, store) == n and b.definition(n) == z and e["type"] == b.events[z]["type"]
            and (noncopy(e) or e["copy_type"])):
        return [z, n, store]
    if (e["k"] == "Borrow" and e["store"] == dest and issued(b, store) == n
            and b.site(n)["span"] == c.site["span"] and b.v[p["local"]]["ref"]
            and erased(b.events[z]["type"]) == b.v[p["local"]]["ty"]
            and e["place"] == dict(local=p["local"], projection=["deref"])):
        return [z, n, store]


def argument(b, c, i, j):
    read = b.events[j]
    pos = read["ordinal"]
    if (not pos or c.args.get(pos) != j or read["k"] != "Move" or not read["move_out"] or b.definition(j) != i
            or not path_to(b, i, j) or read["type"] != b.events[i]["type"]):
        return
    v = b.v[read["place"]["local"]]
    arg = c.argument(pos - 1)
    inner = call(b, i)
    if (not arg or not inner or inner.result != i or v["copy_type"] != read["copy_type"]
            or erased(read["type"]) != v["ty"]
            or list(arg[:2]) != inner.site["callsite"] or c.block["arguments"][pos - 1] != inner.site):
        return
    source = producer(b, inner)
    if not source:
        return
    name = parameter(c, pos)
    if name:
        target = only(raw for raw in b.d.bodies.values() if raw["name"] == c.block["callee"])
        formal = only(x for x in target["vars"][pos]["names"] if x["name"] == name)
        if (not formal or formal["place"] != dict(local=pos, projection=[])
                or only(k for k in range(1, len(c.block["arguments"]) + 1) if parameter(c, k) == name) != pos):
            return
        return source, name + " in " + c.target()
    if len(c.block["arguments"]) == 1:
        return source, c.target()
    if c.written[-1] == "method" and (number := c.written_position(pos)) and number[1] > 1:
        return source, f"argument {number[0]} of {c.target()}"


def nested_results(b):
    for i in b.kind["CallResult"]:
        j = sole(b, i, READS)
        if j is None or b.events[j]["op"] != "Call":
            continue
        c = call(b, j)
        if not ordinary(b, c):
            continue
        transfer = argument(b, c, i, j)
        if not transfer:
            continue
        source, dest = transfer
        # A scratch Move of a Copy result is a transfer. The reader
        # must not accept the wording that says ownership has moved.
        if b.events[j]["copy_type"]:
            explain = "[Tt]" + quote("he result of " + source + " goes to " + dest + ".")
            brief = quote(source + "’s result goes to " + dest + ".")
            reason = "Copy result supplied directly to call"
        else:
            explain = "[Tt]" + quote("he result of " + source + " moves to " + dest + ".")
            brief = "[Mm]" + quote("ove from " + source + "’s result to " + dest + ".")
            reason = "result moved into nested call"
        for t in b.lines[c.written[8]]:
            m = t.m
            via = endpoint(b, c, m)
            if not via or not on_site(b, i, m) or not on_site(b, j, m):
                continue
            hit = receipt(b, t, i, explain, brief)
            if hit and all(qualifier(b, j)(m, seq, k, width)
                           for seq, (k, width) in zip(t.words, hit[1:], strict=True)):
                b.record([i, j], [hit], reason, via=via, unbound="fn")
                break
