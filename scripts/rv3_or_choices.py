"""Cross-check statements about or-patterns against HIR and borrowck MIR.

Each occurrence has its own written alternative, even though its local
is shared with the other bindings. No sentence or field is identified
by its place in the rendering.
"""
from collections import defaultdict
from rv3_contact import column, on_site, resolved_use
from rv3_literals import literal, pattern_row, staged
from rv3_link_patterns import path_to
from rv3_observe import Body, pointer_targets
from rv3_transfers import noncopy

from dataclasses import dataclass
from rv3_borrows import issue_store
from rv3_observe import only
from rv3_transfers import using


@dataclass(frozen=True)
class Choice:
    label: str
    start: int
    stop: int
    local: int
    name: str
    write: int
    read: int

    @property
    def prefix(self):
        return "With the " + self.label + " pattern, "


def choice(b, n):
    """Identify the exact written binding targeted by this MIR use."""
    e = b.events[n]
    write = only(b.peers(e["at"], "Assignment"))
    if write is None:
        return
    read = using(b, write)
    if b.events[write]["op"] == "Ref":
        read = only(i for i in b.peers(e["at"], "Borrow") if issue_store(b, i) == write)
        if read is None or not b.v[b.events[write]["place"]["local"]]["ref"]:
            return
    elif read is None or b.events[write]["type"] != b.events[read]["type"]:
        return
    if n not in (write, read):
        return
    point = b.site(write)
    dest = b.events[write]["place"]
    if (dest["projection"] or point["macros"] or point["span"] != point["callsite"]
            or b.site(read) != point):
        return
    l = dest["local"]
    v = b.v[l]
    name = only(row for row in v.get("names", ()) if row["place"] == dest)
    if not name or not v["user"] or not v.get("pattern") or v["pattern"]["macros"]:
        return
    title = name["name"]
    a, z = point["span"]
    pat = v["pattern"]["span"]
    if not pat[0] <= a < z <= pat[1]:
        return
    part = only(row for row in b.d.hir["or_part"] if row[0] == b.owner
                and pat[0] <= row[4] <= row[8] <= a < z <= row[9] <= row[5] <= pat[1])
    if not part:
        return
    owner, group, index, count, lo, hi = part[:6]
    rows = sorted(r for r in b.d.hir["or_part"] if r[:2] == (owner, group))
    ordinals = ("first", "second", "third", "fourth", "fifth", "sixth",
                "seventh", "eighth", "ninth", "tenth")
    if (not 2 <= count == len(rows) or not 0 <= index < len(ordinals)
            or any(r[2:6] != (i, count, lo, hi) or not lo <= r[8] < r[9] <= hi
                   for i, r in enumerate(rows))
            or any(p[9] > q[8] for p, q in zip(rows, rows[1:]))):
        return
    token = only((x, y) for x, y, _, _, body, _, ident in b.d.hir["definition"]
                 if body == owner and a <= x < y <= z and ident == title)
    if not token or b.d.source[slice(*token)].decode().removeprefix("r#") != title:
        return
    return Choice(ordinals[index], lo, hi, l, title, write, read)


def agrees(b, n, prefix):
    item = choice(b, n)
    if not item:
        return False
    if prefix == item.prefix:
        return True
    arm = only(row for row in b.d.hir["leg"]
               if row[4] == b.owner and row[-1] == "match"
               and row[11:13] == (item.start, item.stop))
    return bool(arm and prefix == item.prefix[:-2] + " in the "
                + b.d.source[item.start:item.stop].decode() + " arm, ")

MISROUTED = "or-pattern source and destination"


def tuple_path(event):
    fields = event.get("fields", [])
    if not fields or any(not s.isdecimal() for s in fields):
        return
    indices = tuple(map(int, fields))
    if event["place"]["projection"] == [{"field": i} for i in indices]:
        return indices


def tuple_slot(b, q, n):
    """Any intervening reads must concern disjoint tuple fields.

    A switch on the flag and a move from part of another field are
    common. Aliases, indices and downcasts do not prove disjointness.
    """
    path = tuple_path(b.events[n])
    if not path or path[0] not in q.operands:
        return

    def separate(i):
        e = b.events[i]
        other = tuple_path(e)
        if not other or other[0] == path[0] or other[0] not in q.operands:
            return False
        if e["k"] == "Copy" and e["copy_type"] and e.get("op") == "SwitchInt":
            return len(other) == 1
        return noncopy(e) and e.get("op") == "Use"

    if b._reaches(q.event, n, sibling=separate):
        return path


