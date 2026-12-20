"""Unpack a two-element array or a boxed pair into existing bindings.

Follow both hidden assignments for each part and the old destination's
successful drop edge. The shared source dot states each transfer and
identifies which assignment uses its temporary. Check the two receipts
independently, along with the loss of the whole source on its stroke.
"""
from collections import defaultdict

from rv3_borrows import erased, mut_required
from rv3_contact import column, on_site, resolved_use
from rv3_link_branch_products import record
from rv3_link_destructure import landing
from rv3_link_patterns import path_to
from rv3_link_reused_fields import read
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import check_path


def participant(b, local, use, n):
    entry = only(k for k in b.kind["Parameter"] if b.events[k]["place"] == dict(local=local, projection=[]))
    if entry is None or b.events[entry]["at"] != [0, 0] or not b.v[local]["arg"]:
        return
    for t in b.participants[local]:
        m = t.m
        key = m.binding
        if (not key or not dot(b, n, m) or m.lane or not check_path(b, n, m, "")
                or (key.local, key.body, key.name) != (local, b.body, b.root(local))
                or column(b, local, m) != key.name):
            continue
        token = key.start, key.stop
        if (b.d.by_definition.get((b.body, *token)) != key or not {use, token} <= b.d.tokens[m.handle]
                or not resolved_use(b, local, list(use), True)
                or not only(h for h in b.d.hir["parameter"] if h[4:] == (b.owner, local-1)
                            and h[0] <= key.start < key.stop == h[1])):
            continue
        yield entry, t


def replacement(b, g, source, ty):
    q = b.events[g.final]
    p = q["place"]
    slot = p["local"]
    name = b.root(slot)
    if (not name or p["projection"] or b.defs[slot] != [g.final] or b.v[slot]["ty"] != ty
            or any(b.events[j]["place"]["projection"] or b.events[j]["fields"] for j in g.steps[1:])
            or any(b.events[j]["op"] != "Use" or b.events[j]["successor"] is not None
                   or b.events[j]["unsize_slice"] for j in g.steps[1::2])):
        return
    d = only(n for n in b.users[slot] if b.events[n]["k"] == "DropSite" and b.events[n]["normal"] == q["at"])
    if d is None:
        return
    old = b.events[d]
    block = b.blocks[old["at"][0]]
    normal = only(edge for edge in block["targets"] if not b.blocks[edge[0]]["cleanup"])
    actual = only(b.peers(old["at"], "RuntimeDrop", p))
    if (actual is None or old["place"] != p or not old["replace"] or not old["tracked"] or not old["drop_live"]
            or not old["glue"] or old["initialized"] != [p] or old["absent"]
            or block["end"] != old["at"] or not block["checked"] or block["checked_targets"] != block["targets"]
            or normal != q["at"] or b.pred.get(tuple(normal)) != {tuple(old["at"])}
            or not path_to(b, g.steps[3], d) or b.site(d) != b.site(g.final)):
        return
    runtime = b.events[actual]
    if runtime["cleanup"] or not runtime["glue"] or runtime["fields"] or erased(runtime["type"]) != ty:
        return
    span = tuple(b.site(g.final)["span"])
    item = only(participant(b, slot, span, g.final))
    if not item:
        return
    entry, t = item
    if (not mut_required(b, t.m, p) or not all(on_site(b, j, t.m) and check_path(b, j, t.m, "")
                                               for j in (*g.steps, d))):
        return
    hit = read(t, "", [f"Rust drops the old value in {name} before replacing it.",
                       f"{name} now holds a {ty}.", f"{name} receives the value moved from {source}."],
               [f"Old value in {name} dropped.", f"{name} holds a {ty}.",
                f"Store the value moved from {source} in {name}."])
    if hit:
        return hit, [entry, d, actual]


