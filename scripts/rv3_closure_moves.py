"""Match the inner use of a capture to a visible column of its creator.

An argument transfer and a later empty drop of the environment can
share one dot. The recipient, the lifetime of the captured field and
the lifetime of the original binding are three different questions.
"""
from dataclasses import dataclass
import re

from rv3_arguments import sole
from rv3_borrows import erased, issue_store
from rv3_calls import call
from rv3_captures import closure_at, field_binding
from rv3_contact import column, lane, resolved_use
from rv3_inventory import region_points
from rv3_link_captured import capture
from rv3_observe import Body, loc, only, pointer_targets
from rv3_paths import outcomes, written_row
from rv3_receipts import inputs
from rv3_results import parameter
from rv3_transfers import noncopy, using


@dataclass
class Slot:
    outer: Body
    build: int
    place: dict
    binding: object
    label: str
    ty: str
    borrowed: bool
    span: tuple

    def display(self, m):
        if self.label == self.binding.name:
            return m.column
        return m.column.split(".")[0] + "." + self.label.split(".")[-1]


def projected(outer, build, i):
    """A disjoint field can travel directly, or be borrowed and supplied
    through a private store. In both cases require the typed projection."""
    arg = outer.events[i]
    ty = erased(arg["type"])
    if noncopy(arg) or arg["k"] == "Copy" and arg["copy_type"] and not arg["move_out"]:
        return arg, ty, False
    if (arg["k"] != "Move" or not arg["move_out"] or not arg["copy_type"]
            or arg["place"]["projection"] or not ty.startswith("&") or ty.startswith("&mut ")):
        return
    stage = outer.definition(i)
    temp = outer.v[arg["place"]["local"]]
    if (stage is None or sole(outer, stage) != i or not temp["ref"] or not temp["immutable_ref"]
            or temp["ty"] != ty or arg["type"] != outer.events[stage]["type"]
            or outer.site(stage)["span"] != outer.site(build)["span"]):
        return
    n = only(outer.peers(outer.events[stage]["at"], "Borrow"))
    if n is None or issue_store(outer, n) != stage:
        return
    ref = outer.events[n]
    active = outer.raw["indexed"].get(str(ref["region"]), "")
    if (ref["kind"] == "Shared" and ref["loan"] is not None
            and tuple(outer.events[build]["at"]) in region_points(active)):
        return ref, ty[1:], True


def fields(b):
    """Use the actual aggregate operand. A disjoint field can have a
    synthesized debug label, so join on the declaration and place."""
    if b.raw["kind"] != "Closure" or not b.v[1]["arg"]:
        return
    creator = only((owner, e) for owner, raw in b.d.bodies.items()
                   for e in raw["events"] if closure_at(e) == b.body
                   and raw["blocks"][e["at"][0]]["real"] and not raw["blocks"][e["at"][0]]["cleanup"])
    if not creator or creator[0] != b.owner:
        return
    parent, aggregate = creator
    receiver = b.v[1]
    prefix = ("&" if receiver["immutable_ref"] else "&mut ") if receiver["ref"] else ""
    if (aggregate["place"]["projection"] or receiver["ty"] != prefix + erased(aggregate["type"])
            or not receiver["ref"] and receiver.get("closure") != b.body):
        return
    outer = Body(b.d, b.d.bodies[parent], b.target)
    build = only(i for i in outer.peers(aggregate["at"], "Assignment") if outer.events[i] == aggregate)
    if build is None or outer.site(build)["macros"]:
        return
    x, y = b.raw["source"]["span"]
    # In an assignment the initializer may have the LHS span in MIR.
    # The closure body entry and this unique HIR expression still
    # identify the same closure via the DefId on its aggregate.
    expr = only(h for h in b.d.hir["closure"] if h[0] <= x < y <= h[1])
    members = inputs(outer, build)
    if not expr or not members or len(members) != aggregate["aggregate"]["arity"]:
        return
    for slot, i in members.items():
        key = field_binding(b.d, b.raw, slot, parent)
        if key:
            got = capture(outer, build, i, key)
            if got and not got.through:
                yield Slot(outer, build, got.place, got.binding, got.binding.name, got.ty,
                           got.by_ref, expr[:2])
            continue
        part = projected(outer, build, i)
        if not part:
            continue
        e, ty, borrowed = part
        q = e["place"]
        if (len(q["projection"]) != 1
                or not isinstance(q["projection"][0], dict) or "field" not in q["projection"][0]
                or len(e["fields"]) != 1 or not e["fields"][0]):
            continue
        path = (["deref"] if receiver["ref"] else []) + [dict(field=slot)]
        cell = dict(local=1, projection=path + (["deref"] if borrowed else []))
        obj = only(n for n in receiver.get("names", ()) if n["place"] == cell)
        if not obj:
            continue
        key = b.d.by_definition.get((parent, *obj["source"]["callsite"]))
        pos = q["projection"][0]["field"]
        if (key and key.local == q["local"] and key.name == outer.root(q["local"])
                and b.d.members[key].get((pos,)) == e["fields"][0]):
            yield Slot(outer, build, cell, key, key.name + "." + e["fields"][0], ty,
                       borrowed, expr[:2])


