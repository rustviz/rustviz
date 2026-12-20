"""A captured Boolean controls a transfer of another captured field.

The subject, source and destination are in one qualified sentence
on the captured field. Prove both operands of the closure creation
and resolve the switch in its body before accepting the longer cue.
"""
from rv3_closure_moves import claims, fields, source
from rv3_link_captured_copies import origin, transfer
from rv3_link_captured_outputs import INSIDE, creation
from rv3_link_supplied_refs import moved
from rv3_observe import only
from rv3_paths import direct_outcome, outcomes, written_row
from rv3_receipts import inputs
from rv3_transfers import noncopy, using


def path(b, slot, n, cue):
    e = b.events[n]
    block = e["at"][0]
    case = only(outcomes(b, block))
    if not case or case[0] != "bool" or case[3] != block:
        return
    _, truth, head, to, _ = case
    branch = b.blocks[head]
    leg = b.blocks[to]
    if (not leg["checked"] or not leg["real"] or leg["cleanup"] or leg["checked_targets"] != leg["targets"]
            or case != direct_outcome(b, head, to) or b.pred.get((to, 0)) != {tuple(branch["end"])}):
        return
    write = only(b.defs[branch["tested"]["local"]])
    copy = using(b, write) if write is not None else None
    if copy is None:
        return
    flag = only(s for s in fields(b) if s.ty == "bool" and source(b, s, copy))
    if (not flag or flag.build != slot.build or flag.binding == slot.binding or flag.place == slot.place
            or not origin(b, flag, copy) or not transfer(b, write, copy, flag)):
        return
    test = b.site(copy)["span"]
    legs = [h for h in b.d.hir["leg"] if h[4] == b.owner and list(h[11:13]) == test]
    yes = only(h for h in legs if h[-1] == "if" and h[6] == 0)
    no = only(h for h in legs if h[-1] == "else" and h[6] == 1)
    x, y = b.site(n)["span"]
    title = f"when the captured {flag.label} is {str(truth).lower()}, "
    if not yes or len(legs) != 1+bool(no):
        return
    if truth:
        if not yes[0] <= x < y <= yes[1]:
            return
    elif no:
        if no[7:9] != yes[7:9] or not no[0] <= x < y <= no[1]:
            return
        title = "in the else branch, "
    elif not yes[8] <= x < y <= slot.span[1]:
        return
    return cue == INSIDE+title


def destination(b, slot, claim, m):
    n, i, *args = claim.events
    e, w = b.events[n], b.events[i]
    a = slot.outer
    p = slot.place
    if (not noncopy(e) or e["fields"] != [None] or not e["repr"]["glue"] or w["repr"] != e["repr"]
            or w["fields"] or w["auto_ref"] or w["unsize_slice"] or w["successor"]
            or b.site(n) != b.site(i) or b.site(n)["lowering"] or b.source(n) != slot.binding.name
            or w["type"] != e["type"] or not path(b, slot, n, claim.cue)
            or len(p["projection"]) != 1 or "field" not in p["projection"][0]):
        return
    root = only(h for h in b.d.hir["use"] if h[4] == b.owner and list(h[:2]) == b.site(n)["span"])
    key = slot.binding
    op = (inputs(a, slot.build) or {}).get(p["projection"][0]["field"])
    if (op is None or not root or root[5:7] != (key.start, key.stop) or root[-1] != key.name
            or root[:2] not in b.d.tokens[m.handle] or a.site(slot.build) != a.site(op)
            or not noncopy(a.events[op]) or a.events[op]["fields"]
            or a.events[op]["place"] != dict(local=key.local, projection=[])
            or a.events[op]["type"] != e["type"] or a.events[op]["repr"] != e["repr"]):
        return
    if any(written_row(b, j) != m.line for j in claim.events):
        return
    if claim.kind == "return":
        return (not args and claim.via is None and w["place"] == dict(local=0, projection=[])
                and not b.v[0]["copy_type"] and b.v[0]["needs_drop"])
    j = only(args)
    if claim.kind == "argument" and j is not None and claim.via is not None:
        x = b.events[j]
        c = b.events[claim.via]
        return (moved(b, i, j) and noncopy(x) and x["repr"] == e["repr"] and x["move_out"] != e["move_out"]
                and x["at"] == c["at"] and b.site(j) == b.site(claim.via) and c["successor"]
                and c["successor"] in b.blocks[x["at"][0]]["targets"])


def readings(b, slot, t):
    m = t.m
    if (b.raw["kind"] != "Closure" or b.v[1]["ref"] or slot.borrowed
            or slot.label != slot.binding.name or m.role != "dot" or m.binding != slot.binding
            or m.binding.body != b.owner or m.binding.body == b.body or m.symbols[1]
            or m.symbols[0].partition("@")[0] != m.column or not creation(slot, m)):
        return
    # Cover every alternative for this field. In particular, an
    # else-arm call cannot stand in for the other arm's return.
    pair = list(claims(b, slot, m))
    moves = {j for j in b.users[1] if b.events[j]["place"] == slot.place and b.events[j]["k"] == "Move"}
    if not moves or {c.events[0] for c in pair} != moves or len(pair) != len(moves):
        return
    results = []
    for claim in pair:
        if (claim.cue == INSIDE or claim.kind not in ("argument", "return")
                or not destination(b, slot, claim, m)):
            return
        spans = [only(j for j, part in enumerate(seq) if part == (claim.cue, words))
                 for seq, words in zip(t.words, (claim.explain, claim.brief), strict=True)]
        if spans[0] is None or spans[0] != spans[1]:
            return
        ref = (t.target, [spans[0], 1], [spans[1], 1])
        results.append((claim.events, ref, (() if claim.via is None else (claim.via,))))
    positions = {r[1][0] for _, r, _ in results}
    if len(positions) != len(pair):
        return
    for seq in t.words:
        if positions != {j for j, (cue, _) in enumerate(seq) if cue and cue != INSIDE}:
            return
        if any("move from" in text.lower() for j, (_, text) in enumerate(seq) if j not in positions):
            return
    yield from results


def placed(b, events, ref, via, binding):
    """Opt-in placement proof. No other event or occurrence may use this witness."""
    if b.raw["kind"] != "Closure" or ref[0] not in b.by_target:
        return False
    slot = only(s for s in fields(b) if s.binding == binding)
    return bool(slot and (events, ref, via) in readings(b, slot, b.by_target[ref[0]]))


def capture_arms(b):
    if b.raw["kind"] != "Closure" or b.v[1]["ref"] or not b.kind["Move"] or not b.kind["Copy"]:
        return
    for slot in fields(b):
        if slot.ty == "bool":
            continue
        for t in slot.outer.participants[slot.binding.local]:
            for events, ref, via in readings(b, slot, t):
                if not any(b.rows[i]["rule"] or b.reasons[i] for i in events):
                    b.record(events, [ref], "qualified transfer from an owned capture",
                             via=via, capture_arm=slot.binding)
