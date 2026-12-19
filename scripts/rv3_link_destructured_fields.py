"""Fields of an existing product assigned through hidden pattern bindings."""
from rv3_borrows import mut_required
from rv3_contact import anchors, column, field_at, resolved_use
from rv3_link_branch_products import continues, record
from rv3_link_destructure import deliveries, landing, ordered
from rv3_link_payloads import agreement
from rv3_link_updates import dot, say
from rv3_observe import only, quote
from rv3_paths import written_row


def use(b, m, span):
    key = m.binding
    return (key and b.d.by_definition.get((b.body, key.start, key.stop)) == key
            and {span, (key.start, key.stop)} <= b.d.tokens.get(m.handle, set())
            and resolved_use(b, key.local, list(span), True)
            and only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == span
                     and h[5:7] == (key.start, key.stop) and h[-1] == key.name))


def index(b, g):
    e = b.events[g.read]
    p = e["place"]
    l = p["local"]
    proj = p["projection"]
    size = b.v[l].get("product_fields")
    if (not b.root(l) or not size or len(proj) != 1 or not isinstance(proj[0], dict)
            or "field" not in proj[0] or not 0 <= proj[0]["field"] < size or not only(e["fields"])
            or g.initializer[2] != g.initializer[3] or g.initializer[2] != written_row(b, g.read)
            or any(b.site(j) != b.site(g.read) or b.events[j]["repr"] != e["repr"]
                   or b.events[j]["fields"] or b.events[j]["place"]["projection"] for j in g.steps[1:])
            or any(b.events[j]["op"] != "Use" or b.events[j]["successor"] is not None
                   or b.events[j]["unsize_slice"] for j in g.steps[1::2])):
        return
    return proj[0]["field"]


def losses(b, g, ends, l, t, root, num):
    """The aggregate loss must account for the actual field moved."""
    n = g.read
    key = t.m.binding
    m = t.m
    if not dot(b, n, m) or not use(b, m, g.initializer[:2]):
        return
    fields = b.d.members[key]
    name = field_at(fields, (num,))
    if not name or b.events[n]["fields"] != [name]:
        return
    label = root + "." + name
    peers = [q for q in ends if q.initializer == g.initializer and b.events[q.read]["place"]["local"] == l]
    if only(p for p in peers if index(b, p) == num) != g:
        return
    size = b.v[l]["product_fields"]
    if len(peers) == size and {index(b, p) for p in peers} == set(range(size)):
        ex = [r"[Aa]ll fields moved\.", quote(f"Neither {root} nor any of its fields can be used as a value.")]
        br = ["[Aa]" + quote(f"ll fields moved out of {root}."), quote("No value left to read.")]
        hit = say(b, n, t, ex, br)
        if hit and all(not seq[j+1][0] for seq, (j, _) in zip(t.words, hit[1:], strict=True)):
            return label, hit
        return
    hit = say(b, n, t, "[Mm]" + quote(f"oving {label} out means you can’t use {root} as a whole."),
              [quote(f"{label} moved out."), quote(f"You can’t use {root} as a whole.")])
    if hit and not t.words[1][hit[2][0]+1][0]:
        return label, hit


def transfers(b, g, ends, l, root, label, loss):
    cue = agreement(root, loss)
    for t in b.participants[l]:
        m = t.m
        if (not dot(b, g.read, m) or column(b, l, m, field=True) != label
                or m.binding != root.m.binding or m.lane != root.m.lane):
            continue
        line = "[Mm]" + quote(f"ove from {label}.")
        moved = say(b, g.read, t, line, line)
        if agreement(t, moved) != cue:
            continue
        for finish, dest in deliveries(b, g):
            z = finish.m
            span = tuple(b.site(g.final)["span"])
            if (not dot(b, g.final, z) or not use(b, z, span)
                    or not mut_required(b, z, b.events[g.final]["place"])):
                continue
            held = t.match(["[Tt]" + quote(f"his moves {label} into a temporary."),
                            quote(f"The assignment to {dest} uses that value.")],
                           quote(f"{label} moves into a temporary for {dest}."))
            if (not continues(t, held, cue) or t.words[0][held[1][0]+1][0]
                    or not all(j + 1 == k for (j, _), (k, _) in zip(moved[1:], held[1:], strict=True))):
                continue
            hit = finish.match(quote(f"{dest} receives the value moved from {label}."),
                               "[Ss]" + quote(f"tore the value moved from {label} in {dest}."))
            if continues(finish, hit, cue) and ordered(b, g, ends, finish, hit):
                yield [loss, moved, held, hit]


def destructured_fields(b):
    ends = [p for i in b.kind["Assignment"] if (p := landing(b, i))]
    for g in ends:
        num = index(b, g)
        if num is None:
            continue
        l = b.events[g.read]["place"]["local"]
        for t, root in anchors(b, l):
            effect = losses(b, g, ends, l, t, root, num)
            refs = effect and only(transfers(b, g, ends, l, t, *effect))
            if refs:
                record(b, g.steps, refs, "named field through both temporary stores in destructuring", [])
                break