def source(b, f, n):
    e = b.events[n]
    span = b.site(n)["span"]
    direct = f.binding.name == f.label
    if (e["place"] != f.place or erased(e["type"]) != f.ty or b.site(n)["macros"]
            or span != b.site(n)["callsite"] or not f.span[0] <= span[0] < span[1] <= f.span[1]
            or not resolved_use(f.outer, f.binding.local, span, direct)):
        return False
    if not direct:
        # The HIR field must belong to the same use of the outer binding.
        reader = only(r for r in b.d.hir["field"] if r[4] == b.owner and list(r[:2]) == span)
        if (not reader or f.label != f.binding.name + "." + str(reader[-1])
                or not resolved_use(f.outer, f.binding.local, list(reader[6:8]), True)):
            return False
    return bool((noncopy(e) and not f.borrowed and not b.v[1]["ref"])
                or e["k"] == "Copy" and e["copy_type"] and not e["move_out"])


def attached(b, f, n, m, *, read=None):
    key = f.binding
    if f.label == key.name:
        token = key.start, key.stop
        if not re.fullmatch(re.escape(key.name)+r"[₀-₉]*", m.column):
            return False
    else:
        start, stop = b.site(n if read is None else read)["span"]
        field = f.label.split(".")[-1].encode()
        token = stop - len(field), stop
        if b.d.source[token[0]:stop] != field:
            return False
        if m.column == key.name and f.label not in b.d.columns.values():
            # For a field with no subcolumn, require the exact root
            # use in this field expression as well as its declaration.
            expr = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[:2] == (start, stop))
            if not expr or (key.start, key.stop) not in b.d.tokens[m.handle]:
                return False
            token = expr[6:8]
        elif m.column != f.display(m):
            return False
    return (m.binding == key == b.d.chosen.get(m.handle) and m.role == "dot"
            and m.endpoints == (m.handle, None) and m.line == m.end == written_row(b, n)
            and token in b.d.tokens[m.handle]
            and column(f.outer, key.local, m, field=True) == m.column
            and (not m.lane or lane(f.outer, f.build, m) or lane(b, n, m)))


def tested(b, branch):
    sw = b.blocks[branch]
    subject = sw["tested"]
    if not subject or subject["projection"] or not b.scratch(subject["local"]):
        return
    read = only(b.peers(sw["end"], "Move", subject))
    if read is None or b.events[read]["op"] != "SwitchInt" or b.events[read]["ordinal"] != 0:
        return
    write = b.definition(read)
    if (write is None or sole(b, write) != read or b.events[write]["type"] != "bool"
            or b.events[write]["at"] != [branch, sw["end"][1] - 1]
            or b.site(write)["span"] != b.site(read)["span"]):
        return
    n = using(b, write)
    if n is None or b.events[n]["k"] != "Copy":
        return
    f = only(f for f in fields(b) if f.ty == "bool" and source(b, f, n))
    if not f or f.label != f.binding.name:
        return
    return only({b.d.columns[h] for h, key in b.d.chosen.items() if key == f.binding
                 and (key.start, key.stop) in b.d.tokens[h]
                 and re.fullmatch(re.escape(key.name) + r"[₀-₉]*", b.d.columns[h])})


