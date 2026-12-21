"""Proposed independent observations. No plugin output beyond the two
readable captions and pointer positions is an input to this analysis.

A construction is identified by the HIR member of the outer product,
the ordinal of the MIR read and the single exact definition of the
moved slot. Require a separate, already observed receipt of the owner
on this pointer target. A creator on the same line is insufficient.
"""
from dataclasses import dataclass

from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import anchors, on_site, qualifier
from rv3_link_nested import ordinary, producer
from rv3_link_patterns import path_to, positional
from rv3_link_payloads import agreement
from rv3_literals import Product, literal
from rv3_observe import READS, only, quote
from rv3_paths import check_path
from rv3_receipts import inputs, stored
from rv3_transfers import noncopy
from rv3_vectors import elements


@dataclass(frozen=True)
class Member:
    outer: int
    pos: int
    read: int
    writer: int
    span: tuple

    @property
    def ids(self):
        return self.writer, self.read


def unique_move(b, writer, read):
    w, e = b.events[writer], b.events[read]
    return (noncopy(e) and w["place"] == e["place"] and not e["place"]["projection"]
            and w["type"] == e["type"] and not e["fields"] and b.definition(read) == writer
            and b.v[e["place"]["local"]]["ty"] == erased(w["type"])
            and sole(b, writer, READS) == read and path_to(b, writer, read))


def member(b, product, pos):
    n = product.operands.get(pos)
    if n is None:
        return
    j = b.definition(n)
    if j is None or not unique_move(b, j, n):
        return
    span = tuple(product.members[pos])
    site = b.site(j)
    if (site["macros"] or tuple(site["span"]) != span or site["span"] != site["callsite"]
            or b.site(n) != b.site(product.event)):
        return
    return Member(product.event, pos, n, j, span)


def named_product(b, i):
    """Unlike a destructuring temporary, this product has a named owner.
    Match HIR *names* to the declared field indices, allowing reordering.
    """
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    s = e.get("aggregate")
    if (not s or not s["arity"] or p["projection"] or b.scratch(l) or not b.root(l)
            or i not in b.defs[l] or b.site(i)["macros"] or erased(e["type"]) != b.v[l]["ty"]
            or any(b.site(j)["line"] == b.site(i)["line"] for j in b.defs[l] if j != i)):
        return
    ops = inputs(b, i)
    if not ops:
        return
    if s["kind"] == "enum" and (s["arity"], s["fields"], s["constants"]) == (1, ["0"], []):
        if ((s["adt"], s["name"], s["variant"]) != ("Option", "Some", 1)
                or not e["type"].startswith("std::option::Option<") or set(ops) != {0}):
            return
        app = only(b.applications.get(tuple(b.site(i)["span"]), ()))
        if (not app or app[-2:] != (1, "call") or app[4] != b.owner
                or b.d.source[app[6]:app[7]] != b"Some"):
            return
        arg = only(r for r in b.d.hir["argument"] if r[4:6] == app[4:6])
        if arg and arg[6] == 0 and app[7] < arg[0] < arg[1] < app[1]:
            return Product(i, l, s, ops, {0: arg[:2]}, "enum")
        return
    if s["kind"] not in {"struct", "tuple", "array"}:
        return
    expr = only(r for r in b.d.hir["product_expr"]
                if r[4] == b.owner and list(r[:2]) == b.site(i)["span"])
    if not expr or expr[6:] != (s["kind"], s["arity"]):
        return
    fields = list(range(s["arity"]))
    if s["kind"] == "struct":
        fields = s["fields"]
        if (len(fields) != s["arity"] or len(set(fields)) != len(fields)
                or s["name"] != s["adt"] or s["variant"]
                or s["adt"] != e["type"].split("<")[0].split("::")[-1]):
            return
    spans = {}
    for r in b.d.hir["member_expr"]:
        if r[4:6] != expr[4:6]:
            continue
        key = str(r[6]) if s["kind"] == "struct" else r[6]
        if key not in fields or not expr[0] <= r[0] < r[1] <= expr[1]:
            return
        index = fields.index(key)
        if index in spans:
            return
        spans[index] = r[:2]
    if len(spans) == s["arity"] and len(set(spans.values())) == len(spans):
        return Product(i, l, s, ops, spans, s["kind"])