def tuple_readings(b):
    for i in b.kind["Assignment"]:
        c = choice(b, i)
        if not c:
            continue
        e = b.events[c.read]
        if e["k"] != "Move" or not noncopy(e):
            continue
        parent = only(b.defs[e["place"]["local"]])
        q = literal(b, parent) if parent is not None else None
        if not q or q.shape["kind"] != "tuple":
            continue
        path = tuple_slot(b, q, c.read)
        route = path and staged(b, q, path[0])
        if not route or len(path) > 2:
            continue
        first, step, member = route
        src = b.events[first]
        l = src["place"]["local"]
        if (not noncopy(src) or src["place"]["projection"] or not noncopy(b.events[member])
                or not resolved_use(b, l, b.site(first)["span"], True)
                or not b.reaches(step, member) or not b.v[l]["user"]):
            continue
        orig = b.root(l)
        if len(path) == 2 and (not b.v[l]["ty"].startswith("(")
                or path[1] >= (b.v[l].get("product_fields") or 0)):
            continue
        if len(path) == 1 and src["type"] != e["type"]:
            continue
        left = only(t for t in b.participants[l] if t.m.role == "dot"
                    and column(b, l, t.m) == orig and on_site(b, first, t.m))
        right = only(t for t in b.participants[c.local] if t.m.role == "dot"
                     and column(b, c.local, t.m) == c.name and pattern_row(b, i, t.m))
        if (not orig or not left or not right or any(not b.d.on_branch(t.m)
                or t.m.endpoints != (t.m.handle, None) or t.m.end != t.m.line
                or not t.m.hit for t in (left, right))):
            continue
        if not (c.start <= right.m.binding.start < right.m.binding.stop <= c.stop):
            continue
        yield c, (first, step, member, parent, c.read, c.write), orig, path, left, right


def assertions(b):
    for c, ids, orig, path, left, right in tuple_readings(b):
        # An irrefutable first alternative can eliminate the other
        # assignments. Require one definition and an unbroken normal
        # route from construction to that specific occurrence.
        if only(b.defs[c.local]) == c.write and path_to(b, ids[3], c.read):
            if len(path) == 2:
                yield right, ids, "unconditional field", "", (
                    f"{c.name} receives the value from {orig}.{path[1]}.",
                    f"Store the value from {orig}.{path[1]} in {c.name}.")
                continue
            yield left, ids, "unconditional input", "", (
                (f"This moves {orig} into a temporary.", f"The assignment to {c.name} uses that value."),
                f"{orig} moves into a temporary for {c.name}.")
            yield right, ids, "unconditional receipt", "", (
                f"{c.name} receives the value moved from {orig}.",
                f"Store the value moved from {orig} in {c.name}.")
            continue
        if len(path) == 1:
            text = f"{c.name} gets the value moved from {orig} into the temporary."
            yield left, ids, "source", c.prefix, (text, text)
            how = "moved from " + orig
        else:
            how = f"from {orig}.{path[1]}"
        yield right, ids, "binding", c.prefix, (
            f"{c.name} receives the value {how}.",
            f"store the value {how} in {c.name}.")


def validate(b):
    checked = defaultdict(set)
    for t, ids, side, head, bodies in assertions(b):
        for style, body in enumerate(bodies):
            seq = t.words[style]
            parts = body if isinstance(body, tuple) else (body,)
            expected = [(head, s) for s in parts]
            positions = [i for i in range(len(seq)) if seq[i:i+len(parts)] == expected]
            if (len(positions) != 1 or not t.m.hit
                    or positions[0] in checked[t.target, style]):
                b.d.flag(t.m, MISROUTED, [b.body, ids, side, head, body], style)
                continue
            checked[t.target, style].add(positions[0])
            b.d.stats["or-pattern " + side] += 1


def inspect(d):
    if not d.hir["or_part"]:
        return
    owners = {row[0] for row in d.hir["or_part"]}
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        if raw["body"] in owners and not raw["hidden_owner"]:
            validate(Body(d, raw, targets))
