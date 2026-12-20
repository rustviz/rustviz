"""Read the order of a named ? operand and a temporary reborrow.

Use the compiler inventory and the two dispatched styles only. These
observations identify bad readings and cannot grant coverage.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issue_store
from rv3_calls import call
from rv3_contact import on_site, qualifier
from rv3_destruction import single_runtime
from rv3_results import parameter
from rv3_link_try import alternatives, extraction, operator, read_into, source
from rv3_link_try_inputs import dereferenced, exit_receipt
from rv3_link_patterns import path_to
from rv3_observe import Body, only, pointer_targets, quote
from rv3_transfers import using


QUESTION = "question receives operand out of order"
TEMPORARY = "temporary reborrow and drop"


def candidate(words):
    return any("? operator" in s or "via Deref" in s or
               "resulting slice" in s and "drop" in s for s in words)


def questions(b):
    for j in b.kind["CallResult"]:
        if b.blocks[b.events[j]["at"][0]].get("lang") != "TryBranch":
            continue
        op = operator(b, j)
        if not op:
            continue
        c, arg, assignment = op
        read = using(b, assignment)
        if read is None:
            continue
        arms = alternatives(b, c)
        if not arms:
            continue
        yes, no, _ = arms
        prove = dereferenced if b.events[read]["place"]["projection"] else source
        for t, (original, passed) in prove(b, c, assignment, read):
            outlets = []
            for n, hit in ((yes[1], extraction(b, yes, t)),
                           (no[1], exit_receipt(b, c, no[1], t))):
                if hit and on_site(b, n, t.m):
                    outlets.append(hit)
            if outlets:
                yield t, (read, assignment, arg, j, yes[1], no[1]), original, passed, outlets


def inspect_questions(b):
    for t, ids, original, passed, outlets in questions(b):
        for s in (0, 1):
            start, size = original[s + 1]
            k, width = passed[s + 1]
            if start + size <= k and all(k + width <= hit[s + 1][0] for hit in outlets):
                b.d.stats["question operand before outcomes"] += 1
            else:
                b.d.flag(t.m, QUESTION, [b.body, ids, original, passed, outlets], s)

def borrowed(b, store):
    e = b.events[store]
    if e["k"] != "Assignment" or e["place"]["projection"]:
        return
    return only(n for n in b.peers(e["at"], "Borrow")
                if b.events[n]["kind"] == "Shared" and issue_store(b, n) == store)


def string_input(b, j):
    c = call(b, j)
    if (not c or c.result != j or c.block.get("call_source") != "OverloadedOperator"
            or c.block["callee"] != "std::ops::Deref::deref" or set(c.args) != {1}
            or c.site["macros"] or c.site["span"] != c.site["callsite"]
            or erased(b.events[j]["type"]) != "&str"):
        return
    arg = c.args[1]
    store = b.definition(arg)
    if (store is None or sole(b, store) != arg or erased(b.events[arg]["type"]) != "&std::string::String"):
        return
    first = borrowed(b, store)
    if first is None:
        return
    a = b.events[first]["place"]
    if a["projection"] == ["deref"]:
        ref = only(b.defs[a["local"]])
        if (ref is None or sole(b, ref) != first or erased(b.events[ref]["type"]) != "&std::string::String"):
            return
        origin = borrowed(b, ref)
        if origin is None:
            return
        a = b.events[origin]["place"]
    else:
        origin = first
    l = a["local"]
    if (not b.scratch(l) or a["projection"] or b.v[l]["ty"] != "std::string::String"
            or b.site(origin)["span"] != c.site["span"]):
        return
    return l, origin, first, arg


def string_flows(b):
    for j in b.kind["CallResult"]:
        if b.events[j].get("callee") != "std::ops::Deref::deref":
            continue
        root = string_input(b, j)
        if not root:
            continue
        l, origin, first, arg = root
        n = sole(b, j)
        if n is None:
            continue
        q = b.events[n]
        if (q["k"] != "Borrow" or q["kind"] != "Shared" or q["place"]["projection"] != ["deref"]
                or q["place"]["local"] != b.events[j]["place"]["local"]):
            continue
        store = issue_store(b, n)
        if store is None:
            continue
        m = sole(b, store)
        if (m is None or b.definition(m) != store or erased(b.events[m]["type"]) != "&str"
                or b.site(n)["span"] != b.site(j)["span"]):
            continue
        end = call(b, m)
        slot = b.events[m].get("ordinal")
        if not end or not slot or end.args.get(slot) != m or not end.target() or end.site["macros"]:
            continue
        argument = end.argument(slot - 1)
        if not argument or list(argument[:2]) != b.site(j)["span"]:
            continue
        drop = only(i for i in b.kind["DropSite"] if b.events[i]["place"] == b.events[origin]["place"])
        if drop is None or single_runtime(b, drop) is None or not path_to(b, m, drop):
            continue
        ids = (origin, first, arg, j, n, store, m, drop)
        t = only(t for t in b.target if t.m.role == "dot" and t.m.binding and
                 t.m.binding.body == b.body and t.m.binding.local == l and
                 t.m.binding in b.d.temp_bindings.values() and all(on_site(b, i, t.m) for i in ids))
        if t:
            yield t, ids, end, slot


def extracted(b, t, origin):
    """Connect Continue.0 to this exact temporary before its autoref."""
    assign = b.definition(origin)
    if assign is None or b.events[assign]["k"] != "Assignment":
        return
    n = using(b, assign)
    if n is None or not read_into(b, assign, n):
        return
    for j in b.kind["CallResult"]:
        if b.blocks[b.events[j]["at"][0]].get("lang") != "TryBranch":
            continue
        op = operator(b, j)
        arms = op and alternatives(b, op[0])
        if not arms:
            continue
        yes = arms[0]
        if (b.events[yes[0]]["place"] == b.events[n]["place"] and b.reaches(yes[0], n)
                and on_site(b, yes[1], t.m)):
            return extraction(b, yes, t)


def readings(b, t, ids, end, slot):
    j, drop = ids[3], ids[-1]
    site = end.target()
    formal = parameter(end, slot)
    if formal:
        full = f"{formal} in {site} receives an immutable reborrow of the resulting slice."
        where = f"{formal} in {site}"
    else:
        full = f"{site} reborrows the resulting slice immutably."
        where = site
    short = f"Immutable reborrow of the resulting slice for {where}."
    stop = t.match(quote("Rust drops this temporary here."), "[Tt]his temporary dropped\\.",
                   context=qualifier(b, drop))
    use = t.match([quote("Rust uses Deref to coerce &String to &str."), quote(full)],
                  ["[Cc]" + quote("oercion from &String to &str via Deref."), quote(short)],
                  context=qualifier(b, j))
    return extracted(b, t, ids[0]), use, stop


def inspect_strings(b):
    for t, ids, end, slot in string_flows(b):
        first, use, stop = readings(b, t, ids, end, slot)
        # The two styles share the successful recognition. If either
        # reading has changed, report the pair once.
        if not (use and stop):
            b.d.flag(t.m, TEMPORARY, [b.body, ids, first, use, stop])
            continue
        for s in (0, 1):
            if (sum(use[s + 1]) <= stop[s + 1][0]
                    and (not first or sum(first[s + 1]) <= use[s + 1][0])):
                b.d.stats["string reborrow before drop"] += 1
                if first:
                    b.d.stats["success before string reborrow"] += 1
            else:
                b.d.flag(t.m, TEMPORARY, [b.body, ids, first, use, stop], s)

def inspect(d):
    if not any(m.hit and candidate(m.words) for m in d.marks):
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        b = Body(d, raw, targets)
        inspect_questions(b)
        inspect_strings(b)
