"""A pattern borrows a part into a reference binding.

A ref mut subpattern identifies the projection itself. The arrow names
that projection and its recipient. Require the resolved scrutinee, its
mutability, the actual Ref assignment and the separate binding dot.
"""
import re

from rv3_contact import column
from rv3_inventory import loc
from rv3_link_branch_ends import decision
from rv3_link_o_projections import creation, measured, receive, selected
from rv3_link_variants import details, unchanged
from rv3_observe import only
from rv3_paths import outcomes


def nested(b, i, key, use, label, steps):
    """Each discriminant must inspect exactly the prefix already selected."""
    q = b.events[i]
    l = q["place"]["local"]
    if (len(steps) != 4 or q["fields"] != ["0", "0"]
            or not all(isinstance(step, dict) for step in steps)):
        return
    via, tags = [], []
    for j in (0, 2):
        if "downcast" not in steps[j] or steps[j + 1] != {"field": 0}:
            return
        src = dict(local=l, projection=steps[:j])
        case = only(c for c in outcomes(b, q["at"][0]) if c[0] == "variant"
                    and b.events[c[4]]["input"] == src)
        if not case or not (test := decision(b, *case[2:4])) or test[0] != case:
            return
        op = b.events[case[4]]
        variant = only(v for v in op["variants"] if v["index"] == steps[j]["downcast"])
        if (not variant or variant["arity"] != 1 or variant["name"] != case[1]
                or tuple(b.site(case[4])["span"]) != use[:2] or not unchanged(b, case[4], i)):
            return
        if j == 0:
            outer = case
            root = (key.start, key.stop, key.line, key.line, b.owner, ":")
            cases = [h[6:] for h in b.d.hir["case"] if h[:6] == root]
            expected = [(v["index"], v["name"], v["arity"], int(v["destructor"])) for v in op["variants"]]
            if (sorted(cases) != sorted(expected)
                    or only(h[8] for h in b.d.hir["payload"] if h[:8] == (*root, variant["index"], 0)) != 0):
                return
        else:
            # At the inner level the enum is resolved by MIR. Restrict
            # this form to a complete binary table with distinct tags.
            variants = [(v["index"], v["name"], v["tag"], v["arity"]) for v in op["variants"]]
            if (variants not in ([(0, "None", "0", 0), (1, "Some", "1", 1)],
                                 [(0, "Ok", "0", 1), (1, "Err", "1", 1)])
                    or outer not in outcomes(b, op["at"][0])):
                return
        tags.append(variant["name"])
        label = "the " + variant["name"] + " part of " + label
        via.extend(test[1])
    start, stop = b.v[q["store"]["local"]]["pattern"]["span"]
    written = b.d.source[start:stop].decode()
    shape = r"(?:\w+::)*" + re.escape(tags[0]) + r"\(\s*" + re.escape(tags[1])
    if re.fullmatch(shape + r"\(\s*" + re.escape(b.source(i)) + r"\s*\)\s*\)", written):
        return label, via


def fixed_array(b, i, label, steps, ty):
    q = b.events[i]
    l = q["place"]["local"]
    seq = re.fullmatch(re.escape("[" + ty + "; ") + r"(\d+)\]", b.v[l]["ty"])
    if (not seq or q["fields"] or len(steps) != 1 or not isinstance(steps[0], dict)
            or "constant_index" not in steps[0]):
        return
    part = steps[0]["constant_index"]
    length = int(seq[1])
    index = part["offset"]
    if part["from_end"] or part["min_length"] != length or not 0 <= index < length:
        return
    start, stop = b.v[q["store"]["local"]]["pattern"]["span"]
    # Accept just a flat pattern with one ref binding per index.
    pat = b.d.source[start:stop].decode()
    if not re.fullmatch(r"\[\s*ref (?:mut )?\w+(?:\s*,\s*ref (?:mut )?\w+)*\s*,?\s*\]", pat):
        return
    parts = list(re.finditer(r"ref (?:mut )?\w+", pat))
    if len(parts) != length or not pat.isascii():
        return
    a, z = parts[index].span()
    if b.site(i)["span"] == [start + a, start + z]:
        return label + "[" + str(index) + "]", []