def hir_literal(b, span):
    if only(row for row in b.d.hir["literal"] if row[4] == b.owner and row[:2] == span):
        return b.d.source[slice(*span)].decode()


def literal_field(b, x):
    """A one-field struct expression can make a union. In this case
    rustc exports an Aggregate operation without a component table.
    Require the entire HIR member, typed source and unique non-Copy
    MoveOut. Do not infer a variant, union layout or active field.
    """
    w = b.events[x.writer]
    if (w["k"] != "Assignment" or w["op"] != "Aggregate" or w["aggregate"]
            or w["place"]["projection"] or not b.scratch(w["place"]["local"])
            or only(b.defs[w["place"]["local"]]) != x.writer
            or not unique_move(b, x.writer, x.read)
            or any(True for k in READS for _ in b.peers(w["at"], k))):
        return
    expr = only(r for r in b.d.hir["product_expr"] if r[4] == b.owner and r[:2] == x.span)
    if not expr or expr[6:] != ("struct", 1):
        return
    field = only(r for r in b.d.hir["member_expr"] if r[4:6] == expr[4:6])
    if not field or not (expr[0] < field[0] < field[1] < expr[1]):
        return
    value = hir_literal(b, field[:2])
    if not value:
        return
    text = f"{w['type']} {{ {field[6]}: {value} }}"
    if text == b.d.source[slice(*x.span)].decode():
        return text, field[6]


def constructed(b, x):
    """A positional single-literal constructor. Check both the written
    field and the compiler's constant operand. No runtime evaluation.
    """
    ev = b.events[x.writer]
    shape = ev.get("aggregate")
    if (shape and shape["kind"] == "enum" and shape["arity"] == 0 and not shape["fields"]
            and not shape["constants"] and inputs(b, x.writer) == {} and b.scratch(ev["place"]["local"])
            and only(b.defs[ev["place"]["local"]]) == x.writer and not b.site(x.writer)["macros"]
            and shape["adt"] == ev["type"].split("<")[0].split("::")[-1]):
        name = shape["adt"] + "::" + shape["name"]
        written = b.d.source[slice(*x.span)].decode()
        if written == name:
            return name
        if written == name + "()":
            app = only(b.applications.get(tuple(x.span), ()))
            if app and app[-2:] == (0, "call") and app[4] == b.owner:
                return written
    q = positional(b, x.writer)
    if not q or q.shape["arity"] != 1 or q.operands or q.shape["constants"] != [0]:
        return
    lit = hir_literal(b, tuple(q.members[0]))
    if not lit:
        return
    name = q.shape["name"]
    if q.shape["kind"] == "enum":
        name = q.shape["adt"] + "::" + name
    return f"{name}({lit})"


def string_result(b, x):
    c = call(b, x.writer)
    if (not ordinary(b, c) or c.result != x.writer or c.written[:2] != x.span
            or b.events[c.result]["type"] != "std::string::String"):
        return
    identity = c.target(), c.block["callee"], c.written[-2]
    if identity == ("String::new", "std::string::String::new", 0) and not c.block["arguments"]:
        return "String::new()"
    if identity != ("String::from", "std::convert::From::from", 1):
        return
    arg = c.argument(0)
    if (not arg or c.args or len(c.block["arguments"]) != 1
            or c.block["arguments"][0]["span"] != list(arg[:2])):
        return
    lit = hir_literal(b, arg[:2])
    if lit and lit.startswith(('"', 'r"', 'r#')):
        return f"String::from({lit})"


def vec_parts(b, j):
    c = call(b, j)
    if not c or producer(b, c) != "vec!" or c.result != j:
        return
    for stage, pos, read, w, span in elements(b, c):
        if (unique_move(b, w, read) and b.site(read) == b.site(stage)
                and path_to(b, stage, j) and b.site(w)["span"] == list(span)):
            yield Member(stage, pos, read, w, span)


