"""A successful call writes its result through a private RHS slot.

Distinguish a transfer of a Copy result from an ownership move. A
replacement receipt also says that the old value was dropped first.
"""
from rv3_arguments import sole
from rv3_borrows import erased, mut_required
from rv3_contact import access_name, column, on_site
from rv3_departures import routes
from rv3_destruction import verify_retained
from rv3_link_branch_products import condition
from rv3_link_call_refs import assignment
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement, returned
from rv3_link_result_fields import direct
from rv3_observe import only, quote
from rv3_replacements import plain_drop
from rv3_transfers import using
from rv3_writes import written


def assigned(b, i, j):
    e, read = b.events[i], b.events[j]
    p = e["place"]
    l = p["local"]
    if (not b.root(l) or read["k"] != "Move" or not read["move_out"]
            or read["place"]["projection"] or b.site(i)["macros"] or b.site(i) != b.site(j)):
        return
    c = returned(b, j)
    if (not c or b.events[c.result].get("callable") or c.written[2] != c.written[3]
            or b.definition(j) != c.result or sole(b, c.result) != j or not path_to(b, c.result, j)
            or b.events[c.result]["type"] != read["type"] or erased(read["type"]) != erased(e["type"])
            or b.v[read["place"]["local"]]["copy_type"] != read["copy_type"]):
        return
    if not p["projection"] and (b.v[l]["ty"] != erased(e["type"]) or b.v[l]["copy_type"] != read["copy_type"]):
        return
    edit = written(b, i)
    if (edit and edit[-1] == "assign" and edit[10:14] == c.written[:4]
            and b.site(i)["span"] == b.site(i)["callsite"]
            and only(k for k in b.defs[l] if b.events[k]["place"] == p and written(b, k) == edit) == i):
        return c


def old_value(b, c, i):
    """Identify both the replacement edge and the retained old drop."""
    p = b.events[i]["place"]
    d = only(d for d in b.kind["DropSite"] if b.events[d]["place"] == p
             and b.events[d]["normal"] == b.events[i]["at"])
    if d is None:
        return
    e = b.events[d]
    if (not e["replace"] or not e["tracked"] or not e["glue"] or not e["drop_live"]
            or p not in e["initialized"] or p in e["absent"] or b.site(d) != b.site(i)
            or not path_to(b, c.result, d) or not path_to(b, d, i)):
        return
    run = plain_drop(b, d)
    graph = {v["bb"]: v for v in b.raw["runtime_graph"]}
    if run is not None and verify_retained(b, e, b.events[run], graph) == p:
        return d, run


def phrase(b, t, i, left, right):
    def context(m, seq, start, width):
        head = seq[start][0]
        return (head != "On this path, " and not any(h for h, _ in seq[start+1:start+width])
                and condition(b, i, m, head))

    hit = t.match(left, right, context=context)
    if agreement(t, hit) is not None:
        return hit


def replacement(b, i, c, t, a, name, fn):
    event = b.events[i]
    p = event["place"]
    if event["type"] != "std::string::String" or p["projection"] or not (prior := old_value(b, c, i)):
        return
    move = phrase(b, a, c.result, "[Tt]" + quote(f"he replacement String returned by {fn} moves to {name}."),
                  "[Mm]" + quote(f"ove from {fn}’s result to {name} as a replacement."))
    path = agreement(a, move)
    if path is None:
        return
    for contract in (False, True):
        if contract and not mut_required(b, t.m, p):
            continue
        need = "requires mut on " + name
        extra, brief = (" (" + need + ")", ", " + need) if contract else ("", "")
        dot = phrase(b, t, i, [quote(f"Rust drops the old value in {name} before replacing it."),
                               quote(f"{name} now owns the replacement String moved from {fn}’s result{extra}.")],
                     ["[Oo]" + quote(f"ld value in {name} dropped."),
                      quote(f"{name} gets the replacement String from {fn} (moved{brief}).")])
        if agreement(t, dot) == path and condition(b, prior[0], t.m, path):
            return [move, dot], prior


def readings(b, i, c, t, a, name, fn, copied):
    v = b.v[b.events[c.result]["place"]["local"]]
    value = "value"
    noun = "a value"
    if copied:
        act = "received"
        if v["ref"] and v["immutable_ref"] and v["ty"].startswith("&") and not v["ty"].startswith("&mut "):
            value, noun = "immutable reference", "an immutable reference"
        left = quote(f"{name} receives the {value} returned by {fn}.")
        right = quote(f"{name} gets {fn}’s result.")
    else:
        act = "moved"
        left = "[Tt]" + quote(f"he value returned by {fn} moves to {name}.")
        right = "[Mm]" + quote(f"ove from {fn}’s result to {name}.")
    move = phrase(b, a, c.result, left, right)
    if not move:
        if not copied:
            return replacement(b, i, c, t, a, name, fn)
        return
    got = phrase(b, t, i, quote(f"{name} now holds {noun} {act} from {fn}’s result."),
                 quote(f"{name} gets {noun} from {fn} ({act})."))
    if not got and not copied:
        got = phrase(b, t, i, quote(f"{name} receives the result of {fn}."),
                     "[Ss]" + quote(f"tore the result of {fn} in {name}."))
    if got and agreement(a, move) == agreement(t, got):
        return [move, got], []


def placed(b, i, j, c):
    l = b.events[i]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.line != m.end or m.endpoints != (m.handle, None)
                or not on_site(b, i, m) or not on_site(b, c.result, m)
                or not assignment(b, i, m.binding)):
            continue
        name = access_name(b, i, m)
        if not name or name != m.column:
            continue
        # A split column can have an unsplit incoming arrow. Recover
        # the receiving leg independently from the strokes and HIR.
        scope = routes(b.d, b.raw)
        legs = {s.lane for s, _ in b.d.strokes if s.role == "branch_line" and s.lane
                and s.handle == m.handle and s.line <= m.line <= s.end
                and scope.lane(s, b.site(i)["callsite"])}
        if legs != ({m.lane} if m.lane else set()):
            continue
        for a in b.overlays[1, l]:
            ar = a.m
            if (ar.role != "arrow" or ar.endpoints != (None, m.handle) or ar.line != ar.end or ar.line != m.line
                    or ar.lane and ar.lane != m.lane
                    or not on_site(b, j, ar) or not direct(b, c, ar)
                    or column(b, l, ar, 1, field=True) != name or access_name(b, i, ar, 1) != name):
                continue
            for fn in c.names():
                proof = readings(b, i, c, t, a, name, fn, b.events[j]["copy_type"])
                if not proof:
                    continue
                # An unsplit arrow into a branch needs an explicit
                # condition on both marks, checked on both sides.
                path = agreement(a, proof[0][0])
                if ((ar.lane == m.lane or path) and condition(b, i, ar, path)
                        and condition(b, c.result, m, path)):
                    return proof


def call_writes(b):
    for i in b.kind["Assignment"]:
        j = using(b, i)
        if j is None or not (c := assigned(b, i, j)):
            continue
        ids = [c.result, j, i]
        if all(b.rows[k]["rule"] or b.reasons[k] for k in ids):
            continue
        proof = placed(b, i, j, c)
        if proof:
            hits, prior = proof
            b.record(ids, hits, "returned value assigned to a place", via=prior)
