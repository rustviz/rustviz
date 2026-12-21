"""A named parameter receives a reborrow of an explicit address.

Two apparent enclosing branches stand for the expansion of a test.
Follow the call's result to the actual test before accepting its input
on an unbranched line. The address is named explicitly in both styles.
"""
from rv3_assertions import side
from rv3_borrows import erased, issued, issue_store, macro_call
from rv3_contact import on_site, resolved_use
from rv3_link_address import address_chain, formal
from rv3_link_branch_ends import decision
from rv3_link_deref import includes
from rv3_link_o_projections import binding
from rv3_link_o_readargs import seen, wording
from rv3_link_o_subscripts import combined
from rv3_link_o_tempends import checked, maker
from rv3_link_o_whilecuts import loop_for
from rv3_link_patterns import path_to
from rv3_observe import LEND, only, quote
from rv3_paths import check_path, cycle, outcomes, written_row
from rv3_receipts import inputs
from rv3_transfers import payload


def parameter(b, c, slot):
    """The HIR parameter identifies even a MIR input with no user flag."""
    name = formal(b, c, slot)
    raw = only(v for v in b.d.bodies.values() if v["name"] == c.block["callee"])
    if not raw or not name or c.function != c.target():
        return
    v = raw["vars"][slot]
    debug = only(d for d in v.get("names", ()) if d["place"] == dict(local=slot, projection=[]))
    arg = only(h for h in b.d.hir["parameter"] if h[4:] == (raw["body"], slot - 1))
    s = v["source"]
    if (debug and arg and not s["macros"] and not s["lowering"] and debug["name"] == name
            and debug["source"] == s and (v["user"] or debug.get("custom_input"))
            and list(arg[:2]) == s["span"] == s["callsite"] and b.d.source[slice(*arg[:2])] == name.encode()
            and only(h for h in b.d.hir["definition"] if h[4] == raw["body"]
                     and h[:2] == arg[:2] and h[-1] == name)):
        return name + " in " + c.function


def assertion(b, c, t, read):
    """The input occurs before the macro borrows and tests the result."""
    mac = macro_call(b, read)
    if not mac or mac[1] != "assert_eq":
        return
    a, z = mac[2]
    if (not a < c.written[0] < c.written[1] < z or b.d.source[a:c.written[0]].rstrip() != b"assert_eq!("
            or not b.d.source[c.written[1]:z].lstrip().startswith(b",") or b.d.source[z-1:z] != b")"):
        return
    # No source arm may be hidden behind the macro's own match and if.
    legs = [v for (owner, _), v in b.d.legs.items() if owner == b.owner and v[0] <= c.written[0]
            and c.written[1] <= v[1]]
    if (sorted(v[-1] for v in legs) != ["if", "match"] or any(v[:2] != (a, z) for v in legs)
            or not all(any(h[4] == b.owner and h[:4] + h[7:] == leg for h in b.d.hir["leg"]) for leg in legs)):
        return
    pack = only(j for j in b.kind["Assignment"] if macro_call(b, j) == mac
                and (w := b.events[j].get("aggregate")) and w["kind"] == "tuple" and w["arity"] == 2)
    if pack is None:
        return
    pair = inputs(b, pack)
    if not pair or set(pair) != {0, 1}:
        return
    left, right = (side(b, pack, k, pair[k], mac) for k in (0, 1))
    r = b.events[read]
    if (not left or not right or left[1:] != right[1:] or left[:2] != (read, "borrow")
            or right[0] == read or r["place"] != b.events[c.result]["place"] or r["kind"] != "Shared"
            or b.definition(read) != c.result or not path_to(b, c.result, read)
            or (store := issue_store(b, read)) is None or issued(b, store) != read
            or b.definition(pair[0]) != store or not path_to(b, pack, left[2])):
        return
    test = b.events[left[2]]
    if (test["type"] != "bool" or macro_call(b, left[2]) != mac or not test["successor"]
            or not checked(b, test["at"][0]) or not checked(b, test["successor"][0])):
        return
    prior = []
    for case in outcomes(b, b.events[c.result]["at"][0]):
        _, _, k, yes, _ = case
        step = decision(b, k, yes)
        if case[:2] != ("bool", True) or not step or step[0] != case or not checked(b, k):
            return
        prev = step[1][1]
        source = macro_call(b, prev)
        if (not source or source[1] != "assert_eq" or source[2][1] >= a
                or b.events[prev].get("callee") != "std::cmp::PartialEq::eq"
                or b.events[prev]["successor"] != [k, 0] or not checked(b, b.events[prev]["at"][0])):
            return
        prior.extend(step[1])
    line = "assert_eq! compares " + c.function + "’s result by immutable reference on the left."
    if all(len(seq) > 1 and seq[1] == ("", line) for seq in t.words):
        return [read, store, pack, *pair.values(), left[2], *prior]