def losses(b, slot, at, t, labels, names, boxed):
    m = t.m
    root = m.binding.name
    line = only(s for s in b.participants[slot] if s.m.role == "line" and s.m.line == m.line
                and s.m.handle == m.handle)
    if (not line or line.m.end <= m.line or line.m.lane or line.m.binding != m.binding
            or line.m.endpoints != m.endpoints or line.m.symbols != m.symbols or not on_site(b, at, line.m)
            or column(b, slot, line.m) != root
            or not only(s for s, _ in b.d.strokes if s.id == line.m.id and s.hit
                        and s.line == m.line and s.end == line.m.end and s.words == line.m.words)):
        return
    pair = " and ".join(labels)
    loss = read(line, "", [f"{pair} were moved out.", f"You can’t use {root} as a whole."],
                [f"{pair} moved out.", f"No whole use of {root}."])
    moves = [f"Move from {s}." for s in labels]
    ex, br = [], []
    for label, name in zip(labels, names, strict=True):
        ex.extend([f"This moves {label} into a temporary.", f"The assignment to {name} uses that value."])
        br.append(f"{label} moves into a temporary for {name}.")

    def order(seq):
        if boxed:
            return [moves[0], *seq, moves[1]]
        # On the array, each move introduces its own receipt.
        half = len(seq)//2
        return [moves[0], *seq[:half], moves[1], *seq[half:]]

    transfer = read(t, "", order(ex), order(br))
    if loss and transfer:
        return [transfer, loss]


def pair(b, first, second):
    gs = first, second
    init = first.initializer
    slot = b.events[first.read]["place"]["local"]
    root = b.root(slot)
    names = [b.root(b.events[g.final]["place"]["local"]) for g in gs]
    ty = erased(b.events[first.read]["type"])
    v = b.v[slot]
    if (not root or not ty.isidentifier() or not all(names) or len({root, *names}) != 3
            or b.defs[slot] or v["copy_type"] or v["ref"] or not v["needs_drop"]
            or init[2] != init[3] or init[2] != init[8] or init[8] != init[9]
            or not path_to(b, first.read, second.read) or not path_to(b, second.read, first.steps[3])
            or not path_to(b, first.final, second.steps[3])):
        return
    boxed = v["ty"] == f"std::boxed::Box<std::boxed::Box<({ty}, {ty})>>"
    src = ("**" if boxed else "") + root
    lhs = ("({}, {})" if boxed else "[{}, {}]").format(*names)
    if ((not boxed and v["ty"] != f"[{ty}; 2]") or b.d.source[slice(*init[:2])].decode() != src
            or b.d.source[slice(*init[10:12])].decode() != lhs or b.d.source[init[11]:init[0]].strip() != b"="):
        return
    use = init[0] + (2 if boxed else 0), init[1]
    item = only(participant(b, slot, use, first.read))
    if not item:
        return
    entry, t = item
    labels, hits, via = [], [], [entry]
    for pos, g in enumerate(gs):
        ev = b.events[g.read]
        path = (["deref", "deref", dict(field=pos)] if boxed else
                [dict(constant_index=dict(offset=pos, min_length=2, from_end=False))])
        if (ev["place"] != dict(local=slot, projection=path) or ev["fields"] != ([str(pos)] if boxed else [])
                or erased(ev["type"]) != ty or not ev["repr"]["glue"] or not on_site(b, g.read, t.m)
                or not check_path(b, g.read, t.m, "")):
            return
        labels.append(root + (f".{pos}" if boxed else f"[{pos}]"))
        proof = replacement(b, g, labels[-1], ty)
        if not proof:
            return
        hits.append(proof[0])
        via.extend(proof[1])
    if both := losses(b, slot, first.read, t, labels, names, boxed):
        return both + hits, via


def unpacked_pairs(b):
    groups = defaultdict(list)
    for i in b.kind["Assignment"]:
        if g := landing(b, i):
            groups[g.initializer].append(g)
    for gs in groups.values():
        if len(gs) == 2:
            a, z = sorted(gs, key=lambda g: b.site(g.final)["span"])
            if proof := pair(b, a, z):
                record(b, [*a.steps, *z.steps], proof[0], "unpack both elements through temporary stores", proof[1])