def slot(b, i):
    """Check the subpattern boundaries against the front, back and rest offsets."""
    e = b.events[i]
    start, stop = b.v[e["store"]["local"]]["pattern"]["span"]
    pattern = b.d.source[start:stop].decode()
    if not pattern.isascii() or not re.fullmatch(r"\[[\s\w,.@]+\]", pattern):
        return
    parts = [s.strip() for s in pattern[1:-1].split(",")]
    if parts[-1] == "":
        parts.pop()
    if not all(re.fullmatch(r"\w+|(?:\w+\s*@\s*)?\.\.", s) for s in parts):
        return
    name = b.root(e["store"]["local"])
    pos = only(j for j, s in enumerate(parts) if s.partition("@")[0].strip() == name)
    gaps = [j for j, s in enumerate(parts) if s.endswith("..")]
    if pos is None or len(gaps) > 1 or name != b.source(i):
        return
    field = 1 + sum(len(p) + 1 for p in pattern[1:-1].split(",")[:pos])
    begin = start + pattern.index(name, field)
    if b.site(i)["span"] != [begin, begin + len(name)]:
        return
    if gaps == [pos]:
        return {"subslice": {"from": pos, "to": len(parts) - 1 - pos, "from_end": True}}
    back = bool(gaps and pos > gaps[0])
    return {"constant_index": {"offset": len(parts) - pos if back else pos,
                               "min_length": len(parts) - len(gaps), "from_end": back}}


def split(b, i, label):
    """In a mutable split, replay each earlier loan from that same pattern."""
    q = b.events[i]
    l = q["place"]["local"]
    src = b.v[l]["ty"]
    if q["kind"] != "Mut { kind: Default }" or not re.fullmatch(r"&mut \[.+\]", src):
        return
    bb, pos = q["at"]
    pat = b.v[q["store"]["local"]]["pattern"]
    borrowers = sorted((u for u in b.users[l] if b.events[u]["at"][0] == bb
                        and b.events[u]["at"][1] <= pos), key=lambda u: b.events[u]["at"][1])
    if len(borrowers) < 2 or borrowers[-1] != i:
        return
    # One front element, optionally the intervening range, then
    # optionally a last element. Require the complete disjoint prefix.
    element = src[6:-1]
    via = []
    for index, u in enumerate(borrowers):
        e = b.events[u]
        case = creation(b, u) if e["k"] == "Borrow" else None
        if not case or case[4] or e["fields"] or e["kind"] != q["kind"]:
            return
        p = e["place"]["projection"]
        w = b.v[case[2]]
        if (w.get("pattern") != pat or e["at"] != [bb, 1 + 2 * index] or w["immutable_ref"]
                or len(p) != 2 or p[0] != "deref" or not isinstance(p[1], dict) or p[1] != slot(b, u)
                or b.at.get(loc([bb, 2 * index]))):
            return
        if index == 0:
            first = p[1].get("constant_index")
            if not first or first["offset"] or first["from_end"] or first["min_length"] not in (1, 2):
                return
            count = first["min_length"]
            test = measured(b, u, count)
            if not test:
                return
            via.extend(test)
            op = b.events[test[1]]["operator"]
            if not (op == "Ge" or op == "Eq" and count == 2):
                return
            name = None
            expect = "&mut " + element
        elif index == 1 and op == "Eq":
            if p[1] != {"constant_index": {"from_end": False, "min_length": 2, "offset": 1}}:
                return
            name = "(*" + label + ")[1]"
            expect = "&mut " + element
        elif index == 1:
            if p[1] != {"subslice": {"from_end": True, "from": 1, "to": count - 1}}:
                return
            name = "the slice of *" + label + (" excluding the first 1 and last 1 elements"
                                            if count == 2 else " starting at 1")
            expect = src
        elif index == 2 and op == "Ge" and count == 2:
            if p[1] != {"constant_index": {"from_end": True, "min_length": 2, "offset": 1}}:
                return
            name = "the last element of *" + label
            expect = "&mut " + element
        else:
            return
        if w["ty"] != expect:
            return
        if u != i:
            via.extend((u, case[0]))
    return name, via