def loop(b, c, t, read, n):
    """Check both endpoints of the arrow into the Some binding."""
    m = t.m
    if (m.role != "arrow" or m.column or m.handle or m.binding or not all(m.endpoints)
            or outcomes(b, b.events[n]["at"][0]) or not (part := payload(b, read))):
        return
    case = part[0]
    _, name, k, yes, disc = case
    step = decision(b, k, yes)
    if (name != "Some" or not step or case != step[0] or not checked(b, k) or not cycle(b, k)
            or step[1][1] != disc or not (extent := loop_for(b, step[1][0], disc))
            or b.site(disc) != c.site or b.events[disc]["input"] != dict(b.events[c.result]["place"], projection=["deref"])
            or not b.reaches(c.result, disc) or not b.reaches(c.result, read) or not path_to(b, disc, read, case)):
        return
    legs = [v for (owner, _), v in b.d.legs.items() if owner == b.owner and v[0] <= c.written[0]
            and c.written[1] <= v[1]]
    if only(legs) is None or legs[0][:4] != extent[:4] or legs[0][-1] != "else":
        return
    q = b.events[read]
    l = q["store"]["local"]
    put = issue_store(b, read)
    branch = b.blocks[yes]
    # This false edge has both checked successors and one executable edge.
    if (q["kind"] != "Shared" or q["fields"] != ["0"] or q["loan"] is not None
            or q["place"]["projection"] != ["deref", {"downcast": 1}, {"field": 0}]
            or put is None or issued(b, put) != read or b.events[put]["auto_ref"] or not includes(b, n, read)
            or b.v[l].get("pattern") != b.site(step[1][0]) or b.v[l]["source"] != b.site(read)
            or erased(b.events[c.result]["type"]) != "&std::option::Option<" + b.v[l]["ty"][1:] + ">"
            or not branch["real"] or not branch["checked"] or branch["cleanup"] or branch["end"] != [yes, 0]
            or branch["targets"] != [[q["at"][0], 0]] or not checked(b, q["at"][0])
            or branch["checked_targets"] != [*branch["targets"], [b.blocks[k]["otherwise"], 0]]):
        return
    h = m.endpoints[1]
    key = b.binding(m, h)
    if (binding(b, key, l) and b.d.columns.get(h) == key.name == b.source(read)
            and (key.start, key.stop) in b.d.tokens.get(h, ()) and m.symbols[1] == key.name):
        return [*step[1], read, put]


def proof(b, n, c, slot, seq):
    dest = parameter(b, c, slot)
    if not dest or not maker(b, c.result):
        return
    q = b.events[n]
    l = q["place"]["local"]
    _, original, adjusted, stage, move = seq
    x, z = b.site(n)["span"]
    line = written_row(b, n)
    actual = b.events[c.result]["place"]
    read = only(b.users[actual["local"]])
    if (not b.events[original]["auto_ref"] or b.site(n) != b.site(original) or b.site(adjusted) != b.site(n)
            or not all(b.rows[j]["rule"] == "C8" for j in (adjusted, stage, move))
            or not all(includes(b, n, j) for j in (n, adjusted, c.result))
            or not includes(b, adjusted, c.result) or b.events[move]["fields"] or c.args.get(slot) != move
            or not all(b.events[k]["at"][0] == q["at"][0] and written_row(b, k) == line for k in seq)
            or b.d.source[x:x+1] != b"&" or b.source(n) != "&" + b.root(l)
            or not resolved_use(b, l, [x+1, z], False) or actual["projection"] or not b.scratch(actual["local"])
            or read is None or b.events[read]["k"] != "Borrow"
            or only(k for k in b.users[l] if b.events[k]["k"] in LEND and written_row(b, k) == line) != n):
        return
    full, brief = wording(b, n, "address", dest, b.root(l))
    for t in b.lines[line]:
        if t.m.role not in ("arrow", "dot"):
            continue
        m = t.m
        hit = (t.target, [0, 1], [0, 1])
        h = m.endpoints[0]
        key = b.binding(m, h) if h else None
        if (m.line != m.end or m.line != line or m.lane or not m.hit or b.d.stroke_lanes.get(m.id)
                or not binding(b, key, l) or key.name != b.d.columns.get(h)
                or not {(key.start, key.stop), (x+1, z)} <= b.d.tokens.get(h, set())
                or not all(on_site(b, j, m) and check_path(b, j, m, "") for j in (n, adjusted, move))
                or any(head for seq1 in t.words for head, _ in seq1)
                or t.match(quote(full), quote(brief)) != hit):
            continue
        if m.role == "dot" and seen(b, n, m) == key.name and combined(b, hit):
            via = assertion(b, c, t, read)
        elif m.role == "arrow" and m.symbols[0] == key.name:
            via = loop(b, c, t, read, n)
        else:
            continue
        if via:
            yield hit, [*seq[1:], c.result, *via]


def run(b):
    if not any("immutable reborrow of &" in t.m.words[0] for t in b.target):
        return
    for n in b.kind["Borrow"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        chain = address_chain(b, n)
        if chain and (p := only(proof(b, n, *chain))):
            b.record([n], [p[0]], "explicit address reborrowed by a tested call", via=p[1])
