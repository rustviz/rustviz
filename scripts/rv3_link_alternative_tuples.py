"""Moves into a tuple matched by two Boolean alternatives.

A source is lost before the switch. Each extraction has its own
alternative, projection and receipt, even if the two assignments
share a local. Do not infer the construction of the entire tuple.
"""
from collections import defaultdict

from rv3_contact import on_site
from rv3_link_alternative_bindings import exact
from rv3_link_conditional_moves import moves
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored
from rv3_link_reused_fields import read
from rv3_literals import literal, location, pattern_row, staged
from rv3_observe import only
from rv3_or_choices import tuple_path, tuple_readings
from rv3_paths import outcomes
from rv3_transfers import tuple_fields


def selector(b, q, branches):
    """First field of this scrutinee, then the unique switch on it."""
    i = q.event
    expected = ", ".join(b.events[q.operands[p]]["type"] for p in range(3))
    if (b.events[i]["type"] != "("+expected+")" or b.v[q.local].get("product_fields") != 3
            or not all(b.site(n) == b.site(i) for n in q.operands.values())):
        return
    flag = staged(b, q, 0)
    test = only(n for n in b.users[q.local] if b.events[n]["k"] == "Copy")
    if not flag or test is None or not b.reaches(i, test) or not path_to(b, i, test):
        return
    e = b.events[test]
    k = e["at"][0]
    switch = b.blocks[k]
    if (tuple_path(e) != (0,) or e["op"] != "SwitchInt" or e["at"] != switch["end"]
            or not e["copy_type"] or e["move_out"] or switch.get("tested") != e["place"]
            or switch["targets"] != switch["checked_targets"] or switch.get("invalid")
            or len(switch["targets"]) != 2 or not switch.get("switch")
            or not all(b.events[h]["type"] == "bool" for h in [*flag, test])
            or b.events[flag[0]]["k"] != "Copy" or not b.events[flag[2]]["copy_type"]
            or b.events[flag[2]]["k"] != "Move" or not b.events[flag[2]]["move_out"]):
        return
    arms = only(r for r in b.d.hir["leg"] if r[4] == b.owner and r[-1] == "match"
                and r[11:13] == (branches[0][0].start, branches[0][0].stop))
    x, y = b.site(i)["span"]
    if (not arms or arms[6] or not arms[7] < x < y < arms[11]
            or b.d.source[arms[7]:x].strip() != b"match" or b.d.source[y:arms[11]].strip() != b"{"
            or b.site(test)["span"] != [arms[7], y] or b.site(i) != b.v[q.local]["source"]):
        return
    zero, one = (p for p, _ in switch["targets"])
    if zero == one or switch["switch"] != [["0", zero]] or switch["otherwise"] != one:
        return
    rows = sorted(r for r in b.d.hir["or_part"] if r[0] == b.owner and r[4:6] == arms[11:13])
    if len(rows) != 2:
        return
    names = set()
    selected = set()
    for part, label in zip(rows, ("first", "second"), strict=True):
        here = sorted((r for r in branches if r[0].label == label), key=lambda r:r[3])
        if len(here) != 2 or [r[3][0] for r in here] != [1, 2]:
            return
        names.update(r[0].name for r in here)
        segments = []
        leg = None
        for c, _, _, path, _, _ in here:
            if path[1:] not in ((), (0,)):
                return
            segments.append(c.name if len(path) == 1 else f"({c.name}, _)")
            case = only(outcomes(b, b.events[c.read]["at"][0]))
            if (not case or case[2] != k or leg is not None and case[3] != leg or not path_to(b, i, c.read, case)
                    or (c.start, c.stop) != arms[11:13] or b.site(c.write)["lowering"]
                    or not only(r for r in b.d.hir["binding"] if r[:2] == tuple(b.site(c.write)["span"])
                                and r[4:6] == (c.name, "value"))):
                return
            leg = case[3]
        selected.add(leg)
        value = b.d.source[part[8]:part[9]].decode()
        word = "true" if leg == one else "false" if leg == zero else ""
        if not word or value != f"({word}, {segments[0]}, {segments[1]})":
            return
    if len(names) == 2 and selected == {zero, one}:
        return [*flag, test]


def source(b, routes):
    """Loss now, with an individual offer for each whole transfer."""
    _, ids, orig, path, left, _ = routes[0]
    loss = only(moves(b, ids[1]))
    if (not loss or loss[0] != ids[0] or loss[1] != left or loss[2] != orig or loss[3]
            or loss[4][1:] != ([0, 2], [0, 2]) or not anchored(b, left.m) or left.m.lane or left.m.symbols[0].partition("@")[0] != orig
            or tuple(b.site(ids[0])["span"]) not in b.d.tokens[left.m.handle]):
        return
    hits = [loss[4]]
    for c, steps, name, fields, mark, _ in routes:
        if (steps[:4] != ids[:4] or mark != left or name != orig or fields[0] != path[0]
                or not on_site(b, steps[2], left.m) or not path_to(b, steps[1], steps[2])):
            return
        if len(fields) == 1:
            text = f"{c.name} gets the value moved from {orig} into the temporary."
            hit = exact(left, c.prefix, text, text)
            if not hit:
                return
            hits.append(hit)
    if len(hits) < 2:
        return
    ty = b.events[ids[0]]["type"]
    if ty != "std::string::String" and not tuple_fields(ty):
        return
    term = "This tuple isn’t Copy." if tuple_fields(ty) else "This String value isn’t Copy."
    size = len(hits) + 1
    for j, (seq, tail) in enumerate(zip(left.words, (term, f"{orig} has a non-Copy type."), strict=True), 1):
        if ({hit[j][0] for hit in hits[1:]} != set(range(2, size))
                or seq[size:] not in ([], [("", tail)])):
            return
    return hits


