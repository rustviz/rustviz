"""Pattern binding contents supplied by the Some arm of Iterator::next.

The receipt identifies where the field ended up. Without explicit
move or copy wording, leave the operand itself open.
"""
import re

from rv3_contact import anchors
from rv3_link_prepared_refs import clause
from rv3_link_updates import dot
from rv3_observe import READS, only, quote
from rv3_paths import check_path, loop_result
from rv3_products import field_of
from rv3_transfers import loop_type, noncopy, payload, tuple_fields, using


def selected(b, i, n, item, *, explicit=False):
    """One coordinate within the selected item, including a leading *."""
    w, e = b.events[i], b.events[n]
    l = w["place"]["local"]
    v = b.v[l]
    ty = v["ty"]
    if (not b.root(l) or not v["user"] or v["guard_ref"] or w["place"]["projection"] or w["fields"]
            or only(b.defs[l]) != i or w["successor"] is not None or w["unsize_slice"]
            or v["needs_drop"] != e["repr"]["glue"]
            or b.site(i) != b.site(n) or loop_type(w["type"]) != ty or loop_type(e["type"]) != ty
            or e["copy_type"] != v["copy_type"] or e["repr"] != w["repr"]
            or not (e["k"] == "Copy" and e["copy_type"] and not e["move_out"] or noncopy(e))):
        return
    path = e["place"]["projection"][2:]
    labels = e["fields"][1:]
    desc = "the iterator item"
    if path[:1] == ["deref"]:
        if e["k"] != "Copy" or not item.startswith("&"):
            return
        path = path[1:]
        item = item[1:].removeprefix("mut ")
        desc = "the value behind " + desc
    if len(path) != len(labels) or e["fields"][:1] != ["0"]:
        return
    for pos, (step, name) in enumerate(zip(path, labels, strict=True)):
        if not isinstance(step, dict) or "field" not in step:
            return
        idx = step["field"]
        if name.isdecimal():
            parts = tuple_fields(item)
            if not parts and (triple := re.fullmatch(r"\(([\w:]+), ([\w:]+), ([\w:]+)\)", item)):
                parts = triple.groups()
            if not parts or not 0 <= idx < len(parts) or name != str(idx):
                return
            item = parts[idx]
        else:
            # Check the named position against rustc's layout and a typed
            # operand constructing that very member in this body.
            values = []
            layout = None
            for q in b.kind["Assignment"]:
                put = b.events[q]
                s = put["aggregate"]
                if explicit and s and s.get("adt") == item == put["type"]:
                    if (s["kind"] != "struct" or s["destructor"] or s["arity"] != len(s["fields"])
                            or s["fields"].count(name) != 1 or s["fields"].index(name) != idx
                            or layout is not None and layout != s["fields"]):
                        return
                    layout = s["fields"]
                if (s and s["kind"] == "struct" and s["adt"] == item == put["type"]
                        and s["arity"] == len(s["fields"]) and 0 <= idx < s["arity"]
                        and s["fields"][idx] == name and not s["destructor"]):
                    # A constant has no separate operand event. Check
                    # its exact position and the complete layout. Only
                    # a final field can use the typed read itself.
                    if explicit and pos == len(path) - 1 and idx in s.get("constants", ()) and e["k"] == "Copy":
                        from rv3_receipts import inputs
                        if s["constants"].count(idx) == 1 and inputs(b, q) is not None:
                            values.append(loop_type(e["type"]))
                    values.extend(b.events[j]["type"] for j in b.peers(put["at"], READS)
                                  if b.events[j]["op"] == "Aggregate" and b.events[j]["ordinal"] == idx)
            item = only(set(values))
            if not item:
                return
        desc = field_of(desc, name)
    if item == ty:
        return desc


def source(b, i, n, *, explicit=False):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    match = payload(b, n)
    if not match:
        return
    case, pos, variant, field, extra = match
    origin = loop_result(b, case)
    if (origin is None or not extra or pos or field or variant["name"] != "Some" or variant["index"] != 1
            or variant["arity"] != 1 or p["projection"][:2] != [dict(downcast=1), dict(field=0)]):
        return
    call = b.events[origin]
    block = b.blocks[call["at"][0]]
    v = b.v[l]
    prefix = "std::option::Option<"
    if (not call["callee"] or call["callee"] != block["callee"] or not call["callee"].endswith("::next")
            or call["place"] != dict(local=l, projection=[])
            or loop_type(call["type"]) != v["ty"] or not v["ty"].startswith(prefix)
            or not v["ty"].endswith(">")):
        return
    # Variant parts enumerate drop paths. A non-Copy field with no
    # drop glue still has an actual MoveOut in the selected operand.
    if noncopy(e):
        if explicit:
            if e["repr"]["glue"]:
                if not v["needs_drop"] or variant["glue"] != [0] or p not in variant["parts"]:
                    return
            elif v["needs_drop"] or variant["glue"] or variant["parts"]:
                return
        elif not any(q["local"] == l and q["projection"][:2] == p["projection"][:2]
                     for q in variant["parts"]):
            return
    item = v["ty"][len(prefix):-1]
    desc = selected(b, i, n, item, explicit=explicit)
    if not desc:
        return

    def sibling(j):
        q = b.events[j]
        if (q["k"] not in READS or q["place"]["projection"][:2] != p["projection"][:2]
                or not any(x != y and isinstance(x, dict) and isinstance(y, dict)
                           for x, y in zip(extra, q["place"]["projection"][2:]))):
            return False
        a = only(b.peers(q["at"], "Assignment"))
        return (a is not None and using(b, a) == j and b.events[a]["place"] != b.events[i]["place"]
                and selected(b, a, j, item))

    if b._reaches(origin, n, sibling=sibling):
        return origin, case[-1], desc


