"""Build a new struct with fields moved out of its previous value.

Resolve members by their HIR name and MIR ordinal. Evaluation order
follows the expressions, which can be in a different order. At the
replacement site a moved-out field cannot also run its destructor.
"""
from rv3_arguments import sole
from rv3_calls import call
from rv3_contact import column, field_at, on_site
from rv3_destruction import verify_retained
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import check_path
from rv3_receipts import inputs
from rv3_transfers import noncopy, using
from rv3_writes import written


STRING = "std::string::String"


def exact(b, i, span):
    site = b.site(i)
    return not site["macros"] and site["span"] == site["callsite"] == list(span)


def output(b, i):
    e = b.events[i]
    agg = e.get("aggregate")
    if (not agg or agg["kind"] != "struct" or agg["arity"] != 2 or agg["destructor"]
            or agg["adt"] != agg["name"] or agg["adt"] != e["type"]
            or len(agg["fields"]) != 2 or len(set(agg["fields"])) != 2
            or agg["constants"] or agg["variant"] != 0 or e["fields"] or e["unsize_slice"]
            or e["successor"] is not None or not e["repr"]["glue"] or b.body != b.owner):
        return
    args = inputs(b, i)
    j = sole(b, i, {"Move"})
    if not args or set(args) != {0, 1} or j is None:
        return
    read = b.events[j]
    put = only(b.peers(read["at"], "Assignment"))
    if put is None or using(b, put) != j or not noncopy(read):
        return
    w = b.events[put]
    k = w["place"]["local"]
    h = written(b, put)
    source = b.v[e["place"]["local"]]["source"]
    if (not h or h[-1] != "assign" or h[2] != h[3] or not h[0] == h[6] < h[7] < h[10] < h[11] == h[1]
            or not exact(b, put, h[6:8]) or not exact(b, i, h[10:12])
            or source["macros"] or source["span"] != source["callsite"] or source["span"] != b.site(i)["span"]
            or read["fields"] or b.v[e["place"]["local"]]["ty"] != e["type"]
            or not b.root(k) or b.v[k]["copy_type"] or b.v[k].get("product_fields") != len(args)
            or b.site(j) != b.site(put) or w["place"]["projection"] or w["fields"]
            or w["unsize_slice"] or w["successor"] is not None
            or read["place"] != e["place"] or b.definition(j) != i
            or not w["type"] == read["type"] == e["type"] == b.v[k]["ty"]
            or not w["repr"] == read["repr"] == e["repr"]):
        return
    return k, h, args, j, put


def new_string(b, start, span):
    c = call(b, start)
    if (not c or not c.written or c.written[:2] != span or c.written[-1] != "call"
            or c.site["lowering"] or c.block.get("method") or c.block["call_source"] != "Normal"
            or c.args or c.block["targets"][:1] != [b.events[start]["successor"]]
            or b.events[start]["op"] != "Call"):
        return
    fn = c.target()
    arity = {"String::new": 0, "String::from": 1}.get(fn)
    if (arity is None or c.written[-2] != arity or len(c.block["arguments"]) != arity
            or b.d.source[slice(*c.written[6:8])].decode() != fn
            or c.block["callee"] != ("std::convert::From::from" if arity else STRING + "::new")):
        return
    if arity:
        arg = c.argument(0)
        item = c.block["arguments"][0]
        if (not arg or item["macros"] or item["span"] != item["callsite"] or item["span"] != list(arg[:2])
                or not only(q for q in b.d.hir["literal"] if q[:5] == arg[:5])):
            return
    return fn


def expression(b, h, i, args):
    """A struct update can move the omitted field directly from its base."""
    row = only(x for x in b.d.hir["product_expr"] if x[4] == b.body and x[:4] == h[10:14])
    if not row or row[6] != "struct" or row[7] not in (1, 2):
        return
    if row[7] == 2:
        spans = [member(b, i, args[p]) for p in range(2)]
        if all(spans):
            return spans, False
        return
    one = only(x for x in b.d.hir["member_expr"] if x[4:6] == row[4:6])
    if (not one or one[6] != b.events[i]["aggregate"]["fields"][0]
            or not row[0] < one[0] < one[1] < row[1]):
        return
    base = only(x for x in b.d.hir["use"] if x[4] == b.body and one[1] < x[0] < x[1] < row[1])
    if (base and b.d.source[one[1]:base[0]].replace(b" ", b"") == b",.."
            and b.d.source[base[1]:row[1]].strip() == b"}"):
        return [one[:2], base[:2]], True


