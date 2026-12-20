"""A captured place supplies a reference to the closure's own caller.

Resolve the environment operand at *every* construction of this DefId.
A move into the environment, the Ref reading it and a possible second
Ref into the return slot have separate occurrences. Only the last
write and its explicitly described reborrow and cut are read here.
"""
from dataclasses import dataclass
import re

from rv3_borrows import erased
from rv3_boundaries import edges
from rv3_captures import closure_at, field_binding
from rv3_contact import column
from rv3_link_captured import capture, creation_lane
from rv3_link_index import subscript
from rv3_link_o_projections import binding
from rv3_link_return_evidence import checked, contains, outputs, receipt, source
from rv3_link_o_redeclarations import noted
from rv3_observe import Body, only
from rv3_paths import check_path, written_row
from rv3_receipts import inputs


INSIDE = "Inside the closure, "


@dataclass(frozen=True)
class Reading:
    key: object
    output: object
    events: tuple
    citation: tuple

    def supports(self, event):
        return tuple(n for n in self.events if n != event)


def constructors(b):
    v = b.v[1]
    site = v["source"]
    span = tuple(site["span"])
    raw = b.raw["source"]
    if (not v["arg"] or not source(site) or not source(raw)
            or not span[0] == raw["span"][0] < raw["span"][1] < span[1]
            or not only(x for x in b.d.hir["closure"] if x[:2] == span)):
        return
    makers = [(owner, e) for owner, body in b.d.bodies.items()
              for e in body["events"] if closure_at(e) == b.body]
    if not makers or {owner for owner, _ in makers} != {b.owner} or b.owner == b.body:
        return
    a = Body(b.d, b.d.bodies[b.owner], b.target)
    entry = field_binding(b.d, b.raw, 0, a.body)
    if not entry or not binding(a, entry[0], entry[0].local):
        return
    prefix = ("&" if v["immutable_ref"] else "&mut ") if v["ref"] else ""
    builds = []
    for _, e in makers:
        i = only(j for j in a.peers(e["at"], "Assignment") if a.events[j] == e)
        if (i is None or a.rows[i]["lane"] != "normal" or e["place"]["projection"]
                or v["ty"] != prefix + erased(e["type"]) or e["aggregate"]["arity"] != 1
                or a.site(i) != site or not checked(a, e["at"][0])):
            return
        args = inputs(a, i)
        if not args or set(args) != {0} or a.site(args[0]) != site:
            return
        f = capture(a, i, args[0], entry)
        if not f or f.through or builds and (f.ty, f.immutable) != (builds[0].ty, builds[0].immutable):
            return
        builds.append(f)
    f = builds[0]
    modes = [r for r in b.d.hir["upvar"] if r[4] == b.body]
    mode = "Immutable" if f.immutable else "Mutable"
    if modes == ([(*span, site["line"], site["line"], b.body, 0, mode)] if f.by_ref else []):
        return builds


def attached(b, builds, t, use):
    f = builds[0]
    a, key, m = f.parent, f.binding, t.m
    h = m.handle
    if (m.role != "dot" or not m.hit or m.binding != key or m.endpoints != (h, None)
            or m.symbols[1] or m.symbols[0].partition("@")[0] != m.column
            or m.line != m.end or use[2:4] != (m.line, m.line)
            or m.lane != b.d.stroke_lanes.get(m.id, "")
            or column(a, key.local, m) != key.name or key not in b.d.declared[h]
            or not {use[:2], (key.start, key.stop)} <= b.d.tokens[h]):
        return False
    if len(builds) == 1:
        return creation_lane(f, m)
    # An or-pattern can evaluate the same guard at several entries.
    # The closure belongs to the guard's lane before the arm body.
    x, z = a.site(f.creation)["span"]
    guard = only(g for g in b.d.hir["guard"] if g[4] == a.body and g[0] <= x < z <= g[1])
    if not guard or m.lane != f"{guard[5]}.{guard[6]}":
        return False
    parts = [p for p in b.d.hir["or_part"] if p[0] == a.body and p[4:6] == guard[7:9]]
    return (len(parts) == len(builds) == len({a.events[f.creation]["at"][0] for f in builds})
            and {p[2] for p in parts} == set(range(len(builds)))
            and all(p[3] == len(builds) for p in parts)
            and any(s.role == "branch_line" and s.handle == h and s.lane == m.lane
                    and s.line <= m.line <= s.end for s, _ in a.d.strokes))


def expression(b, o, key):
    body = only(x for x in b.d.hir["body"] if x[4] == b.body)
    site = b.site(o.store)
    x, y = site["span"]
    if (not body or body[:4] != (x, y, site["line"], site["line"])
            or y != b.v[1]["source"]["span"][1] or x < b.raw["source"]["span"][1]):
        return
    use = only(u for u in b.d.hir["use"] if u[4:7] == (b.owner, key.start, key.stop)
               and x <= u[0] < u[1] <= y and u[-1] == key.name)
    if use and b.d.source[slice(*use[:2])].decode() == key.name:
        return use