def prefix(b, i):
    cases = outcomes(b, b.events[i]["at"][0])
    if not cases:
        return "Inside the closure, "
    branch = only(cases)
    if not branch or branch[0] != "bool":
        return
    _, value, k, _, _ = branch
    name = tested(b, k)
    if not name:
        return
    if not value:
        span = b.site(i)["span"]
        leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[0] <= span[0] < span[1] <= h[1])
        if leg and leg[-1] == "else" and list(leg[11:13]) == b.sites[loc(b.blocks[k]["end"])]["span"]:
            return "Inside the closure, in the else branch, "
    return f"Inside the closure, when the captured {name} is {str(value).lower()}, "


def argument(b, f, i):
    e = b.events[i]
    a = only(b.peers(e["at"], "Assignment"))
    if a is None or using(b, a) != i or b.events[a]["type"] != e["type"]:
        return
    j = sole(b, a)
    if j is None:
        return
    input_event = b.events[j]
    stage = b.events[a]["place"]
    local = b.v[stage["local"]]
    if (stage != input_event["place"] or b.definition(j) != a or local["ty"] != erased(e["type"])
            or local["copy_type"] != e["copy_type"]):
        return
    c = call(b, j)
    pos = input_event["ordinal"]
    if (not c or not c.written or c.target() != c.function or c.block["call_source"] != "Normal"
            or not c.block["real"] or c.block["cleanup"]
            or c.args.get(pos) != j or pos < 1 or input_event["k"] != "Move" or not input_event["move_out"]
            or input_event["type"] != e["type"] or input_event["copy_type"] != e["copy_type"]
            or b.site(c.result)["macros"] or tuple(c.site["span"]) != c.written[:2]):
        return
    formal = c.argument(pos - 1)
    if (not formal or list(formal[:2]) != b.site(i)["span"]
            or c.block["arguments"][pos-1]["span"] != b.site(i)["span"]):
        return
    param = parameter(c, pos)
    name = (param + " in " if param else "") + c.function
    if not param and c.written[-2] != 1 + (c.written[-1] == "method"):
        return
    verb = e["k"].lower()
    return f"{verb} from the captured {f.label} to {name}.", (i, a, j), c.result


def empty(b, f, read):
    """On return the environment has only one field. Check that every
    arrival has lost it, then check the elaborated drop graph separately."""
    if (f.borrowed or b.v[1]["ref"] or not noncopy(b.events[read])
            or f.place["projection"] != [dict(field=0)] or b.v[1]["drop_fields"] != [0]
            or len(b.v[1].get("names", ())) != 1):
        return
    normal = [i for i in b.users[1] if not b.blocks[b.events[i]["at"][0]]["cleanup"]]
    end = only(i for i in normal if b.events[i]["k"] == "DropSite")
    if (end is None or only(i for i in normal if b.events[i]["k"] == "Move") != read
            or any(b.events[i]["k"] == "RuntimeDrop" for i in normal)):
        return
    site = b.events[end]
    if (not site["tracked"] or site["replace"] or site["place"] != dict(local=1, projection=[])
            or b.blocks[site["normal"][0]]["targets"]
            or not site["arrivals"] and (site["at"][0] != 0 or b.events[read]["at"][0] != 0)
            or f.place not in site["absent"] or f.place in site["initialized"]):
        return
    for arrival in site["arrivals"]:
        part = only(q for q in arrival["parts"] if q["place"] == f.place)
        if not part or not part["absent"] or part["init"]:
            return
    start = tuple(b.events[read]["at"])
    here = tuple(site["at"])
    seen = set()
    while here != start:
        if here in seen or any(tuple(b.events[i]["at"]) == here and i != end for i in normal):
            return
        seen.add(here)
        k, p = here
        here = (k, p-1) if p else only(b.pred.get(here, ()))
        if here is None:
            return
    return end