def carried(b, k, i, args, pos, span, update):
    n = args[pos]
    e = b.events[n]
    fields = b.events[i]["aggregate"]["fields"]
    name = fields[pos]
    place = dict(local=k, projection=[dict(field=pos)])
    if (not noncopy(e) or e["type"] != STRING or b.site(n) != b.site(i) or not e["repr"]["glue"]):
        return
    if update and pos == 1:
        if e["place"] == place and e["fields"] == [name]:
            return [n], span, None
        return
    a = b.definition(n)
    if (a is None or sole(b, a, {"Move"}) != n or e["fields"] or not exact(b, a, span)
            or not path_to(b, a, n)):
        return
    w = b.events[a]
    if (w["type"] != STRING or w["fields"] or w["place"] != e["place"] or w["repr"] != e["repr"]
            or b.v[w["place"]["local"]]["ty"] != STRING):
        return
    if w["k"] == "CallResult":
        if fn := new_string(b, a, span):
            return [a, n], None, fn
        return
    v = using(b, a)
    if (v is None or w["k"] != "Assignment" or w["successor"] is not None or w["unsize_slice"]
            or b.site(v) != b.site(a) or not noncopy(b.events[v]) or b.events[v]["place"] != place
            or b.events[v]["fields"] != [name] or b.events[v]["type"] != STRING
            or b.events[v]["repr"] != w["repr"]):
        return
    field = only(x for x in b.d.hir["field"] if x[4] == b.body and x[:2] == span and x[-1] == name)
    if (field and field[0] == field[6] < field[7] < field[1]
            and b.d.source[field[7]:field[1]].decode() == "." + name):
        return [v, a, n], field[6:8], None


def earlier(b, i, put, reused):
    """Resolve the exact surviving piece and its normal replacement edge."""
    w = b.events[put]
    root = w["place"]
    d = only(n for n in b.kind["DropSite"] if b.events[n]["place"] == root
             and b.events[n]["normal"] == w["at"])
    if d is None:
        return
    q = b.events[d]
    if (not q["replace"] or not q["glue"] or not q["tracked"] or b.site(d) != b.site(put)
            or b.pred[tuple(w["at"])] != {tuple(q["at"])} or not path_to(b, i, d)
            or q["absent"] != [dict(root, projection=[dict(field=p)]) for p in reused]):
        return
    runs = list(b.peers(q["at"], "RuntimeDrop"))
    if len(reused) == 2:
        if (not runs and q["initialized"] == [root]
                and not any(x["at"] == q["at"] for x in b.raw["runtime"])):
            return [d]
        return
    if len(runs) != 1 or not q["drop_live"]:
        return
    run = b.events[runs[0]]
    pos = 1 - reused[0]
    part = dict(root, projection=[dict(field=pos)])
    graph = {s["bb"]: s for s in b.raw["runtime_graph"]}
    if (q["initialized"] in ([root], [root, part]) and run["type"] == STRING and not run["guard"]
            and not run["variant_gate"] and run["fields"] == [b.events[i]["aggregate"]["fields"][pos]]
            and run["place"] == part and verify_retained(b, q, run, graph) == part):
        return [d, *runs]


def flow(b, i):
    found = output(b, i)
    if not found:
        return
    k, h, args, j, put = found
    terms = expression(b, h, i, args)
    if not terms:
        return
    spans, update = terms
    values = [carried(b, k, i, args, p, spans[p], update) for p in range(2)]
    if not all(values) or len(set(spans)) != 2:
        return
    reused = [p for p in range(2) if values[p][1]]
    if not reused or not (via := earlier(b, i, put, reused)):
        return
    stages = sorted((spans[p], v[0][0]) for p, v in enumerate(values) if len(v[0]) > 1)
    if len(stages) == 2 and (stages[0][0][1] >= stages[1][0][0] or not path_to(b, stages[0][1], stages[1][1])):
        return
    keys = [q for ids, _, _ in values for q in ids] + [i, j, put]
    if len(keys) == len(set(keys)):
        return k, h, values, update, keys, via


def use(b, key, span):
    hit = only(x for x in b.d.hir["use"] if x[4] == b.owner and x[:2] == span)
    return (hit and hit[5:7] == (key.start, key.stop) and hit[-1] == key.name
            and b.d.source[slice(*span)].decode() == key.name)


def read(t, cue, explain, brief):
    if all(seq == [(cue if not j else "", w) for j, w in enumerate(expected)]
           for seq, expected in zip(t.words, (explain, brief), strict=True)):
        return t.target, [0, len(explain)], [0, len(brief)]


