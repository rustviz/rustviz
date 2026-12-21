"""Fixed array patterns on a selected path.

Resolve the scrutinee, every move into the pattern and all selected
positions, including trailing positions after '..'. An arm guard
borrows its inputs before any binding takes ownership. The switch must
select this arm and the restriction must be on the correct leg.
"""
import re

from rv3_contact import column, on_site
from rv3_link_array_patterns import coordinates, history, operand, pattern, shape
from rv3_link_branch_products import condition, record
from rv3_link_guard_slots import view_pair
from rv3_link_payloads import agreement
from rv3_link_updates import dot, say
from rv3_observe import only, quote
from rv3_paths import check_path, outcomes, written_row
from rv3_transfers import arrow_phrase, noncopy, read_phrase, using


def position(b, n, w):
    e, a = b.events[n], b.events[w]
    k = a["place"]["local"]
    l = e["place"]["local"]
    parts = e["place"]["projection"]
    site = b.site(n)
    span = tuple(site["span"])
    row = written_row(b, n)
    pat = b.v[k].get("pattern")
    if (not parts or len(parts) > 2 or not noncopy(e) or not b.root(l) or not b.root(k)
            or b.body != b.owner or not b.v[k]["user"] or b.v[k]["copy_type"]
            or not b.blocks[e["at"][0]]["real"] or b.blocks[e["at"][0]]["cleanup"]
            or a["place"]["projection"] or a["fields"] or a["successor"] is not None
            or a["unsize_slice"] or a["type"] != e["type"] or b.v[k]["ty"] != e["type"]
            or a["repr"] != e["repr"] or only(b.defs[k]) != w or b.site(w) != site
            or site["span"] != site["callsite"] or site["macros"] or site["lowering"]
            or not pat or pat["span"] != pat["callsite"] or pat["macros"]
            or not only(x for x in b.d.hir["binding"] if x[:6] == (*span, row, row, b.root(k), "value"))):
        return
    prefix = parts[:-1]
    member = None
    ty = b.v[l]["ty"]
    if prefix and prefix != ["deref"]:
        member = only(e["fields"])
        idx = parts[-1]
        if (not member or not isinstance(idx, dict) or "constant_index" not in idx
                or not isinstance(parts[0], dict) or set(parts[0]) != {"field"}
                or not 0 <= parts[0]["field"] < (b.v[l].get("product_fields") or 0)):
            return
        length = idx["constant_index"]["min_length"]
    else:
        if prefix:
            if not ty.startswith("std::boxed::Box<") or not ty.endswith(">"):
                return
            ty = ty[len("std::boxed::Box<"):-1]
        array = re.fullmatch(r"\[(.+); (\d+)\]", ty)
        if not array or e["fields"] or e["type"] != array[1]:
            return
        length = int(array[2])
    offsets = coordinates(e, length)
    if not offsets:
        return
    return l, prefix, member, length, offsets[0], k, tuple(pat["span"])


def syntax(b, n, w, info):
    l, prefix, member, length, off, k, pat = info
    a, z = pat
    row = written_row(b, n)
    start, stop = b.site(n)["span"]
    if not a < start < stop < z or b.d.source[start:stop].decode() != b.root(k):
        return
    text = b.d.source[a:z].decode()
    if not text.startswith("[") or not text.endswith("]"):
        return
    slots = [part.strip() for part in text[1:-1].split(",")]
    if (not all(re.fullmatch(r"\w+|\.\.", part) for part in slots) or slots.count("..") > 1
            or ".." in slots and member or len(slots) - slots.count("..") > length
            or ".." not in slots and len(slots) != length):
        return
    positions = {}
    for j, part in enumerate(slots):
        if part in ("..", "_"):
            continue
        if part in positions:
            return
        positions[part] = j if ".." not in slots[:j] else length - len(slots) + j
    if positions.get(b.root(k)) != off:
        return
    plain = pattern(b, w, n, length, [off], member)
    test = only(h for h in b.d.hir["test"] if h[4] == b.owner and h[6:8] == pat and h[2] == h[3] == row)
    arm = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "match"
               and h[11:13] == pat and h[13] == h[14] == row)
    if sum(map(bool, (plain, test, arm))) != 1:
        return
    if plain:
        init = plain[0]
        if init[10:12] != pat or b.d.decls.get(b.d.by_definition.get((b.body, start, stop))) != init[6:10]:
            return
        if not outcomes(b, b.events[n]["at"][0]):
            # Keep straight-line patterns with their existing reader.
            if shape(b, n) and history(b, n, l, prefix, length):
                return
        return init[:2], positions, None
    if test:
        if not only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "if"
                    and h[11] <= test[0] < test[1] <= h[12]):
            return
        return test[10:12], positions, None
    group = sorted((h for h in b.d.hir["leg"] if h[4:6] == arm[4:6]), key=lambda h: h[6])
    if (not only(h for h in b.d.hir["match"] if h == arm[7:11]) or prefix
            or [h[6] for h in group] != list(range(len(group))) or len(group) not in (1, 2)):
        return
    use = only(x for x in b.d.hir["use"] if x[4] == b.owner and arm[7] < x[0] < x[1] < group[0][11])
    if (not use or b.d.source[arm[7]:use[0]].strip() != b"match"
            or b.d.source[use[1]:group[0][11]].strip() != b"{"):
        return
    guards = [h for h in b.d.hir["guard"] if h[4:6] == arm[4:6]]
    if len(group) == 1 and not guards:
        return use[:2], positions, None
    guard = only(guards)
    case = only(outcomes(b, b.events[n]["at"][0]))
    if (len(group) != 2 or not guard or guard[6] or guard[7:9] != group[0][11:13]
            or not case or case[:2] != ("bool", arm[6] == 0)):
        return
    block = b.blocks[case[2]]
    p = block["tested"]
    issue = only(b.defs[p["local"]])
    if issue is None or b.events[issue]["place"] != p or b.events[issue]["type"] != "bool":
        return
    branch = only(j for j in b.users[p["local"]] if b.events[j].get("op") == "SwitchInt"
                  and b.events[j]["at"] == block["end"])
    if (branch is None or b.definition(branch) != issue or tuple(b.site(issue)["span"]) != guard[:2]
            or b.site(issue)["macros"] or b.site(issue)["span"] != b.site(issue)["callsite"]):
        return
    views = []
    if arm[6] == 0:
        v = only(v for v in b.kind["GuardView"] if b.site(v) == b.site(n))
        pair = view_pair(b, v) if v is not None else None
        if not pair or pair[2] != guard or pair[4:] != (w, n):
            return
        views.extend([v, pair[0], pair[1]])
    return use[:2], positions, (f"{arm[5]}.{arm[6]}", issue, branch, *views)


