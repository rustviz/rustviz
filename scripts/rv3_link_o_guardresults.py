"""Guarded enum payloads released on two separate edges.

Match the temporary borrow to the exact field assigned to the user
binding on success. The failed test can go to another occurrence of
the same variant. Its caption must identify this test, and the
physical branch must lead to the next pattern.
"""
from dataclasses import dataclass

from rv3_contact import column
from rv3_end_origins import both_exits, switch
from rv3_inventory import loc
from rv3_link_branch_ends import decision
from rv3_link_call_ends import continuous
from rv3_link_guard_slots import view_pair
from rv3_link_guards import same_edge
from rv3_link_o_boxsequence import dot
from rv3_link_o_guardvalues import established
from rv3_link_o_projections import binding
from rv3_observe import READS, only
from rv3_paths import cycle, outcomes, written_row
from rv3_transfers import payload


@dataclass(frozen=True)
class Guard:
    i: int
    owner: int
    g: tuple
    name: str
    tag: str
    part: str
    use: tuple
    failed: int
    passed: int
    yes: str
    no: str
    loop: bool
    moved: bool
    via: tuple


def checked(b, k):
    block = b.blocks[k]
    return block["checked"] and block["real"] and not block["cleanup"]


def condition(b, g, j):
    """One bare Boolean or the actual tail of the guard's block."""
    site = b.site(j)
    e = b.events[j]
    x, y = site["span"]
    text = b.source(j)
    reads = list(b.peers(e["at"], READS))
    if (not g[0] <= x < y <= g[1] or site["macros"] or site["span"] != site["callsite"]
            or e["type"] != "bool" or e["place"]["projection"] or e["successor"]
            or e["k"] != "Assignment" or (x, y) != g[:2] and not (
                only(t for t in b.d.hir["block"] if t == g[:4])
                and only(t for t in b.d.hir["tail"] if t[:2] == (x, y)))):
        return
    if e["op"] == "Use":
        n = only(reads)
        h = only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == (x, y))
        if n is None or not h:
            return
        q = b.events[n]
        l = q["place"]["local"]
        if (q["k"] != "Copy" or not q["copy_type"] or q["type"] != "bool" or q["op"] != "Use"
                or q["place"]["projection"] or b.v[l]["ty"] != "bool" or b.site(n) != site
                or b.root(l) != text or h[-1] != text or b.v[l]["source"]["span"] != list(h[5:7])):
            return
        return text+" is true", text+" is false", reads
    op = {"Gt": b">", "Lt": b"<", "Le": b"<="}.get(e.get("operator"))
    expr = only(t for t in b.d.hir["operation"] if t[4] == b.owner and t[:2] == (x, y))
    if (not expr or expr[-1] != "binary" or not op or e["op"] != "Operator"
            or b.d.source[expr[7]:expr[10]].strip() != op
            or not x == expr[6] < expr[7] < expr[10] < expr[11] == y
            or expr[2:4] != g[2:4]):
        return
    literal = only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:4] == expr[10:14])
    if (sorted(b.events[r]["ordinal"] for r in reads) != ([0] if literal else [0, 1])
            or any(b.events[r]["op"] != "Operator" or b.site(r) != site
                   or not b.events[r]["copy_type"] or b.events[r]["k"] != "Move"
                   or not b.events[r]["move_out"] or b.events[r]["place"]["projection"]
                   or b.definition(r) is None for r in reads)):
        return
    return text, f"({text}) is false", reads


