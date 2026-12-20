"""A call receives a fresh product whose fields come from earlier calls.

The visible path to every field must land on the unique argument
represented by this glyph. Several copies of the same call name are
distinguished by their actual slot and evaluation order.
"""
from rv3_arguments import sole
from rv3_calls import call
from rv3_contact import on_site
from rv3_link_arguments import writer
from rv3_link_call_products import variant as known_variant
from rv3_link_constructed import supplied
from rv3_link_nested import endpoint, ordinary
from rv3_link_offers import member
from rv3_link_patterns import path_to, positional
from rv3_link_reused_fields import STRING, new_string
from rv3_observe import only
from rv3_paths import check_path
from rv3_receipts import inputs
from rv3_results import parameter
from rv3_transfers import noncopy


def argument(b, i):
    j = sole(b, i, {"Move"})
    c = call(b, j) if j is not None else None
    if (not ordinary(b, c) or c.block.get("method") or c.written[-1] != "call"
            or c.args != {1: j} or len(c.block["arguments"]) != c.written[-2]
            or b.site(j) != c.site or supplied(b, c, i, j) != 1):
        return
    return c, j


def first(b, c, ty):
    site = only(z for z in b.d.bodies.values() if z["name"] == c.block["callee"])
    name = parameter(c, 1)
    if not site or not name or c.target() != site["name"]:
        return
    arg = site["vars"][1]
    span = arg["source"]["span"]
    if (arg["ty"] == ty and not arg["copy_type"] and not arg["ref"]
            and only(x for x in b.d.hir["parameter"] if x[4:] == (site["body"], 0) and list(x[:2]) == span)
            and b.d.source[slice(*span)].decode() == name):
        return site


def stage(b, n, span):
    if not span:
        return
    i = writer(b, n, list(span))
    if i is None:
        return
    e = b.events[i]
    u = b.events[n]
    l = u["place"]["local"]
    if (u["fields"] or not e["repr"]["glue"] or e["repr"] != u["repr"] or b.v[l]["copy_type"]
            or b.v[l]["source"]["span"] != list(span) or b.v[l]["source"]["macros"]):
        return
    return i


def product(b, i):
    w = b.events[i]
    s = w.get("aggregate")
    if (s and not w["fields"] and w["successor"] is None and not w["unsize_slice"]
            and w["repr"]["glue"] and not b.v[w["place"]["local"]]["copy_type"]
            and s["arity"] and b.body == b.owner):
        return s


def glyph(b, c, keys, expected):
    if not ordinary(b, c):
        return
    for t in b.lines[c.written[2]]:
        m = t.m
        via = endpoint(b, c, m)
        if (not via or m.lane or not all(on_site(b, i, m) and check_path(b, i, m, "") for i in keys)
                or any(b.events[i]["place"]["projection"] for i in keys)
                or any(seq != [("", pair[s]) for pair in expected] for s, seq in enumerate(t.words))):
            continue
        yield (t.target, [0, len(expected)], [0, len(expected)]), via


def box(b, c, ty):
    return (ordinary(b, c) and c.target() == "Box::new" and c.block["callee"] == "std::boxed::Box::<T>::new"
            and c.written[-2:] == (1, "call") and not c.block.get("method")
            and b.events[c.result]["type"] == "std::boxed::Box<" + ty + ">")


def source(b, i, p, n):
    span = member(b, i, n)
    w = stage(b, n, span)
    if w is None:
        return
    e = b.events[w]
    if (b.site(n) != b.site(i) or not noncopy(b.events[n]) or b.events[n]["ordinal"] != p
            or b.events[n]["op"] != "Aggregate"):
        return
    if e["k"] == "CallResult":
        if e["type"] == STRING and new_string(b, w, span) == "String::new":
            return span, [w, n], "", STRING
        return
    s = product(b, w)
    if (not s or s["kind"] != "struct" or s["destructor"] or s["arity"] != 1 or s["constants"]
            or not positional(b, w) or not (slots := inputs(b, w)) or set(slots) != {0}):
        return
    sub = slots[0]
    arg = member(b, w, sub)
    a = stage(b, sub, arg)
    if (a is not None and b.events[a]["k"] == "CallResult" and b.events[a]["type"] == STRING
            and b.site(sub) == b.site(w) and new_string(b, a, arg) == "String::new"):
        return span, [a, sub, w, n], "the first field of ", e["type"]


def contents(b, i, s):
    args = inputs(b, i)
    if (not args or s["kind"] not in ("tuple", "array", "struct") or s["arity"] < 2 or s["constants"]
            or set(args) != set(range(s["arity"]))):
        return
    items = [source(b, i, p, args[p]) for p in range(s["arity"])]
    if not all(items):
        return
    types = [item[3] for item in items]
    ty = b.events[i]["type"]
    if s["kind"] == "array" and len(set(types)) == 1 and ty == f"[{types[0]}; {len(types)}]":
        labels = [f"element {pos}" for pos in range(len(types))]
    elif s["kind"] == "tuple" and len(types) == 2 and ty == "(" + ", ".join(types) + ")":
        labels = ["the first field", "the second field"]
    elif s["kind"] == "struct" and ty == s["name"] == s["adt"] and not s["destructor"] and s["variant"] == 0:
        labels = ["field " + name for name in s["fields"]]
    else:
        return
    text, keys = [], []
    prev = None
    for (span, group, prefix, _), field in sorted(zip(items, labels, strict=True)):
        if prev and (prev[0][1] >= span[0] or not path_to(b, prev[1], group[0])):
            return
        dest = prefix + field + " of Box::new’s argument."
        text.append(("The result of String::new moves into " + dest, "Move from String::new’s result into " + dest))
        keys.extend(group)
        prev = span, group[0]
    if len(set(keys)) == len(keys) and len(set(text)) == len(text):
        return keys, text


