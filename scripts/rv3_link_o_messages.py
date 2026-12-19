"""Message arguments of panic!, write! and writeln!.

Distinguish a direct panic_display reborrow from the chain building
fmt::Arguments. A diverging call has no normal return to credit.
"""
from rv3_borrows import issued, issue_store, loan_key, macro_call
from rv3_calls import call
from rv3_contact import access_name, on_site, qualifier
from rv3_inventory import region_points
from rv3_link_call_ends import continuous, move, packed, taken
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_observe import READS, only, quote
from rv3_paths import written_row


def arguments(b, a):
    """Follow this operand through its exact tuple and array positions."""
    first = move(b, a, "Aggregate")
    if first is None or (pack := packed(b, first, "tuple")) is None:
        return
    part = taken(b, pack, [{"field": b.events[first]["ordinal"]}, "deref"])
    if not part or (arg := move(b, part[1], "Call")) is None:
        return
    trait = call(b, arg)
    if (not trait or trait.args != {1: arg} or trait.block["callee"] not in
            {"core::fmt::rt::Argument::<'_>::new_display", "core::fmt::rt::Argument::<'_>::new_debug"}):
        return
    unit = move(b, trait.result, "Aggregate")
    if unit is None or (array := packed(b, unit, "array")) is None:
        return
    ref = taken(b, array, [])
    temp = ref and taken(b, ref[1], ["deref"])
    if not temp or (slot := move(b, temp[1], "Call")) is None:
        return
    fmt = call(b, slot)
    if (not fmt or fmt.block["callee"] != "std::fmt::Arguments::<'a>::new"
            or set(fmt.args) != {1, 2} or fmt.args[2] != slot):
        return
    return [first, pack, *part, arg, trait.result, unit, array, *ref, *temp, slot, fmt.result]


def delivery(b, i, mac):
    q = b.events[i]
    a = issue_store(b, i)
    s = b.site(i)
    l = q["place"]["local"]
    if (a is None or issued(b, a) != i or b.site(a) != s or q["kind"] != "Shared"
            or q["store"]["projection"] or not b.scratch(q["store"]["local"])
            or not b.root(l) or b.v[l]["guard_ref"] or not mac[0] or len(mac[2]) != 2
            or not 0 <= mac[2][0] < mac[2][1] <= len(b.d.source)
            or any(j != i and b.events[j]["place"] == q["place"] and written_row(b, j) == written_row(b, i)
                   and (other := macro_call(b, j)) and other[1] == mac[1] for j in b.kind["Borrow"])
            or contrary(b, i)):
        return
    panic = mac[1] == "panic"
    direct = panic and not s["lowering"]
    names = [name for _, name in s["macros"]]
    if direct:
        child = taken(b, a, ["deref"])
        if (names != ["$crate::panic::panic_2021", "panic"] or not child
                or b.site(child[0]) != s or b.events[child[0]]["region"] == q["region"]
                or b.v[b.events[child[1]]["place"]["local"]]["ty"] != b.v[q["store"]["local"]]["ty"]):
            return
        steps = list(child)
    else:
        if panic:
            stack = ["$crate::const_format_args", "$crate::panic::panic_2021", "panic"]
        else:
            stack = ["$crate::format_args" + ("_nl" if mac[1] == "writeln" else ""), mac[1]]
        if (names != stack or s["lowering"] != ["Desugaring(FormatLiteral { source: true })"]
                or not (steps := arguments(b, a))):
            return
    sent = move(b, steps[-1], "Call")
    if sent is None:
        return
    arg = b.events[sent]
    bb = b.blocks[arg["at"][0]]
    via = [a, *steps, sent]
    if (arg["at"] != bb["end"] or bb.get("call_source") != "Normal"
            or any(macro_call(b, j) != mac or not b.blocks[b.events[j]["at"][0]]["real"]
                   or b.blocks[b.events[j]["at"][0]]["cleanup"] for j in [i, *via])
            or any(b.site(j)["macros"] != s["macros"] for j in steps)
            or b.site(sent)["macros"] != s["macros"][0 if direct else 1:]
            or len(bb["arguments"]) != arg["ordinal"] or not bb["arguments"]
            or bb["arguments"][-1]["macros"] != s["macros"]
            or bb["arguments"][-1]["callsite"] != s["callsite"]):
        return
    if panic:
        fn = "panic_display" if direct else "panic_fmt"
        if (arg["ordinal"] != 1 or only(b.peers(arg["at"], READS)) != sent or not bb.get("panic")
                or bb.get("panic_target") != ("PanicDisplay" if direct else "PanicFmt")
                or bb.get("callee") != "std::rt::" + fn or list(b.peers(arg["at"], "CallResult"))
                or any(not b.blocks[k]["cleanup"] for k, _ in bb["targets"]) or q["loan"] is None):
            return
        pts = set(region_points(b.raw["indexed"].get(str(q["region"]), "")))
        if all(tuple(b.events[h]["at"]) in pts for h in [i, *via]):
            return fn, via, None
        return
    c = call(b, sent)
    if (not c or set(c.args) != {1, 2} or c.args[2] != sent or macro_call(b, c.result) != mac
            or bb["callee"] not in {"std::fmt::Write::write_fmt", "std::fmt::Formatter::<'a>::write_fmt"}):
        return
    n = only(j for j in b.peers(arg["at"], "LoanEnd", q["place"])
             if b.events[j]["successor"] == b.events[c.result]["successor"])
    if (n is not None and loan_key(b.events[n]) == loan_key(q) and continuous(b, i, n)
            and macro_call(b, n) == mac):
        return "write_fmt", [*via, c.result], n


def receipts(b, i, mac, fn, n):
    l = b.events[i]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.role != ("call" if fn == "panic_fmt" else "dot")
                or m.endpoints != (m.handle, None) or m.line != m.end or not on_site(b, i, m)
                or b.d.stroke_lanes.get(m.id, m.lane) != m.lane or not binding(b, m.binding, l)
                or not (name := access_name(b, i, m))):
            continue
        if fn == "panic_display":
            words = quote(f" {name} immutably for a reborrow into the panic! message.")
            full = [quote("Rust borrows") + words,
                    quote(f"This provides an immutable reference to {name} for the panic! message.")]
            brief = [r"[Bb]orrow" + words,
                     quote(f"an immutable reference to {name} supplies the panic! message.")]
        else:
            words = quote(f"{mac[1]}! borrows {name} immutably")
            full, brief = words + r" for formatting\.", words + r"\."
        hit = t.match(full, brief, context=qualifier(b, i))
        head = agreement(t, hit)
        if head in (None, "On this path, "):
            continue
        if n is None:
            yield [hit]
            continue
        stem = "[Tt]he immutable borrow of " + quote(name) + " ends"
        end = t.match(stem + r" when the call returns\.", stem + r" on return\.", context=qualifier(b, n))
        if on_site(b, n, m) and agreement(t, end) == head:
            yield [hit, end]


def run(b):
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        mac = macro_call(b, i)
        if not mac or mac[1] not in {"panic", "write", "writeln"} or not (info := delivery(b, i, mac)):
            continue
        fn, via, n = info
        hits = only(receipts(b, i, mac, fn, n))
        if not hits:
            continue
        ns = [i]
        if n is not None and not b.rows[n]["rule"] and not b.reasons[n]:
            ns.append(n)
        b.record(ns, hits, "message reference for " + fn, via=via)