def delivered(b, q, entry):
    c, ids, orig, path, _, right = entry
    start, _, _, _, n, w = ids
    m = right.m
    s = b.site(w)
    if (m.column != c.name or m.symbols[0].partition("@")[0] != c.name or m.symbols[1] or m.lane
            or not anchored(b, m) or tuple(s["span"]) not in b.d.tokens[m.handle]
            or not b.events[n]["type"] == b.events[w]["type"] == b.v[c.local]["ty"]
            or b.v[c.local]["copy_type"] or b.v[c.local]["ref"] or b.events[w]["fields"]):
        return
    field = ("the second field", "the third field")[path[0]-1]
    if len(path) == 2:
        pair = tuple_fields(b.events[start]["type"])
        if not pair or pair[0] != b.events[n]["type"]:
            return
        what = f"the value from {orig}.0"
        field = "the first field of " + field
    else:
        what = "the value moved from " + orig
    got = exact(right, c.prefix, f"{c.name} receives {what}.", f"store {what} in {c.name}.")
    if not got:
        return
    pos = int(c.label == "second")
    if not any(t.m.binding and t.m.binding.local == q.local for t in b.participants[q.local]):
        title = b.d.source[c.start:c.stop].decode()
        cue = c.prefix[:-2] + f" in the {title} arm, "
        phrase = f"move from {field} of a temporary tuple."
        mark = exact(right, cue, phrase, phrase)
        if (mark and all(mark[j][0] == 2*pos and got[j][0] == 2*pos+1 for j in (1, 2))
                and not any(prefix for seq in right.words for prefix, _ in seq[4:])):
            return [mark, got]
        return
    if (any(got[j][0] != pos for j in (1, 2))
            or any(prefix for seq in right.words for prefix, _ in seq[2:])):
        return
    tmp = only(t for t in b.participants[q.local] if location(b, t, q.local) and pattern_row(b, n, t.m))
    if (not tmp or tmp.m.lane or not tmp.m.hit or tmp.m.endpoints != (tmp.m.handle, None)
            or [tmp.m.binding.start, tmp.m.binding.stop] != b.site(q.event)["span"]):
        return
    text = f"{field} of this temporary moved out."
    loss = exact(tmp, c.prefix, text, text)
    if not loss:
        return
    offset = 4*pos + 2*(path[0]-1)
    for j, seq in enumerate(tmp.words, 1):
        if (len(seq) != 8 or loss[j][0] != offset
                or seq[offset+1] != ("", "You can’t use the whole temporary.")):
            return
    move = f"move from {field} of a temporary tuple to {c.name}."
    arrow = only(hit for t in b.overlays[0, q.local] if location(b, t, q.local, 0)
                 and t.m.hit and not t.m.lane and pattern_row(b, n, t.m)
                 and not t.m.column and t.m.handle is None and not t.m.binding
                 and t.m.endpoints == (tmp.m.handle, m.handle)
                 and t.m.symbols == (tmp.m.symbols[0], m.symbols[0])
                 and (hit := read(t, c.prefix, [move], [move])))
    if arrow:
        return [arrow, got, (loss[0], [offset, 2], [offset, 2])]


def proofs(b):
    if b.body != b.owner or not any(r[0] == b.owner for r in b.d.hir["or_part"]):
        return
    groups = defaultdict(list)
    for r in tuple_readings(b):
        groups[r[1][3]].append(r)
    for i, branches in groups.items():
        q = literal(b, i)
        if (not q or q.shape["arity"] != 3 or q.shape["constants"] or len(branches) != 4
                or not (checks := selector(b, q, branches))):
            continue
        pairs = [[r for r in branches if r[3][0] == pos] for pos in (1, 2)]
        locals_ = {r[0].local for r in branches}
        if (len(locals_) != 2 or any({r[0].local for r in pair} != locals_ for pair in pairs)
                or any(set(b.defs[l]) != {c.write for c, *_ in branches if c.local == l} for l in locals_)
                or not all(b.v[c.local]["source"] == b.site(c.write)
                           for c, *_ in branches if c.label == "first")):
            continue
        offers = [source(b, pair) for pair in pairs]
        receipts = {r[0]: delivered(b, q, r) for r in branches}
        if not all(offers) or not all(receipts.values()):
            continue
        for pair, offer in zip(pairs, offers, strict=True):
            ids = list(pair[0][1][:3])
            via = [i, *checks]
            extracts = [n for c, *_ in pair for n in (c.read, c.write)]
            hits = [hit for c, *_ in pair for hit in receipts[c]]
            for c, *_ in pair:
                these = [c.read, c.write]
                other = [n for n in extracts if n not in these]
                yield these, offer + receipts[c], via + ids + other
            yield ids, offer + hits, via + extracts


def alternative_tuples(b):
    for ids, hits, via in proofs(b):
        if not any(b.rows[n]["rule"] or b.reasons[n] for n in ids):
            b.record(ids, hits, "tuple move resolved on each written alternative", via=via)