def owner(b, t, i):
    """Require the owner's independent conclusion on this *same* target."""
    for k in b.reasons.get(i, []):
        for ref in b.conclusions[k][1]:
            if ref[0] == t.target:
                return ref


def explain(b, t, ix, captions):
    pattern = list(map(quote, captions))
    hit = t.match(pattern, pattern, context=qualifier(b, ix[0]))
    cue = agreement(t, hit)
    if cue is not None and all(on_site(b, n, t.m) and check_path(b, n, t.m, cue) for n in ix):
        return hit


def state(b, ids, references, description, via, **placement):
    b.record(ids, references, description, via=via, **placement)


def destination(q, pos, label):
    shape = q.shape
    if shape["kind"] == "enum" and shape["arity"] == 1:
        return f"the {shape['name']} payload of {label}"
    if shape["kind"] == "array":
        return f"{label}[{pos}]"
    if shape["kind"] == "tuple":
        return f"{label}.{pos}"
    if shape["kind"] == "struct":
        return f"{label}.{shape['fields'][pos]}"


def leaves(b, q, label):
    """The outer assignment is already tied to this particular owner.
    A nested member also requires the outer component's own move clause.
    Keep the two citations separate. The two moves need not be adjacent.
    """
    for pos in q.operands:
        target = destination(q, pos, label)
        x = member(b, q, pos)
        if not target or not x:
            continue
        if exact := literal_field(b, x):
            # The visible transfer describes the complete source value.
            # Credit the move only, never the table-less construction.
            yield target, [([x.read], f"{exact[0]} moves into {target}.")]
            continue
        if source := constructed(b, x):
            yield target, [(x.ids, f"{source} moves into {target}.")]
            continue
        if " " in target:
            continue
        sub = literal(b, x.writer)
        if sub and sub.shape["kind"] == "tuple":
            name = "The tuple"
        else:
            sub = positional(b, x.writer)
            if not sub or sub.shape["kind"] != "enum" or sub.shape["arity"] != 1:
                continue
            name = "The " + sub.shape["name"] + " value"
        if sub.shape["kind"] == "enum" and sub.shape["arity"] == 1:
            item = member(b, sub, 0)
            if item and (src := constructed(b, item)):
                v = sub.shape["name"]
                yield target, [(item.ids, f"{src} moves into {v}."),
                               (x.ids, f"The {v} value moves into {target}.")]
        for inner, steps in leaves(b, sub, target):
            yield inner, [*steps, (x.ids, f"{name} moves into {target}.")]


def bindings(b):
    for i in b.kind["Assignment"]:
        if not b.reasons.get(i) or not (q := named_product(b, i)):
            continue
        for t, label in anchors(b, q.local):
            dest = owner(b, t, i)
            if not dest or not stored(b, i, t.m) or label != b.root(q.local):
                continue
            for target, steps in leaves(b, q, label):
                hits = [explain(b, t, ix, [words]) for ix, words in steps]
                if not all(hits) or any(a[k][0] + a[k][1] > z[k][0]
                                        for a, z in zip(hits, hits[1:]) for k in (1, 2)):
                    continue
                ids = [n for ix, _ in steps for n in ix]
                state(b, ids, [dest, *hits], "constructor moved to " + target, [i])