def resolve(b, view):
    pair = view_pair(b, view)
    if not pair or not (arm := established(b, pair)):
        return
    i, a, g, name, put, read = pair
    q = b.events[i]
    owner = q["place"]["local"]
    projection = payload(b, i)
    ends = both_exits(b, i, g)
    if (not projection or not ends or g[2] != g[3] or g[2:4] != g[9:11]
            or not b.root(owner) or b.events[a]["op"] != "Ref"
            or any(not same_edge(b, i, j) or not continuous(b, i, j) for j in ends)
            or {j for j in b.kind["LoanEnd"] if b.events[j]["loan"] == q["loan"]
                and not b.events[j]["imaginary"]} != set(ends)):
        return
    case, offset, v, field, rest = projection
    _, tag, head, entry, disc = case
    tested = decision(b, head, entry)
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and list(h[:2]) == b.site(disc)["span"])
    pattern = b.d.source[g[7]:g[8]].decode()
    ty = b.v[owner]["ty"]
    if (offset or rest or q["place"]["projection"] != [dict(downcast=v["index"]), dict(field=field)]
            or v["name"] != tag or not tested or tested[0] != case or tested[1][1] != disc
            or b.events[disc]["input"] != dict(local=owner, projection=[])
            or not use or use[-1] != b.root(owner) or b.source(disc) != use[-1]
            or b.site(disc)["macros"] or b.site(disc)["span"] != b.site(disc)["callsite"]
            or not arm[4] < use[0] < use[1] < g[7] or b.d.source[arm[4]:use[0]].strip() != b"match"
            or b.d.source[use[1]:g[7]].strip() != b"{"):
        return
    if tag == "Some" and pattern == f"Some({name})":
        inner = b.v[b.events[put]["place"]["local"]]["ty"]
        if (ty != f"std::option::Option<{inner}>" or field or v["arity"] != 1
                or v["index"] != 1 or q["fields"] != ["0"]):
            return
        part = "the String in " if inner == "std::string::String" else "the Some part of "
    elif (pattern == f"{ty}::{tag} {{ {name}, .. }}" and q["fields"] == [name]
          and 0 <= field < v["arity"] and v["parts"][field:field+1] == [q["place"]]):
        part = f"{name} in the {tag} variant of "
    else:
        return
    failed = only(n for n in ends if switch(b, n))
    passed = only(n for n in ends if not switch(b, n))
    if failed is None or passed is None:
        return
    e, later = b.events[failed], b.events[passed]
    k, fk, pk = e["at"][0], e["successor"][0], later["at"][0]
    cut = b.blocks[k]
    entry_block = b.blocks[entry]
    first = q["at"][0]
    yes, no = decision(b, k, pk), decision(b, k, fk)
    if (not yes or not no or yes[1] != no[1] or yes[0][:2] != ("bool", True)
            or no[0][:2] != ("bool", False) or not all(checked(b, j) for j in (head, entry, first, k, fk, pk))
            or any(b.blocks[j]["targets"] != b.blocks[j]["checked_targets"] for j in (head, first, k, pk))
            or cut["switch"] != [["0", fk]] or cut["otherwise"] != pk or cut["targets"] != [[fk, 0], [pk, 0]]
            or cut["end"] != e["at"] or b.site(failed)["span"] != list(g[:2])
            or b.site(passed)["span"] != [g[1]-1, g[1]] or b.site(yes[1][0]) != b.site(failed)
            or b.pred[fk, 0] != {tuple(e["at"])} or b.events[put]["at"][0] != pk
            or later["successor"][1] >= b.events[put]["at"][1] or b.events[put]["at"] != b.events[read]["at"]
            or not all(written_row(b, n) == g[2] for n in (i, view, a, failed, passed, put, read))
            or any(b.site(n)["macros"] or b.site(n)["span"] != b.site(n)["callsite"] for n in ends)):
        return
    # A real failure enters the next pattern or a wildcard. The
    # imaginary target on entry is never a successful guard test.
    fall = b.blocks[fk]
    to = only(fall["targets"])
    other = b.d.legs.get((b.owner, f"{g[5]}.{g[6]+1}"))
    if (not to or not checked(b, to[0]) or to[1] or not other or other[-1] != "match"
            or arm[4:8] != other[4:8] or arm[1] > other[8]
            or entry_block["targets"] != [[first, 0]] or entry_block["checked_targets"] != [[first, 0], to]
            or b.pred[first, 0] != {tuple(entry_block["end"])}):
        return
    before = b.sites[loc(fall["end"])]["span"]
    next_site = b.sites[loc(to)]["callsite"]
    if b.d.source[other[8]:other[9]] == b"_":
        if (before != list(g[7:9]) or fall["checked_targets"] != [to, to]
                or not other[0] <= next_site[0] < next_site[1] <= other[1]):
            return
    elif (before != list(g[:2]) or fall["checked_targets"] != [to] or next_site != list(other[8:10])
          or not b.d.source[other[8]:other[9]].decode().startswith(("Some(", f"{ty}::{tag} {{ "))):
        return
    if not (test := condition(b, g, yes[1][1])):
        return
    repeated = bool(cycle(b, k))
    loops = [h for h in b.d.hir["cycle"] if h[4] == b.owner and h[0] <= arm[4] < arm[5] <= h[1]]
    if len(loops) != int(repeated) or (not repeated and outcomes(b, first) != [case]):
        return
    return Guard(i, owner, g, name, tag, part, use, failed, passed, test[0], test[1], repeated,
                 b.events[read]["k"] == "Move", (a, view, put, read, *tested[1], *yes[1], *test[2]))