@dataclass
class Claim:
    kind: str
    events: tuple
    via: int
    cue: str
    explain: str
    brief: str


def claims(b, f, m):
    for i in b.users[1]:
        e = b.events[i]
        if (e["k"] not in ("Move", "Copy") or b.blocks[e["at"][0]]["cleanup"]
                or not b.blocks[e["at"][0]]["real"] or not source(b, f, i)):
            continue
        end = empty(b, f, i)
        if end is not None and attached(b, f, end, m, read=i):
            tail = f"left to drop from the captured {m.column} on return."
            yield Claim("empty on return", (end,), i, "Inside the closure, ",
                        "nothing is " + tail, "nothing " + tail)
        if not attached(b, f, i, m):
            continue
        cue = prefix(b, i)
        if not cue:
            continue
        info = argument(b, f, i)
        if info:
            words, events, result = info
            words = words.replace("the captured " + f.label + " to ", "the captured " + f.display(m) + " to ")
            yield Claim("argument", events, result, cue, words, words)
        else:
            a = only(b.peers(e["at"], "Assignment", dict(local=0, projection=[])))
            if a is not None and using(b, a) == i and b.v[0]["ty"] == f.ty:
                words = f"{e['k'].lower()} from the captured {f.display(m)} to the return value."
                explain = words
                if e["k"] == "Copy" and b.v[0]["ref"] and b.v[0]["immutable_ref"]:
                    # A returned shared reference has its own region in
                    # MIR. Check the reference kind and pointee on both
                    # sides of this direct Use. No lifetime is inferred.
                    if (not f.ty.startswith("&") or f.ty.startswith("&mut ")
                            or erased(b.events[a]["type"]) != f.ty or not b.v[0]["copy_type"]):
                        continue
                    explain = words.replace("from ", "from the immutable reference in ")
                elif b.events[a]["type"] != e["type"]:
                    continue
                yield Claim("return", (i, a), None, cue, explain, words)


def applies(heading, words):
    if "the captured " not in words.lower():
        return False
    return (words.lower().startswith("nothing ") and "left to drop from the captured " in words.lower() or
            bool(re.match(r"(?:move|copy) from (?:the immutable reference in )?the captured \S+ to ", words, re.I)))


def captured_arguments(b):
    """One receipt can account for the read and its private staging
    into that exact argument. It says nothing about the call result."""
    if b.raw["kind"] != "Closure":
        return
    for f in fields(b):
        for t in f.outer.participants[f.binding.local]:
            if t.m.role != "dot" or not any("from the captured " in text for text in t.m.words):
                continue
            for q in claims(b, f, t.m):
                if q.kind != "argument" or q.cue != "Inside the closure, ":
                    continue
                spans = [only(i for i, part in enumerate(seq) if part == (q.cue, words))
                         for seq, words in zip(t.words, (q.explain, q.brief), strict=True)]
                if None in spans:
                    continue
                ref = (t.target, *([i, 1] for i in spans))
                b.record(q.events, [ref], "captured field passed to a specific argument",
                         via=[q.via], capture=f.binding)


def check_name(d, t):
    """The capture can be a dereference or a projected field. When
    attached to its own binding it must retain the column's subscript.
    A closure's own column can also describe other captured variables."""
    m = t.m
    key = m.binding
    if not key or d.chosen.get(m.handle) != key:
        return
    root = d.columns[m.handle].lstrip("*").split(".")[0]
    if not re.fullmatch(re.escape(key.name) + r"[₀-₉]*", root):
        return
    pattern = r"\bthe captured \**(" + re.escape(key.name) + r"[₀-₉]*)(?!\w)"
    for mode, seq in enumerate(t.words):
        for heading, words in seq:
            if not heading.startswith("Inside the closure, "):
                continue
            for hit in re.finditer(pattern, words):
                if hit[1] != root:
                    d.flag(m, "capture name", (hit[1], root), mode)
                else:
                    d.stats["capture binding"] += 1