def receipt(t, cue, label, fn):
    if not fn:
        intro = ("move" if cue else "Move") + f" from {label}."
        head = [intro, f"This moves {label} out for reuse in the assignment."]
        short = [intro, f"{label} moved out for reuse in the assignment."]
        pairs = [(f"Moving the whole value puts the original value back in {label}.",
                  f"The original value returns to {label} with the whole value."),
                 (f"This restores {label} with the value moved out of it.",
                  f"The original value moves back into {label}.")]
    else:
        head = [f"Rust drops the old value in {label} before replacing it."]
        short = [("old" if cue else "Old") + f" value in {label} dropped."]
        pairs = [(f"{label} receives the result of {fn}.", f"Store the result of {fn} in {label}."),
                 (f"Moving the whole value carries the result of {fn} into {label}.",
                  f"The result of {fn} goes to {label} with the whole value.")]
    # The last two clauses describe the same arrival. Either order
    # is possible, always after the loss or replacement of the old value.
    for order in (pairs, pairs[::-1]):
        hit = read(t, cue, head + [a for a, _ in order], short + [z for _, z in order])
        if hit:
            return hit


def whole(b, i, t, values, update, cue):
    name = t.m.column
    noun = b.events[i]["type"]
    lost = [name + "." + field for field, data in zip(b.events[i]["aggregate"]["fields"], values, strict=True)
            if data[1]]
    if len(lost) == 2:
        return read(t, cue, [f"{name} now holds a {noun}.", f"This write runs no destructor for {name}."],
                    [f"{name} holds a {noun}.", f"No destructor for {name}."])
    part = lost[0]
    out = f"{part} was moved out."
    full, brief = [], []
    if update:
        full = [("moving" if cue else "Moving") + f" {part} out means you can’t use {name} as a whole."]
        brief = [f"{part} moved out.", f"You can’t use {name} as a whole."]
    prefix = "the" if cue and not full else "The"
    return read(t, cue, full + [f"{prefix} remaining fields of {name} are dropped.", out,
                                f"{name} now holds a {noun}."],
                brief + [out, f"Remaining fields of {name} dropped.", f"{name} holds a {noun}."])


def arrow(b, t, k, i, a, fn, cue):
    m = t.m
    for q in b.overlays[1, k]:
        r = q.m
        if (r.role == "arrow" and r.endpoints == (None, m.handle) and r.symbols == (fn, m.symbols[0])
                and r.line == m.line == r.end and not r.lane and column(b, k, r, 1, field=True) == m.column
                and all(on_site(b, z, r) and check_path(b, z, r, cue) for z in (a, i))):
            hit = read(q, cue, [f"{m.column} receives the value returned by {fn}."],
                       [f"{m.column} gets {fn}’s result."])
            if hit:
                yield hit


def evidence(b, i, k, h, values, update, keys, via):
    label = b.root(k)
    dots = [t for t in b.participants[k] if t.m.line == h[2] and t.m.role == "dot"]
    base = only(t for t in dots if t.m.column == label)
    if not base or not base.words[0]:
        return
    cue = base.words[0][0][0]
    m = base.m
    key = m.binding
    if (not key or key.body != b.body or key.local != k or key.name != label or m.symbols[1]
            or m.symbols[0].partition("@")[0] != label or cue == "On this path, " or bool(m.lane) != bool(cue)
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key or not use(b, key, h[6:8])
            or not {(key.start, key.stop), h[6:8]} <= b.d.tokens[m.handle]):
        return

    def aligned(t, suffix):
        v = t.m
        return (v.binding == key and v.symbols == (m.symbols[0] + suffix, "") and v.lane == m.lane
                and column(b, k, v, field=True) == v.column == label + suffix
                and dot(b, i, v) and dot(b, keys[-1], v)
                and all(check_path(b, z, v, cue) for z in keys + via))

    if not aligned(base, "") or not (root := whole(b, i, base, values, update, cue)):
        return
    refs = [root]
    for p, (ids, span, fn) in enumerate(values):
        field = b.events[i]["aggregate"]["fields"][p]
        name = label + "." + field
        t = only(q for q in dots if q.m.column == name)
        if (not t or not aligned(t, "." + field) or field_at(b.d.members[key], (p,)) != field
                or not (received := receipt(t, cue, name, fn))):
            return
        refs.append(received)
        if span:
            if not use(b, key, span):
                return
            if not update:
                end = b.site(ids[0])["span"][1]
                if span not in b.d.tokens[m.handle] or (span[1] + 1, end) not in b.d.tokens[t.m.handle]:
                    return
        else:
            sent = only(arrow(b, t, k, i, ids[0], fn, cue))
            if not sent:
                return
            refs.append(sent)
    return refs


def reused_fields(b):
    for i in b.kind["Assignment"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (data := flow(b, i)):
            continue
        keys, via = data[-2:]
        if any(b.rows[q]["rule"] or b.reasons[q] for q in keys):
            continue
        if refs := evidence(b, i, *data):
            b.record(keys, refs, "struct replacement reuses its own fields", via=via)
