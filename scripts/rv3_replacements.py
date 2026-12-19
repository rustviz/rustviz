"""Read a replacement on a participant's existing dot.

The Drop operation, its retained runtime destructor, and the write
all refer to the *same* place. Changing a subscript, an operand, or
the side of the success edge must break this chain. Check the name
on the screen against both the HIR path and the raw MIR recipient.
"""
import re
from rv3_observe import only, quote, READS


def plain_drop(b, site):
    """Single unconditional retained drop, allowing a fresh pointer copy."""
    e = b.events[site]
    j = only(b.peers(e["at"], "RuntimeDrop"))
    if j is None:
        return
    run = b.events[j]
    if run["cleanup"] or not run["glue"] or run.get("guard") or run.get("variant_gate"):
        return
    actual = run["place"]
    if run.get("pointer"):
        # Reconstruct DerefSeparator instead of comparing only the
        # supplied recovery result to the pre-elaboration place.
        bb, end = run["runtime"]
        for step in run["pointer"]["path"]:
            if (actual["local"] < len(b.v) or step["op"] != "Copy"
                    or step["at"][0] != bb or not step["at"][1] < end
                    or actual["projection"][:1] != ["deref"]
                    or step["dest"] != dict(local=actual["local"], projection=[])):
                return
            original = step["input"]
            actual = dict(local=original["local"], projection=original["projection"] + actual["projection"])
            end = step["at"][1]
        if actual != run["pointer"]["place"]:
            return
    return j if actual == e["place"] else None


def receiving_binding(b, at, slot):
    """Require both a tap on the receiver and a flow to this pointer."""
    chain = []
    calls = []
    l = slot["local"]
    stop = at
    while b.scratch(l):
        i = only(j for j in b.defs[l] if not b.events[j]['place']['projection'])
        if i is None or i in chain or not b.reaches(i, stop):
            return
        chain.append(i)
        rec = b.events[i]
        if rec["place"]["projection"]:
            return
        if rec["k"] == "CallResult" and b.blocks[rec["at"][0]].get("method"):
            start = only(j for j in b.peers(rec["at"], READS) if b.events[j]["ordinal"] == 1)
            calls.append(rec["callee"])
        elif rec["k"] == "Assignment" and rec["op"] == "Ref":
            start = only(b.peers(rec["at"], ("Borrow", "Reservation")))
        else:
            return
        if start is None:
            return
        l = b.events[start]["place"]["local"]
        stop = start
    if b.root(l):
        return l, calls


def incoming(b, move):
    i = b.definition(move)
    if i is None:
        return
    e = b.events[i]
    if e["k"] == "CallResult" and e["callee"]:
        call = b.source(i).partition("(")[0]
        if (re.fullmatch(r"(?:\w+::)*\w+", call)
                and call.split("::")[-1] == e["callee"].split("::")[-1]):
            return call + "’s result", [i], None
    elif e["op"] == "Aggregate":
        a = e.get("aggregate")
        if a and a["kind"] == "enum":
            # Only the constructor here. The contents of the new
            # enum still require separate proof for every operand.
            return "the new " + a["name"] + " value", [i], None
    elif e["op"] == "Use":
        j = only(b.peers(e["at"], "Move"))
        if j is not None:
            s = b.events[j]
            l = s["place"]["local"]
            label = b.root(l)
            if label and not s["place"]["projection"] and not s["copy_type"] and s["move_out"]:
                return "the value moved from " + label, [j, i], l


def replacement(b, site):
    e = b.events[site]
    p = e["place"]
    if (not e["replace"] or not e["glue"] or p["projection"][:1] != ["deref"]
            or b.root(p["local"])):
        return
    run = plain_drop(b, site)
    writes = e["normal"]
    if (run is None or writes[1] != 0 or b.pred[tuple(writes)] != {tuple(e["at"])}):
        return
    store = only(b.peers(writes, "Assignment", p))
    mv = only(b.peers(writes, "Move"))
    if (store is None or mv is None or b.events[store]["op"] != "Use"
            or b.events[mv]["copy_type"] or not b.events[mv]["move_out"]
            or b.site(site)["span"] != b.site(store)["span"] or b.site(site)["macros"]):
        return
    origin = incoming(b, mv)
    if origin is None:
        return
    what, inputs, provider = origin
    lhs = b.source(site, "span")
    l = p["local"]
    guard = False
    if b.v[l].get("static"):
        if provider is None or b.v[l].get("item") != lhs:
            return
        subject = provider
        calls = []
        a, z = b.site(inputs[0])["callsite"]
    else:
        bound = receiving_binding(b, site, p)
        if not bound:
            return
        subject, calls = bound
        guard = any(f in {"std::cell::RefCell::<T>::borrow_mut", "core::cell::RefCell::<T>::borrow_mut"}
                    for f in calls)
        a, z = b.site(site)["span"]
    x = quote(lhs)
    val = quote(what)
    brief = [r"[Oo]ld value in " + x + r" dropped\.", r"The assignment stores " + val + r"\."]
    full = r"Rust drops the old value in " + x + " before storing " + val + r"\."
    if guard:
        anchor = quote(("*" if b.v[subject]["ref"] else "") + b.root(subject))
        full = r"[Uu]sing the mutable RefCell borrow via " + anchor + ", " + full
        brief.insert(0, r"[Tt]he write uses the RefMut from " + anchor + r"\.")
    for target in b.participants[subject]:
        m = target.m
        if m.role != "dot" or m.line != b.rows[site]["line"]:
            continue
        if not any(a <= i < j <= z and owner == b.body and
                   (u, v) == (m.binding.start, m.binding.stop)
                   for i, j, _, _, owner, u, v, *_ in b.d.hir["use"]):
            continue
        leg = b.d.leg(m)
        if m.lane and (not leg or not (leg[0] <= a < z <= leg[1])):
            continue

        def context(mark, seq, i, size):
            if any(s for s, _ in seq[i+1:i+size]):
                return False
            prefix = seq[i][0]
            if not prefix:
                return True
            if not leg:
                return False
            if guard and leg[-1] == "if" and prefix.startswith("When ") and prefix.endswith(" is true, "):
                from rv3_paths import check_path
                through = only(b.peers(writes, "ReferentWrite", p))
                return through is not None and all(
                    check_path(b, event, mark, prefix)
                    for event in (site, run, store, through, mv, *inputs))
            if prefix == "On this path, ":
                return True
            tag = re.fullmatch(r"In the (\w+) arm, ", prefix)
            return bool(tag and re.search(r"\b"+quote(tag[1])+r"\b", b.d.source[leg[8]:leg[9]].decode()))

        receipt = target.match(full, brief, context=context)
        if receipt:
            through = only(b.peers(writes, "ReferentWrite", p))
            b.record([site, run, store, through, mv, *inputs], [receipt], "old referent dropped before replacement",
                         related=(subject,))
            return


def replacements(b):
    for site in b.kind["DropSite"]:
        replacement(b, site)