def vector_claims(b, parts, single):
    """An explicit element index is mandatory. For 'respectively'
    require both calls and both moves, in the proved order.
    """
    if not 1 <= len(parts) <= 2:
        return
    parts = sorted(parts, key=lambda m: m.pos)
    strings = []
    for x in parts:
        if result := string_result(b, x):
            strings.append((x, result, x, ""))
            continue
        q = positional(b, x.writer)
        if q and q.shape["kind"] == "enum" and q.shape["arity"] == 1:
            a = member(b, q, 0)
            if a and (result := string_result(b, a)):
                strings.append((x, result, a, q.shape["name"]))
            continue
        q = literal(b, x.writer)
        if q and q.shape["kind"] == "tuple" and len(parts) == 1:
            for pos in q.operands:
                a = member(b, q, pos)
                if not a:
                    continue
                if result := string_result(b, a):
                    yield (*a.ids, *x.ids), [f"{result}’s result moves into tuple field {pos}.",
                                            f"The tuple moves into vector element {x.pos}."], []
                    continue
                # Check the *other* constructor too. "(Some(...), None)"
                # cannot be inferred from seeing a single Some.
                if (pos or q.shape["arity"] != 2
                        or b.events[a.writer]["type"] != "std::option::Option<std::string::String>"):
                    continue
                z = member(b, q, 1)
                payload = positional(b, a.writer)
                absent = z and b.events[z.writer].get("aggregate")
                if (not z or not payload or payload.shape["name"] != "Some"
                        or payload.shape["arity"] != 1 or not absent or absent["kind"] != "enum"
                        or absent["adt"] != "Option" or absent["name"] != "None" or absent["arity"]
                        or b.events[z.writer]["type"] != b.events[a.writer]["type"]
                        or b.source(z.writer) != "None"):
                    continue
                c = member(b, payload, 0)
                if c and (result := string_result(b, c)):
                    yield (*c.ids, *x.ids), [f"{result}’s result moves into Some.",
                        f"The tuple (Some(…), None) moves into vector element {x.pos}."], [*a.ids, *z.ids]
            continue
        if desc := constructed(b, x):
            yield x.ids, [f"{desc} moves into element {x.pos} of the vector."], []
    if len(strings) == 1:
        x, fn, a, tag = strings[0]
        suffix = f"{tag} in " if tag else ""
        yield a.ids, [f"{fn}’s result moves into {suffix}vector element {x.pos}."], list(x.ids if tag else ())
    if len(strings) == 2:
        (x, fn, a, left), (y, gn, c, right) = strings
        if (x.outer == y.outer and left == right and x.pos < y.pos
                and path_to(b, a.writer, c.writer)):
            if not left and single:
                yield (*a.ids, *c.ids), [f"{fn}’s and {gn}’s results move to elements "
                                           f"{x.pos} and {y.pos}, respectively."], []
                return
            prefix = "vector " if not left else f"{left} in "
            yield (*a.ids, *c.ids), [f"The results of {fn} and {gn} move into {prefix}elements "
                    f"{x.pos} and {y.pos}, respectively."], list((*x.ids, *y.ids) if left else ())


def vectors(b):
    from rv3_link_nested import argument, endpoint
    for i in b.kind["CallResult"]:
        if b.events[i].get("callee") != "std::boxed::box_assume_init_into_vec_unsafe":
            continue
        j = sole(b, i, READS)
        if j is None or not unique_move(b, i, j) or not b.reasons.get(j):
            continue
        c = call(b, j)
        if not ordinary(b, c) or not argument(b, c, i, j):
            continue
        parts = list(vec_parts(b, i))
        if not parts:
            continue
        placed = [(t, path, dict(unbound="fn")) for t in b.lines[c.written[8]]
                  if (path := endpoint(b, c, t.m))]
        recipient = b.events[c.result]["place"]
        if not recipient["projection"]:
            placed.extend((t, [c.result], {}) for t, _ in anchors(
                b, recipient["local"], roles=(), ends=(1,)) if on_site(b, c.result, t.m))
        for t, rest, where in placed:
            dest = owner(b, t, j)
            needed = {i, j} if where else {i, j, c.result}
            if (not dest or not on_site(b, i, t.m) or not on_site(b, j, t.m)
                    or not any(needed <= set(b.conclusions[k][0]) and dest in b.conclusions[k][1]
                               for k in b.reasons[j])):
                continue
            for ids, text, via in vector_claims(b, parts, len(c.block["arguments"]) == 1):
                hit = explain(b, t, ids, text)
                if hit and all(sum(a) <= z[0] for a, z in zip(hit[1:], dest[1:], strict=True)):
                    state(b, ids, [hit, dest], "constructor moved to vector element before call",
                          [parts[0].outer, i, j, *rest, *via], **where)