def route(b, o, f, use):
    """Resolve a direct borrow, an intervening Ref or a slice lookup."""
    e = b.events[o.issue]
    l = e["place"]["local"]
    if e["fields"] == [None] and l == 1:
        if b.kind["Borrow"] == [o.issue] and len(b.blocks) == 1 and o.issue != o.store:
            return o.issue, (), None
        return
    if (not b.scratch(l) or e["place"]["projection"] != ["deref"] or e["fields"]
            or b.v[l]["ty"] != b.v[0]["ty"]):
        return
    w = only(b.defs[l])
    if w is None or not b.reaches(w, o.issue):
        return
    mid = b.events[w]
    if mid["place"] != dict(local=l, projection=[]):
        return
    if mid["op"] == "Ref":
        i = receipt(b, w)
        if (i is not None and b.kind["Borrow"] == [i, o.issue] and len(b.blocks) == 1
                and b.site(i) == b.site(o.issue) and b.events[i]["kind"] == e["kind"]
                and (b.events[i]["loan"] is None or b.events[i]["loan"] != e["loan"])
                and e["at"] == [0, mid["at"][1] + 1] and contains(b, i, o.path)
                and e["region"] != b.events[i]["region"] and len(o.path) == 3
                and b.sites[f"bb0[{o.path[1][1]}]"].get("ends_slot") == l
                and b.v[0]["immutable_ref"] == (o.cut is None)):
            return i, (i, w), None
        return
    if (mid["k"] != "CallResult" or not f.by_ref or not f.immutable or not b.v[0]["immutable_ref"]
            or mid["at"][0] != 0 or not checked(b, 0)
            or mid["successor"] != [e["at"][0], 0]
            or edges(b, mid["at"]) != [tuple(mid["successor"])]
            or b.pred.get(tuple(mid["successor"])) != {tuple(mid["at"])}):
        return
    q = subscript(b, w, nested=True)
    if (q and not q.mutable and q.op[6:8] == use[:2] and b.site(o.issue)["span"][1] == q.op[1]
            and b.source(o.issue) == "&" + q.text and b.kind["Borrow"] == [q.loan, o.issue]
            and contains(b, q.loan, o.path)):
        return q.loan, (*q.inputs(), w), q.text


def clauses(b, o, f, use, shown):
    path = route(b, o, f, use)
    if not path:
        return
    i, via, item = path
    q = b.events[i]
    base = ["deref"] if b.v[1]["ref"] else []
    field = base + [{"field": 0}, "deref"]
    if (q["place"] != dict(local=1, projection=field) or q["fields"] != [None]
            or f.immutable != (q["kind"] == "Shared") or f.immutable != b.v[0]["immutable_ref"]
            or b.v[1]["immutable_ref"] and not f.immutable):
        return
    name = f.binding.name
    kind = "immutable" if f.immutable else "mutable"
    ref = "&" if f.immutable else "&mut "
    if f.by_ref:
        label = "the captured " + shown
        if (b.v[q["store"]["local"]]["ty"] != ref + f.ty
                or not item and b.source(i).split() != (ref + name).split()):
            return
    else:
        label = "the value behind the captured " + shown
        v = f.parent.v[f.binding.local]
        if not v["ref"] or f.ty != b.v[0]["ty"] or b.source(i) != name:
            return
    if item:
        final = ("", f"The closure returns an immutable reborrow of {item}.")
        return via, [
            [(INSIDE, f"Rust borrows {label} immutably for {item}."),
             (INSIDE, f"Rust uses a temporary immutable reference to access {item}."), final],
            [(INSIDE, f"immutable borrow of {label} for {item}."),
             (INSIDE, f"temporary immutable reference for {item}."), final]]
    answer = [[(INSIDE, f"the {kind} borrow of {label} starts here.")],
              [(INSIDE, f"{label} borrowed ({kind}).")]]
    if not via:
        for seq in answer:
            seq.append(("", f"The closure returns this {kind} reference."))
    elif f.immutable:
        answer[0].append((INSIDE, f"Rust reborrows {label} through the temporary immutable reference."))
        answer[1].append((INSIDE, f"the temporary reborrows {label} immutably."))
        for seq in answer:
            seq.append(("", "The closure returns this immutable reborrow."))
    else:
        for seq in answer:
            seq.extend([("", "The closure returns a mutable reborrow."),
                        ("", "Tracking through the temporary ends before return.")])
    return via, answer


def citation(t, phrases):
    spans = []
    if any("On this path, " in text for text in t.m.words):
        return
    for seq, words in zip(t.words, phrases, strict=True):
        start = only(j for j in range(len(seq)) if seq[j:j+len(words)] == words)
        if start is None:
            return
        spans.append([start, len(words)])
    return (t.target, *spans)