def group(b, n, info, positions):
    l, prefix, member, length, _, _, pat = info
    row = written_row(b, n)
    moves = []
    for q in b.users[l]:
        e = b.events[q]
        if e["k"] != "Move" or written_row(b, q) != row:
            continue
        w = only(w for w in b.peers(e["at"], "Assignment") if using(b, w) == q)
        if w is None:
            return
        data = position(b, q, w)
        if (not data or data[:4] != info[:4] or data[-1] != pat or e["at"][0] != b.events[n]["at"][0]
                or positions.get(b.root(data[5])) != data[4]):
            return
        moves.append((q, w, data[4]))
    moves.sort(key=lambda r: b.events[r[0]]["at"])
    if [r[2] for r in moves] != list(positions.values()):
        return
    start = moves[0][0]
    defs = [i for i in b.defs[l] if not b.events[i]["place"]["projection"]]
    if b.v[l]["arg"]:
        defs += [i for i in b.kind["Parameter"] if b.events[i]["place"] == dict(local=l, projection=[])]
    # An earlier, unconditional pattern can have already consumed a
    # different position. Require a common origin on all incoming paths.
    previous = only(q for q in b.users[l] if b.events[q]["k"] == "Move" and b.reaches(q, start))
    if previous is not None:
        a = only(a for a in b.peers(b.events[previous]["at"], "Assignment") if using(b, a) == previous)
        prior = position(b, previous, a) if a is not None else None
        plan = prior and syntax(b, previous, a, prior)
        if (not plan or plan[2] or len(plan[1]) != 1 or prior[:4] != info[:4]
                or outcomes(b, b.events[previous]["at"][0]) or written_row(b, previous) >= row
                or prior[4] >= min(positions.values())):
            return
        moves.insert(0, (previous, a, prior[4]))
        start = previous
    origin = only(i for i in defs if b.reaches(i, start))
    if origin is None or any(not b.reaches(left[0], right[0]) for left, right in zip(moves, moves[1:])):
        return
    if any(written_row(b, q) == row for q in b.defs[l]):
        return
    return origin, moves