def call_product(b, c, j):
    """Require the written argument, call slot, and whole-value MoveOut.
    No result receipt or transfer into another call is inferred.
    """
    from rv3_link_arguments import writer
    read = b.events[j]
    pos = read["ordinal"]
    actual = c.argument(pos - 1)
    if not actual or not pos or c.args.get(pos) != j or read["op"] != "Call":
        return
    i = writer(b, j, list(actual[:2]))
    if (i is None or not unique_move(b, i, j) or not b.events[i].get("aggregate")
            or c.block["arguments"][pos - 1] != b.site(i)):
        return
    if c.block.get("method"):
        if (pos != 1 or c.written[-1] != "method" or c.written[-2] != len(c.block["arguments"])
                or actual[0] != c.written[0] or actual[1] >= c.written[6]):
            return
        suffix = " as its receiver"
    else:
        number = c.written_position(pos)
        if not number or number[0] != pos:
            return
        suffix = "" if number[1] == 1 else f" as argument {pos}"
    root = literal(b, i)
    if not root:
        return
    ix = [i, j]
    q = root
    array = root.shape["kind"] == "array"
    if array:
        if root.shape["arity"] != 1 or not (inner := member(b, root, 0)):
            return
        q = literal(b, inner.writer)
        if not q or q.shape["kind"] != "tuple":
            return
        ix.extend(inner.ids)
    n = q.shape["arity"]
    if (not 1 <= n <= 3 or set(q.operands) != set(range(n))
            or q.shape["kind"] not in {"tuple", "struct"}):
        return
    parts = []
    for slot in range(n):
        x = member(b, q, slot)
        if not x or not (text := constructed(b, x)):
            return
        parts.append((x, text))
        ix.extend(x.ids)
    captions = []
    if q.shape["kind"] == "tuple":
        if n not in (2, 3):
            return
        values = [name for x, name in parts]
        subject = "The array" if array else "The tuple"
        joined = " and ".join([", ".join(values[:-1]), values[-1]])
        fields = "0 and 1" if n == 2 else "0, 1 and 2"
        captions.append(f"{joined} move into tuple fields {fields}, respectively.")
        if array:
            captions.append("The tuple moves into element 0.")
    else:
        subject = "The " + q.shape["adt"]
        parts.sort(key=lambda pair: pair[0].span)
        for x, text in parts:
            captions.append(f"{text} moves into field {q.shape['fields'][x.pos]}.")
    captions.append(f"{subject} moves to {c.target()}{suffix}.")
    return ix, captions


def packed(b):
    from rv3_link_nested import endpoint
    for i in b.kind["CallResult"]:
        c = call(b, i)
        if not ordinary(b, c) or c.result != i:
            continue
        choice = only(pack for j in c.args.values() if (pack := call_product(b, c, j)))
        if not choice:
            continue
        t = only(t for t in b.lines[c.written[8]] if endpoint(b, c, t.m))
        if not t:
            continue
        ids, text = choice
        hit = explain(b, t, ids, text)
        if hit:
            state(b, ids, [hit], "constructor moved to packed argument",
                  endpoint(b, c, t.m), unbound="fn")


def temp_drops(b):
    from rv3_destruction import single_runtime
    for site in b.kind["DropSite"]:
        q = b.events[site]["place"]
        l = q["local"]
        if q["projection"] or not b.scratch(l) or not b.reasons.get(site):
            continue
        run = single_runtime(b, site)
        make = b.definition(site)
        if run is None or make is None:
            continue
        for t in b.participants[l]:
            ref = owner(b, t, site)
            if (ref and t.m.role == "dot" and t.m.binding and t.m.binding.local == l
                    and t.m.binding.body == b.body and t.m.handle in b.d.temp_bindings
                    and on_site(b, site, t.m) and owner(b, t, run) == ref):
                yield make, site, run, t, ref