def outer_clause(f, a, z, after):
    """Only paired outer statements can surround a closure's own return."""
    (head, left), (other, right) = a, z
    name = f.binding.name
    if head != other or head.startswith("Inside "):
        return False
    if after:
        # A separate reborrow for another argument, outside this closure.
        part = re.fullmatch(r"(\w+ in [\w:]+) receives an immutable reborrow of ([*&])" +
                            re.escape(name) + r"\.", left)
        return (not head and part and f.immutable
                and right == f"Immutable reborrow of {part[2]}{name} for {part[1]}.")
    if not head:
        if (left, right) in (
            (f"This is the last direct use of {name}.", f"Last direct use of {name}."),
            (f"This is the last direct use of the reference in {name}.", f"Last direct use of {name}."),
            ("Indirect uses count separately.", "Indirect uses count separately."),
            (f"{name} goes out of scope.", f"{name} leaves scope."),
        ):
            return True
        if (not f.by_ref and (left, right) in (
                (f"{name}’s value has moved.", f"{name} moved."),
                ("You can’t use " + name + ".", "Unusable."))):
            return True
        if (f.parent.v[f.binding.local]["ty"] == "i32"
                and (left, right) == (f"{name} now holds an i32.", f"{name} holds an i32.")):
            return True
    if not f.by_ref:
        return False
    verb = "the" if head else "The"
    how = "immutably" if f.immutable else "mutably"
    start = f"{verb} closure borrows {name} {how} and is passed to "
    if left.startswith(start):
        call = re.fullmatch(r"([\w:]+)(.*)\.", left[len(start):])
        notes = ("",) if f.immutable else ("", f" (requires mut on {name})")
        return (call and call[2] in notes and
                right == f"{call[1]} receives a closure that borrows {name} {how}{call[2]}.")
    mode = "immutable" if f.immutable else "mutable"
    end = f"{verb} {mode} borrow of {name} ends "
    if left.startswith(end):
        callee = re.fullmatch(r"when ([\w:]+) returns\.", left[len(end):])
        return callee and right == end + "on return from " + callee[1] + "."
    return False


def separate_action(t, cite, builds):
    """Reject an extra inner receipt or an unrecognized neighboring action."""
    full, brief = t.words
    if len(full) != len(brief) or cite[1] != cite[2] or len(set(full)) != len(full):
        return False
    start, size = cite[1]
    f = builds[0]
    outside = full[:start] + full[start+size:]
    heads = [h for h, w in outside if "closure borrows " in w]
    if heads:
        # A repeated guard can construct the closure once per alternative.
        # Require one matching heading per actual construction.
        if len(heads) != len(builds) or len(set(heads)) != len(heads):
            return False
        if any(h and h not in heads for h, _ in outside):
            return False
        resolved = [only(k for k, item in enumerate(builds)
                         if check_path(item.parent, item.creation, t.m, h)) for h in heads]
        if set(resolved) != set(range(len(builds))):
            return False
    elif any(h for h, _ in outside):
        return False
    return all(outer_clause(f, a, z, j >= start + size)
               for j, (a, z) in enumerate(zip(full, brief, strict=True))
               if not start <= j < start + size)


def read(b):
    if b.raw["kind"] != "Closure" or len(b.defs[0]) != 1 or not b.v[0]["ref"]:
        return
    o = only(outputs(b))
    builds = constructors(b) if o else None
    if not builds:
        return
    f = builds[0]
    use = expression(b, o, f.binding)
    if not use:
        return
    row = written_row(b, o.issue)
    readings = []
    for t in b.target:
        if t.m.line != row or not attached(b, builds, t, use):
            continue
        part, shown = noted(f.parent, t, f.binding)
        if not part or not shown:
            continue
        found = clauses(b, o, f, use, shown)
        if not found:
            continue
        via, phrases = found
        events = via + (o.issue, o.store) + ((o.cut,) if o.cut is not None else ())
        # Every step cited for this single-line closure must be here.
        # A related event cannot provide the row for a displaced kill.
        if any(written_row(b, j) != row for j in events):
            continue
        cite = citation(part, phrases)
        if cite and separate_action(part, cite, builds):
            readings.append(Reading(f.binding, o, events, cite))
    return only(readings)


def placed(b, indices, citation, via, key):
    r = read(b)
    n, = indices
    return (r and r.key == key and (n == r.output.store or n == r.output.cut
                         or n == r.output.issue and r.events[0] != n)
            and r.citation == citation and via == r.supports(n))


def assignments(b):
    if r := read(b):
        w = r.output.store
        if not b.rows[w]["rule"] and not b.reasons[w]:
            b.record([w], [r.citation], "reference delivered to the closure's caller",
                     via=r.supports(w), returned_capture=r.key)