def restriction(b, n, m, key, name, base, slots, cue, guard):
    h = m.endpoints[0]
    group = [s for s, _ in b.d.strokes if s.hit and s.handle == h and s.line == m.line and s.end > m.line
             and (not guard or s.lane == guard[0])]
    if not group or len({(s.end, s.lane) for s in group}) != 1:
        return
    if {s.id for s in group} != {a.id for a in b.d.marks if a.hit and a.handle == h
                                and a.line == m.line and a.end > a.line and (not guard or a.lane == guard[0])}:
        return
    first = group[0]
    if (any(s.hit and s.handle == h and s.end == first.end and s.lane == first.lane and s.line != m.line
            for s, _ in b.d.strokes) or guard and first.lane != guard[0]):
        return
    labels = [f"{base}[{slot}]" for slot in slots]
    if len(labels) == 1:
        subject = labels[0]
        full = [subject + " was moved out, so you can’t use " + name + " as a whole."]
    else:
        subject = ", ".join(labels[:-1]) + (", and " if len(labels) > 2 else " and ") + labels[-1]
        full = [subject + " were moved out.", f"You can’t use {name} as a whole."]
    brief = [subject + " moved out.", f"No whole use of {name}."]
    if (len(labels) == 1 and cue and name == base == key.name
            and b.v[key.local]["arg"] and any(b.events[q]["place"] == dict(local=key.local, projection=[])
                                             and written_row(b, q) > m.line for q in b.defs[key.local])):
        restored = [subject + " was moved out.",
                    f"You can’t use {name} as a whole until {subject} is definitely initialized again."]
        short = [subject + " moved out.", f"Reading all of {name} requires reinitializing {subject}."]
        if first.words == [" ".join(restored), " ".join(short)]:
            full, brief = restored, short
    cites = []
    for s in group:
        t = only(t for t in b.participants[key.local] if t.m.id == s.id)
        if not t:
            return
        a = t.m
        if (a.role != ("branch_line" if s.lane else "line") or a.lane != s.lane
                or a.line != m.line or a.end != s.end or a.binding != key or a.handle != h
                or column(b, key.local, a, field=True) != name or a.endpoints != (h, None)
                or a.symbols != (m.symbols[0], "") or a.words != [" ".join(full), " ".join(brief)]
                or not condition(b, n, a, cue)):
            return
        # The pattern is before its arm body. Use the pattern range
        # and exact arm index of the selected guard above.
        if not (b.d.on_branch(a) if guard else on_site(b, n, a)):
            return
        hit = t.match(list(map(quote, full)), list(map(quote, brief)))
        if not hit:
            return
        cites.append(hit)
    return cites


def evidence(b, n, w, info, init, group, guard):
    l, prefix, member, _, off, k, pat = info
    goal = b.root(k)
    span = tuple(b.site(w)["span"])
    for t in b.overlays[0, l]:
        m = t.m
        if (m.role != "arrow" or m.lane or m.end != m.line or not on_site(b, n, m)
                or column(b, k, m, 1) != goal or m.symbols[1].partition("@")[0] != goal):
            continue
        src, dst = m.endpoints
        key, other = b.binding(m, src), b.binding(m, dst)
        # In a guarded pattern the same definition also names the
        # immutable view. Check the compiler pair above and require
        # the arrow to land on the separate owning local.
        binder = b.d.by_definition.get((b.body, *span))
        if guard and len(guard) > 3:
            if (not binder or binder.local != b.events[guard[3]]["place"]["local"]
                    or binder.name != goal or binder.local == k or not b.v[binder.local]["guard_ref"]):
                continue
        elif binder != other:
            continue
        if (not key or key.local != l or key.name != b.root(l) or not other or other.name != goal
                or (other.start, other.stop) != span or span not in b.d.tokens.get(dst, ())):
            continue
        part = operand(b, m, init, l, prefix, member)
        if not part:
            continue
        name, base = part
        select = f"{base}[{off}]"
        arrow = say(b, n, t, *arrow_phrase(b, n, select, goal))
        cue = agreement(t, arrow)
        if (cue in (None, "On this path, ") or not check_path(b, n, m, cue)
                or not check_path(b, w, m, cue) or bool(cue) != bool(outcomes(b, b.events[n]["at"][0]))):
            continue
        desc = read_phrase(b, n, select)
        for u in b.participants[k]:
            a = u.m
            if (not dot(b, w, a) or a.handle != dst or a.binding != other or a.symbols != (m.symbols[1], "")
                    or column(b, k, a) != goal or not check_path(b, w, a, cue)):
                continue
            arrival = say(b, w, u, quote(goal + " now holds " + desc + "."), quote(goal + " gets " + desc + "."))
            extended = not arrival and bool(guard and cue) and b.events[n]["type"] == "std::string::String"
            if extended:
                arrival = u.match([quote(goal + " now owns a String."),
                                   quote(goal + " receives the value moved from " + select + ".")],
                                  [quote(goal + " owns a String."),
                                   quote("Store the value moved from " + select + " in " + goal + ".")],
                                  context=lambda _, seq, j, size: j == 0 and seq[j][0] == cue and not seq[j+1][0])
            if agreement(u, arrival) != cue:
                continue
            losses = restriction(b, n, m, key, name, base, [r[2] for r in group], cue, guard)
            if losses:
                yield [arrow, arrival, *losses], extended


def array_arms(b):
    for w in b.kind["Assignment"]:
        n = using(b, w)
        if n is None or b.rows[n]["rule"] or b.reasons[n] or not (info := position(b, n, w)):
            continue
        plan = syntax(b, n, w, info)
        if not plan:
            continue
        init, positions, guard = plan
        trail = group(b, n, info, positions)
        if not trail:
            continue
        origin, moves = trail
        reading = only(evidence(b, n, w, info, init, moves, guard))
        if reading:
            hits, extended = reading
            via = [origin, *(q for move in moves for q in move[:2] if q not in (n, w))]
            if guard:
                via.extend(guard[1:])
            # For a direct array the binding is independently recognized
            # by the existing transfer reader, even without this loss.
            ids = [n, w] if info[1] or extended else [n]
            if w not in ids:
                via.append(w)
            record(b, ids, hits, "array element moved into a selected pattern", via)