def discarded(b, make, site, run, t, ref):
    q = positional(b, make)
    if (not q or q.shape["kind"] != "enum" or q.shape["arity"] != 1
            or not path_to(b, make, site) or not on_site(b, make, t.m)):
        return
    x = member(b, q, 0)
    if not x or b.events[x.writer]["type"] != "std::string::String":
        return
    c = call(b, x.writer)
    if not ordinary(b, c) or c.result != x.writer or c.written[:2] != x.span:
        return
    tag, parent, fn = q.shape["name"], q.shape["adt"], c.target()
    got = t.match(quote(f"The String returned by {fn} moves into {tag} in a temporary {parent}."),
                  quote(f"{fn}’s result moves into {tag} in a temporary {parent}."),
                  context=qualifier(b, make))
    if agreement(t, got) != "" or not all(on_site(b, i, t.m) for i in x.ids):
        return
    if any(sum(start) > end[0] for start, end in zip(got[1:], ref[1:], strict=True)):
        return
    state(b, [x.writer, make, x.read], [got, ref],
          "constructor moved to discarded variant before destruction", [site, run])


def input_move(b, make, t):
    from rv3_contact import resolved_use
    from rv3_transfers import using, consequence
    a = b.events[make]
    if a["k"] != "Assignment" or a["op"] != "Use" or a["type"] != "std::string::String":
        return
    read = using(b, make)
    if read is None:
        return
    e = b.events[read]
    p = e["place"]
    l = p["local"]
    name = b.root(l)
    if (not name or p["projection"] or not noncopy(e) or e["type"] != a["type"]
            or b.v[l]["ty"] != e["type"] or b.site(read)["macros"] or b.site(read) != b.site(make)
            or not resolved_use(b, l, b.site(read)["span"], True) or b.source(read) != name):
        return
    loss = consequence(b, read, name, "a temporary", t.m.line)
    if loss and on_site(b, read, t.m):
        return name, read, loss


def empty(b, make, site, run, t, ref):
    if not path_to(b, make, site) or not (data := input_move(b, make, t)):
        return
    name, read, loss = data
    step = b.blocks[b.events[site]["at"][0]]
    dest = only(k for k in step["targets"] if not b.blocks[k[0]]["cleanup"])
    result = dest and only(b.peers(dest, "Assignment"))
    if result is None:
        return
    a = b.events[result]
    s = a.get("aggregate")
    code = b.site(result)
    whole = tuple(code["span"])
    # Zero repetition has no MIR read of an array element. Require an
    # actual empty aggregate on the exact normal drop target, plus a HIR
    # initializer containing this expression, not a nearby empty array.
    if (not s or s["kind"] != "array" or s["arity"] or inputs(b, result) != {}
            or a["type"] != "[std::string::String; 0]" or b.site(site) != code or code["macros"]
            or not only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == whole)
            or not whole[0] < b.site(make)["span"][0] < b.site(make)["span"][1] < whole[1]):
        return
    text = t.match(quote(f"The String from {name} moves into a temporary for the empty array."),
                   quote(f"Move from {name} into a temporary for the empty array."),
                   context=qualifier(b, make))
    if agreement(t, text) == "" and all(sum(a) <= z[0] for a, z in zip(text[1:], ref[1:], strict=True)):
        state(b, [make, read], [loss, text, ref], "constructor moved to temporary for zero repeat",
              [result, site, run])


def singleton(b):
    for i in b.kind["Assignment"]:
        a = b.events[i]
        p = a["place"]
        l = p["local"]
        if (a["op"] != "Repeat" or a["type"] != "[std::string::String; 1]"
                or p["projection"] or a["type"] != b.v[l]["ty"] or not b.root(l)
                or b.site(i)["macros"] or only(b.defs[l]) != i):
            continue
        j = only(b.peers(a["at"], READS))
        if j is None or b.events[j]["op"] != "Repeat" or b.events[j]["ordinal"] != 0:
            continue
        make = b.definition(j)
        if make is None or not unique_move(b, make, j):
            continue
        for t, label in anchors(b, l):
            data = input_move(b, make, t)
            if not data or not stored(b, i, t.m) or label != b.root(l):
                continue
            name, read, loss = data
            got = t.match(quote(f"The String moves from {name} to {label}[0]."),
                          quote(f"Move from {name} to {label}[0]."), context=qualifier(b, i))
            if agreement(t, got) == "" and on_site(b, j, t.m):
                state(b, [make, read, j], [loss, got], "constructor moved to only array element", [i])