def note(b, z):
    """On a repeated binding's header, verify each written declaration."""
    x, y = b.site(z.i)["span"]
    columns = [h for h, keys in b.d.declared.items()
               if len(keys) > 1 and any(k.body == b.body and k.local == b.events[z.via[2]]["place"]["local"]
                                        and (k.start, k.stop) == (x, y) for k in keys)]
    if not columns:
        return [], []
    handle = only(columns)
    h = only(m for m in b.d.marks if m.role == "header" and m.handle == handle)
    if not h or not h.hit or h.column != z.name or b.d.columns.get(handle) != z.name:
        return
    keys = sorted(b.d.declared[handle], key=lambda k: k.start)
    if (len({k.line for k in keys}) != len(keys)
            or any(k.name != z.name or k.body != b.body or (k.start, k.stop) not in b.d.tokens[handle]
                   or b.v[k.local]["source"]["span"] != [k.start, k.stop]
                   or b.v[k.local]["source"]["line"] != k.line
                   or not binding(b, k, k.local, guard=True) for k in keys)):
        return
    if h.words == [" ".join(f"{z.name} on L{k.line} is immutable." for k in keys)]*2:
        return [("", f"{z.name} was declared on L{z.g[2]}.")], [("", f"{z.name} from L{z.g[2]}.")]
    if h.words == [" ".join(f"{z.name}(L{k.line}) is immutable." for k in keys)]*2:
        word = f"In this guard, {z.name} refers to {z.name}(L{z.g[2]})."
        return [("", word)], [("", word)]


def captions(b, z):
    suffix = note(b, z)
    if not suffix:
        return
    label = b.root(z.owner)
    src = z.part + label
    begin = f"On each pass where matching {z.tag}, " if z.loop else f"In the {z.tag} arm, "
    lead = ("On each pass where " if z.loop else "When ") + f"matching {z.tag} and "
    passed = lead + z.yes + ", "
    failed = lead + z.no + ", "
    start = [(begin, f"the guard’s immutable borrow of {src} for {z.name} prevents reassignment."),
             (begin, f"the guard borrows {src} immutably for {z.name}, preventing reassignment.")]
    end = [f"the immutable borrow of {src} ends here.", f"the immutable borrow of {src} ends."]
    split = f"The immutable borrow of {src} ends when {z.no} and continues when {z.yes}."
    result = []
    for with_start in (True, False):
        good = [[(passed, words)] for words in end]
        if z.moved:
            good[0].append((passed, f"moving {src} out means you can’t use {label} as a whole."))
            good[1].extend([(passed, f"{src} moved out."), ("", f"You can’t use {label} as a whole.")])
        if with_start:
            for seq, first, extra in zip(good, start, suffix, strict=True):
                seq.insert(0, first)
                seq.extend(extra)
        begin_dot = []
        good_dot = []
        fail_dot = []
        for t in b.lines[z.g[2]]:
            m = t.m
            if (not binding(b, m.binding, z.owner) or (m.binding.start, m.binding.stop) != z.use[5:7]
                    or z.use[:2] not in b.d.tokens.get(m.handle, ()) or not dot(b.d, m)
                    or column(b, z.owner, m) != label or not b.d.on_branch(m)
                    or b.d.stroke_lanes.get(m.id, "") != m.lane):
                continue
            if not m.lane and t.words == [[first, *extra] for first, extra in zip(start, suffix, strict=True)]:
                begin_dot.append(t)
            if m.lane == f"{z.g[5]}.{z.g[6]}" and t.words == good:
                good_dot.append(t)
            if (m.lane == f"{z.g[5]}.{z.g[6]+1}"
                    and t.words in ([[(failed, w)] for w in end], [[("", split)], [("", split)]])):
                fail_dot.append(t)
        yes, no = only(good_dot), only(fail_dot)
        init = yes if with_start else only(begin_dot)
        if not yes or not no or not init or len({t.m.handle for t in (yes, no, init)}) != 1:
            continue
        def cite(t, j):
            return t.target, [j, 1], [j, 1]
        result.append((cite(init, 0), cite(no, 0), cite(yes, int(with_start))))
    return only(result)


def run(b):
    for v in b.kind["GuardView"]:
        z = resolve(b, v)
        if not z or not (hits := captions(b, z)):
            continue
        events = (z.i, z.failed, z.passed)
        for index, n in enumerate(events):
            if b.rows[n]["rule"] or b.reasons[n]:
                continue
            citations = [hits[0]] if not index else [hits[0], hits[index]]
            b.record([n], citations, "guard borrows the selected variant field until its actual outcome",
                     via=(*z.via, *(other for other in events if other != n)))