def slice_part(b, i, label, steps, ty):
    q = b.events[i]
    l = q["place"]["local"]
    v = b.v[l]
    if (q["fields"] or not v["ref"] or len(steps) != 2
            or steps[0] != "deref" or not isinstance(steps[1], dict) or steps[1] != slot(b, i)):
        return
    if not v["immutable_ref"]:
        return split(b, i, label)
    if q["kind"] != "Shared":
        return
    elem = steps[1]
    name = "*" + label
    if "subslice" in elem:
        op = elem["subslice"]
        start, end = op["from"], op["to"]
        if (not op["from_end"] or start <= 0 or end <= 0 or v["ty"] != "&" + ty
                or not re.fullmatch(r"\[.+\]", ty)):
            return
        count = start + end
        text = f"the slice of {name} excluding the first {start} and last {end} elements"
    elif "constant_index" in elem:
        op = elem["constant_index"]
        count, end = op["min_length"], op["offset"]
        if not op["from_end"] or not 1 < end <= count or v["ty"] != "&[" + ty + "]":
            return
        text = f"element {end} from the end of {name}"
    else:
        return
    via = measured(b, i, count)
    if via and b.events[via[1]]["operator"] == "Ge":
        return text, via


def part(b, i, m, key, use, written):
    if written:
        return
    q = b.events[i]
    steps = q["place"]["projection"]
    l, k = key.local, q["store"]["local"]
    v, w = b.v[l], b.v[k]
    label = column(b, l, m, 0)
    shared = q["kind"] == "Shared"
    prefix = "&" if shared else "&mut "
    if (q["kind"] not in ("Shared", "Mut { kind: Default }") or not label
            or not w["ty"].startswith(prefix) or w["immutable_ref"] != shared
            or not only(row for row in b.d.hir["use"] if row[4] == b.owner and row[:2] == use[:2])):
        return
    for case in outcomes(b, q["at"][0]):
        switch = b.blocks[case[2]]
        if (not switch["checked"] or not switch["real"] or switch["cleanup"]
                or switch["targets"] != switch["checked_targets"] or [case[3], 0] not in switch["targets"]):
            return
    ty = w["ty"][len(prefix):]
    if v["ref"]:
        if result := slice_part(b, i, label, steps, ty):
            return result[0], None, result[1], "slice pattern"
        return
    if (not shared and not only(h for h in b.d.hir["editable"] if h[:2] == use[5:7] and h[-1])
            or not re.fullmatch(r"ref\s+" + ("" if shared else r"mut\s+") + re.escape(b.root(k)), b.source(i))):
        return
    if result := fixed_array(b, i, label, steps, ty):
        return result[0], None, result[1], "fixed array pattern"
    if result := nested(b, i, key, use, label, steps):
        return result[0], None, result[1], "nested variant pattern"
    if (shared or len(steps) != 2 or not isinstance(steps[0], dict) or "downcast" not in steps[0]
            or not isinstance(steps[1], dict) or "field" not in steps[1]):
        return
    data = details(b, i, key)
    if not data or data[0] or data[4] or not data[5] or q["fields"] != [str(data[1])]:
        return
    if isinstance(data[1], str):
        name = data[1] + " in the " + data[2] + " variant of " + label
        via = data[5]
    else:
        result = selected(b, i, key, label, False, ty)
        if not result:
            return
        name, via = result
    return name, None, via, "ref mut pattern"


def run(b):
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (case := creation(b, i)):
            continue
        if not case[-1] and not b.events[case[0]]["auto_ref"]:
            receive(b, i, *case, project=part)