def prepared(b, make, site, run, t, ref):
    """Confirm both outcomes on the same prepared String. The question
    written in the success clause must be the one inside argument two.
    The source loss and the residual's retained destructor stay mandatory.
    """
    from rv3_link_o_questionends import branch
    from rv3_paths import outcomes
    from rv3_results import parameter
    data = input_move(b, make, t)
    if not data:
        return
    name, read, loss = data
    source = b.by_target[loss[0]]
    sent = sole(b, make, READS)
    if (sent is None or b.events[sent]["op"] != "Call" or b.events[sent]["ordinal"] != 1
            or not noncopy(b.events[sent]) or b.definition(sent) != make
            or b.events[sent]["type"] != "std::string::String"):
        return
    c = call(b, sent)
    if (not ordinary(b, c) or c.args.get(1) != sent or c.written_position(1) != (1, 2)
            or c.written_position(2) != (2, 2) or c.written[-1] != "call"
            or c.block["arguments"][0] != b.site(make)
            or not on_site(b, sent, source.m) or not on_site(b, sent, t.m)):
        return
    fn, param = c.target(), parameter(c, 1)
    callee = only(w for w in b.d.bodies.values() if w["name"] == c.block["callee"])
    if not param or not callee or fn != callee["name"]:
        return
    formal = callee["vars"][1]
    if (formal["ty"] != b.events[sent]["type"] or formal["copy_type"] or not formal["arg"]
            or not only(h for h in b.d.hir["parameter"] if h[4:] == (callee["body"], 0)
                        and list(h[:2]) == formal["source"]["span"])):
        return
    route = branch(b, site)
    if not route:
        return
    test, residual, via = route
    case = only(x for x in outcomes(b, b.events[sent]["at"][0])
                if x[:2] == ("variant", "Continue") and x[2] == residual[2] and x[4] == residual[4])
    if (not case or case[3] == residual[3] or c.argument(1)[:2] != tuple(test.site["span"])
            or not path_to(b, make, sent, case) or not path_to(b, make, test.result)):
        return
    check = b.source(test.result)
    code = f"If {check} succeeds, "
    # The second clause is intentionally conditional even though the
    # dot describing the loss of the *first* argument is unconditional.
    def continued(m, seq, start, width):
        return width == 2 and not seq[start][0] and seq[start+1][0] == code
    success = source.match([quote("A temporary holds it before the test."),
                            quote(f"the String moves to {param} in {fn}.")],
                           [quote("String in a temporary before the test."),
                            quote(f"it moves to {param} in {fn}.")], context=continued)
    left = t.match(quote(f"It held the String moved from {name}."), quote(f"It held the String from {name}."))
    if not success or not left or agreement(t, left) != "":
        return
    if (any(sum(a) != z[0] for a, z in zip(loss[1:], success[1:], strict=True))
            or any(sum(a) != z[0] or words[a[0]][0] != "When ? takes the early exit, "
                   for a, z, words in zip(ref[1:], left[1:], t.words, strict=True))):
        return
    state(b, [make, read, sent], [loss, success, ref, left], "prepared input and both question outcomes",
          [site, run, c.result, *via])


def constructed_members(b):
    from rv3_link_constructed_routes import routes
    from rv3_link_constructed_window import Window
    b = Window(b)
    bindings(b)
    routes(b)
    vectors(b)
    packed(b)
    singleton(b)
    for drop in temp_drops(b):
        discarded(b, *drop)
        empty(b, *drop)
        prepared(b, *drop)
    b.commit()