def coincident(d, call_mark, dot):
    """Check the rendered circles independently of the common words."""
    def shape(mark, tag):
        return only((p, t) for p in d.panel.iter() for t in p
                    if t.get("data-rv-id") == mark.id and t.tag.split("}")[-1] == tag
                    and not t.get("transform"))
    icon = shape(call_mark, "use")
    centre = shape(dot, "circle")
    return (icon and centre and icon[0] is centre[0]
            and all(icon[1].get(k) and icon[1].get(k) == centre[1].get("c"+k) for k in "xy"))


def repeated_panel(f, m):
    """A call circle and an event dot can share an entire hover. Require
    the reached dot and a real borrow used by a call at that position.
    The second surface never supplies an independent occurrence."""
    if not m.hit or m.role != "call" or m.line != m.end or m.endpoints != (m.handle, None):
        return
    b = f.outer
    dot = only(t.m for t in b.target if t.m.role == "dot" and t.m.endpoints == m.endpoints
               and t.m.binding == m.binding and t.m.column == m.column and t.m.handle == m.handle
               and t.m.line == m.line == t.m.end and t.m.lane == m.lane and t.m.words == m.words)
    if not dot or not coincident(b.d, m, dot):
        return
    for j in b.users[f.binding.local]:
        borrow = b.events[j]
        if (borrow["k"] != "Borrow" or borrow["kind"] != "Shared" or borrow["place"]["projection"]
                or written_row(b, j) != m.line or borrow["loan"] is None
                or not resolved_use(b, f.binding.local, b.site(j)["span"], True)):
            continue
        a = issue_store(b, j)
        n = sole(b, a) if a is not None else None
        if n is None or b.events[n]["k"] != "Move" or not b.events[n]["move_out"]:
            continue
        c = call(b, n)
        pos = b.events[n]["ordinal"]
        if (not c or not c.written or not pos or c.args.get(pos) != n or c.function != c.target()
                or not c.argument(pos-1) or written_row(b, n) != m.line):
            continue
        if (b.events[n]["place"] == borrow["store"] and b.events[n]["type"] == b.events[a]["type"]
                and list(c.argument(pos-1)[:2]) == b.site(j)["span"] == c.block["arguments"][pos-1]["span"]
                and tuple(b.site(j)["span"]) in b.d.tokens[m.handle]
                and tuple(b.events[n]["at"]) in region_points(b.raw["indexed"].get(str(borrow["region"]), ""))):
            return dot


def inspect(d):
    """Resolve each statement independently, including the heading.
    A true transfer on another arm, row or closure cannot stand in."""
    if not any("the captured " in w.lower() for m in d.marks for w in m.words):
        return
    targets = list(pointer_targets(d))
    bodies = {}
    for t in targets:
        check_name(d, t)
        if not any(applies(*part) for seq in t.words for part in seq):
            continue
        actual = []
        for raw in d.bodies.values():
            if raw["kind"] != "Closure":
                continue
            owner = raw["body"]
            if owner not in bodies:
                b = Body(d, raw, targets)
                bodies[owner] = b, list(fields(b))
            b, captures = bodies[owner]
            for f in captures:
                if f.binding == t.m.binding:
                    mark = repeated_panel(f, t.m) if t.m.role == "call" else t.m
                    if mark:
                        actual.extend((owner, q) for q in claims(b, f, mark))
        groups = {}
        for mode, seq in enumerate(t.words):
            for heading, words in seq:
                if not applies(heading, words):
                    continue
                match = only((body, q) for body, q in actual if heading == q.cue
                             and words == (q.brief if mode else q.explain))
                if not match:
                    d.flag(t.m, "capture transfer", (heading, words), mode)
                    continue
                body, q = match
                key = body, q.kind, q.events
                groups.setdefault(key, [0, 0])[mode] += 1
        for (_, kind, _), sizes in groups.items():
            if sizes == [1, 1]:
                d.stats["capture " + kind] += 1
                continue
            for mode, n in enumerate(sizes):
                if n != 1:
                    d.flag(t.m, "capture occurrence", (kind, n), mode)
