"""The integer read through a closure parameter before an integer cast.

A single Copy expression can have a temporary input to Cast. The
conversion is a distinct operation. Only link the read and its scratch
destination, both at the written dereference.
"""
from rv3_arguments import sole
from rv3_contact import action, resolved_use
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import READS, only, quote
from rv3_paths import check_path
from rv3_transfers import using


def integer(b, n):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    depth = len(p["projection"])
    v = b.v[l]
    name = b.root(l)
    plain = dict(local=l, projection=[])
    if (not name or not v["arg"] or l != 2 or not v["immutable_ref"] or not v["copy_type"]
            or v["guard_ref"] or b.defs[l] or v["ty"] != "&" * depth + "i32"
            or depth not in (1, 2) or p["projection"] != ["deref"] * depth or e["fields"]
            or e["type"] != "i32" or not e["copy_type"] or e["move_out"] or e["ordinal"] != 0 or e["op"] != "Use"):
        return
    arg = only(q for q in b.kind["Parameter"] if b.events[q]["place"] == plain)
    at = e["at"]
    i = only(b.peers(at, "Assignment"))
    end = only(b.peers(at, "ReferenceLastUse", plain))
    exit_ = only(b.peers(at, "CallerBoundary", plain))
    if (None in (arg, i, end, exit_) or not b.reaches(arg, n) or b.events[end]["also_defines"]
            or b.events[exit_]["imaginary"] or b.events[exit_]["successor"] != [at[0], at[1]+1]):
        return
    w = b.events[i]
    temp = w["place"]["local"]
    j = sole(b, i, READS)
    if (w["op"] != "Use" or w["fields"] or w["successor"] is not None or not w["repr"]["plain"]
            or not b.scratch(temp) or w["place"]["projection"] or using(b, i) != n
            or not w["type"] == e["type"] == b.v[temp]["ty"] or j is None or b.definition(j) != i):
        return
    sent = b.events[j]
    k = only(b.peers(sent["at"], "Assignment"))
    if (k is None or sent["at"] != b.events[exit_]["successor"] or sent["k"] != "Move"
            or not sent["move_out"] or not sent["copy_type"] or sent["fields"] or sent["ordinal"] != 0
            or sent["op"] != "Cast" or sent["type"] != e["type"] or sent["place"] != w["place"]):
        return
    cast = b.events[k]
    dest = cast["place"]["local"]
    site = b.site(n)
    outside = b.site(k)
    x, y = site["span"]
    a, z = outside["span"]
    label = "*" * depth + name
    if (cast["op"] != "Cast" or cast["unsize_slice"] or cast["fields"] or cast["place"]["projection"]
            or cast["type"] != "usize" or b.v[dest]["ty"] != cast["type"] or cast["successor"] is not None
            or dest and not b.scratch(dest) or only(b.peers(sent["at"], READS)) != j
            or not all(b.site(q) == site for q in (i, end, exit_)) or b.site(j) != outside
            or not a == x < y < z or site["line"] != outside["line"]
            or any(s["macros"] or s["lowering"] or s["span"] != s["callsite"] for s in (site, outside))
            or b.source(n) != label or b.source(k) != label + " as " + cast["type"]
            or not resolved_use(b, l, [x + depth, y], True)):
        return
    return l, label, i, arg, end, exit_, j, k


def captions(b, n, l, label, i, arg, end, exit_, j, k):
    name = b.root(l)
    use = b.site(n)["span"]
    begin = b.v[l]["pattern"]
    if not begin or begin["macros"] or begin["span"] != begin["callsite"]:
        return
    param = only(h for h in b.d.hir["parameter"] if h[4:] == (b.body, 0))
    if (not param or list(param[:2]) != begin["span"]
            or not only(h for h in b.d.hir["closure"] if h[0] < param[0] < param[1] <= use[0]
                        and b.site(k)["span"][1] <= h[1])):
        return
    for t in b.participants[l]:
        m = t.m
        key = m.binding
        token = (use[0] + label.count("*"), use[1])
        if (not key or key.body != b.body or key.local != l or key.name != name
                or m.symbols[0].partition("@")[0] != name or m.symbols[1] or m.column != name
                or (key.start, key.stop) != param[:2] or not anchored(b, m) or b.d.chosen.get(m.handle) != key
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or not only(q for q in b.d.hir["use"] if q[4] == b.owner and q[:2] == token
                            and q[5:7] == param[:2] and q[-1] == name)
                or token not in b.d.tokens[m.handle] or m.lane or b.d.stroke_lanes.get(m.id, "")
                or not all(dot(b, q, m) for q in (n, i, end, exit_, j, k))
                or not check_path(b, n, m, "")):
            continue
        left = [f"This copies the value in {label}.", f"This is the last direct use of the caller’s reference in {name}."]
        right = [f"Copy from {label}.", f"Last direct use of parameter {name}."]
        if m.line == param[2]:
            left.insert(0, f"{name} receives an immutable reference from the caller.")
            right.insert(0, f"{name} receives an immutable reference.")
        elif b.events[k]["place"]["local"] == 0:
            left.append(f"This converts a copy of {label} to usize for the return value.")
            right.append(f"Convert a copy of {label} to usize for the return value.")
        else:
            continue
        if action(b,t,key).words == [[("", word) for word in seq] for seq in (left, right)]:
            hit = t.match(list(map(quote, left)), list(map(quote, right)))
            if hit:
                yield hit


def closure_integers(b):
    if b.raw["kind"] != "Closure" or b.body == b.owner:
        return
    for n in b.kind["Copy"]:
        if b.rows[n]["rule"] or b.reasons[n] or not (data := integer(b, n)):
            continue
        i = data[2]
        if not b.rows[i]["rule"] and not b.reasons[i] and (hit := only(captions(b, n, *data))):
            b.record([n, i], [hit], "integer copied through a closure parameter for a cast", via=data[3:])