def boxed(b, i, s, c, j):
    if not box(b, c, b.events[i]["type"]) or not (chain := argument(b, c.result)):
        return
    outer, moved = chain
    name = parameter(outer, 1)
    if (not first(b, outer, b.events[c.result]["type"]) or outer.written[-2] != 1
            or outer.argument(0)[:5] != c.written[:5] or b.events[moved]["type"] != b.events[c.result]["type"]
            or not (elements := contents(b, i, s))):
        return
    keys, text = elements
    # A named struct also has its own constructor receipt on
    # the inner glyph. Leave that pair to the constructor rule.
    if s["kind"] != "struct":
        keys.extend([i, j])
    tail = name + " in " + outer.target() + "."
    text.append(("The result of Box::new moves to " + tail, "Move from Box::new’s result to " + tail))
    hit = only(glyph(b, outer, [*keys, i, j, c.result, moved], text))
    if not hit:
        return
    ref, via = hit
    return keys, ref, [*via, c.result, moved] + ([i, j] if s["kind"] == "struct" else [])


def paired_literal(b, i, s, c):
    """The other, constant field cannot be another fresh String."""
    site = first(b, c, b.events[i]["type"])
    if (not site or s["arity"] != 2 or s["constants"] != [0] or c.written[-2] != 2
            or not known_variant(b, s, site["body"], site["vars"][1]["source"]["span"])):
        return
    app = only(b.applications[tuple(b.site(i)["span"])])
    left = only(r for r in b.d.hir["argument"] if r[4:6] == app[4:6] and r[6] == 0)
    right = c.argument(1)
    if (left and right and c.block["arguments"][1]["span"] == list(right[:2])
            and all(only(r for r in b.d.hir["literal"] if r[:5] == slot[:5]) for slot in (left, right))):
        return True


def variant(b, i, s, c, j):
    if not positional(b, i) or s["destructor"] or s["arity"] not in (1, 2):
        return
    name = s["name"]
    adt = s["adt"]
    ops = inputs(b, i)
    if s["arity"] == 2:
        if not ops or set(ops) != {1} or not paired_literal(b, i, s, c):
            return
        n = ops[1]
    else:
        if not ops or set(ops) != {0} or s["constants"] or c.written[-2] != 1:
            return
        n = ops[0]
    span = member(b, i, n)
    a = stage(b, n, span)
    if a is None or b.events[a]["k"] != "CallResult" or b.site(n) != b.site(i):
        return
    ty = b.events[a]["type"]
    ty_out = b.events[i]["type"]
    forms = {("ControlFlow", "Continue", 0): f"std::ops::ControlFlow<{STRING}, {ty}>",
             ("Result", "Err", 1): f"std::result::Result<(), {ty}>",
             ("Option", "Some", 1): f"std::option::Option<{ty}>"}
    if s["arity"] == 1 and forms.get((adt, name, s["variant"])) != ty_out:
        return
    if ty == STRING:
        fn = new_string(b, a, span)
    elif box(b, call(b, a), STRING):
        fn = "Box::new"
    else:
        return
    if not fn:
        return
    if s["arity"] == 2:
        if fn != "String::from" or ty != STRING:
            return
        subject = "The new String"
    else:
        subject = "The result of " + fn
        if c.target() == "Box::new":
            if not box(b, c, ty_out):
                return
        elif c.target() == "RefCell::new":
            if (c.block["callee"] != "std::cell::RefCell::<T>::new"
                    or b.events[c.result]["type"] != f"std::cell::RefCell<{ty_out}>"):
                return
        elif not (site := first(b, c, ty_out)) or not known_variant(
                b, s, site["body"], site["vars"][1]["source"]["span"]):
            return
    text = f"{subject} moves into {name}(…), which is passed to {c.target()}."
    keys = [a, n, i, j]
    hit = only(glyph(b, c, keys, [(text, text)]))
    if hit:
        ref, via = hit
        return keys, ref, via


def result_inputs(b):
    for i in b.kind["Assignment"]:
        s = product(b, i)
        if not s or not (pair := argument(b, i)):
            continue
        proof = variant(b, i, s, *pair) if s["kind"] == "enum" else boxed(b, i, s, *pair)
        if proof:
            ids, hit, via = proof
            keys = [q for q in ids if not b.rows[q]["rule"] and not b.reasons[q]]
            if keys:
                b.record(keys, [hit], "fresh results in a constructed argument",
                         via=[*via, *(q for q in ids if q not in keys)], unbound="fn")