def pattern(b, i, origin, m):
    key = m.binding
    v = b.v[b.events[i]["place"]["local"]]
    pat = v.get("pattern")
    site = b.site(i)
    call = b.site(origin)
    token = (key.start, key.stop)
    if (not pat or pat["macros"] or call["macros"] or site["macros"] or site != v["source"]
            or "Desugaring(ForLoop)" not in pat["lowering"] or pat["callsite"] != call["callsite"]
            or token != tuple(site["span"]) or site["span"] != site["callsite"]
            or not pat["span"][0] <= key.start < key.stop <= pat["span"][1]
            or b.d.by_definition.get((b.body, *token)) != key or m.symbols[0].partition("@")[0] != m.column
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner and h[:2] == token and h[-1] == key.name)
            or not only(h for h in b.d.hir["binding"] if h[:2] == token
                        and h[4:6] == (key.name, "ref" if v["immutable_ref"] else "value"))):
        return False
    cycle = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and list(h[:2]) == pat["callsite"])
    if not cycle or not cycle[0] < pat["span"][0] < pat["span"][1] < call["span"][0] < call["span"][1] < cycle[1]:
        return False
    tokens = b.d.tokens[m.handle]
    return token in tokens or any(h[:2] in tokens and h[4:7] == (b.owner, *token) and h[-1] == key.name
                                  and call["span"][1] < h[0] < h[1] < cycle[1] for h in b.d.hir["use"])


def component_transfers(b):
    """The item receipt now names the source, the mode and the binding.

    The unprefixed transfer is the second sentence on that binding's
    own pattern dot. A neighboring binding can have the opposite mode.
    """
    from rv3_receipts import article, single_phrases

    for i in b.kind["Assignment"]:
        l = b.events[i]["place"]["local"]
        v = b.v[l]
        pat = v.get("pattern")
        if not pat or "Desugaring(ForLoop)" not in pat["lowering"]:
            continue
        n = using(b, i)
        if (n is None or b.rows[n]["rule"] or b.reasons[n] or b.rows[i]["rule"]
                or not (data := source(b, i, n, explicit=True))):
            continue
        origin, tag, desc = data
        mode = b.events[n]["k"]
        if mode not in ("Move", "Copy") or only(b.peers(b.events[n]["at"], "Assignment")) != i:
            continue
        heads = [(a, z) for a, z, via in single_phrases(b, i) if not via]
        ty = v["ty"]
        if ty == "std::string::String":
            heads.append(("now owns a String", "owns a String"))
        elif ty == "std::option::Option<std::string::String>":
            heads.append(("now holds an Option", "holds an Option"))
        elif ty == "&str":
            heads.append(("now holds an immutable reference", "gets an immutable reference"))
        elif not v["needs_drop"] and noncopy(b.events[n]) and ty.isidentifier():
            heads.append(("now holds " + article(ty), "holds " + article(ty)))
        if not heads:
            continue
        for t, name in anchors(b, l):
            m = t.m
            if not dot(b, i, m) or not pattern(b, i, origin, m) or not all(t.words):
                continue
            cue = t.words[0][0][0]
            if (cue != t.words[1][0][0] or not check_path(b, i, m, cue)
                    or cue not in ("On each pass, ", "When this iterator yields an item after another ends, ")
                    and not re.fullmatch(r"When the loop on L\d+ gets an item, ", cue)):
                continue
            head = only(c for a, z in heads
                        if (c := clause(t, cue, quote(f"{name} {a}."), quote(f"{name} {z}."))))
            transfer = quote(f"{mode} from {desc} to {name}.")
            receipt = clause(t, cue, transfer, transfer)
            if head and receipt and all(h == [0, 1] and r == [1, 1]
                                        for h, r in zip(head[1:], receipt[1:], strict=True)):
                b.record([n, i], [head, receipt], "explicit transfer from an iterator item", via=[origin, tag])
                break


def iterator_fields(b):
    component_transfers(b)
    for i in b.kind["Assignment"]:
        n = using(b, i)
        if n is None or b.reasons[i] or b.rows[i]["rule"]:
            continue
        l = b.events[i]["place"]["local"]
        pat = b.v[l].get("pattern")
        if not pat or "Desugaring(ForLoop)" not in pat["lowering"] or not (data := source(b, i, n)):
            continue
        origin, tag, desc = data
        for t, name in anchors(b, l):
            m = t.m
            if not dot(b, i, m) or not pattern(b, i, origin, m) or not t.words[0] or not t.words[1]:
                continue
            cue = t.words[0][0][0]
            if (not cue or cue == "On this path, " or cue != t.words[1][0][0]
                    or not check_path(b, i, m, cue)):
                continue
            ty = b.v[l]["ty"]
            kinds = {"std::string::String": ("now owns a String", "owns a String"),
                     "std::option::Option<std::string::String>": ("now holds an Option", "holds an Option"),
                     "&str": ("now holds an immutable reference", "gets an immutable reference")}
            if ty not in kinds:
                continue
            head = clause(t, cue, *(quote(name + " " + part + ".") for part in kinds[ty]))
            receive = clause(t, cue, quote(f"{name} receives {desc}."), quote(f"Store {desc} in {name}."))
            if head and receive and all(r[0] == 0 and q[0] == 1 for r, q in zip(head[1:], receive[1:], strict=True)):
                b.record([i], [head, receive], "binding receives one field of the iterator item", via=[origin, tag, n])
                break
