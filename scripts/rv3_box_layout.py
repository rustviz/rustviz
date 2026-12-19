"""Check the allocation premise at Box moves and destructor sites.

The independent rustc driver prints the byte layout at the declaration.
The presence of an elaborated Box::drop call only proves a destructor.
"""
import re


def layout(d, raw, place):
    if place["projection"]:
        return
    local = place["local"]
    var = raw["vars"][local]
    if not var["ty"].startswith("std::boxed::Box<"):
        return
    names = [n for n in var["names"] if n["place"] == place]
    if len(names) != 1:
        return
    n, = names
    x, y = n["source"]["callsite"]
    owner = raw["body"]
    ids = [(a, z) for a, z, _, _, body, _, name in d.hir["definition"]
           if body == owner and x <= a < z <= y and name == n["name"]]
    if len(ids) != 1:
        return
    (a, z), = ids
    # A match guard's &Box scratch reference can have the same
    # definition span as the Box. Match the MIR local as well.
    keys = [k for k in d.bindings[n["name"]]
            if (k.body, k.local, k.start, k.stop, k.name) == (owner, local, a, z, n["name"])]
    if len(keys) != 1 or d.source[a:z].decode().removeprefix("r#") != n["name"]:
        return
    key, = keys
    found = [size for i, j, _, _, body, size, name in d.hir["box_size"]
             if (i, j, body, name) == (a, z, owner, key.name)]
    if len(found) == 1 and (found[0] == "unknown" or type(found[0]) is int and found[0] >= 0):
        return key, found[0]


def payload_size(b, place):
    resolved = layout(b.d, b.raw, place)
    if resolved:
        return resolved[1]


def expected(m, name, nonzero):
    """A move leaves the owner in place. Its payload may still be missing."""
    full, brief = m.words
    counts = [len(re.findall(r"\b(?:its allocation|[Aa]llocation still|Box allocation)\b", s))
              for s in m.words]
    if counts[0] != counts[1] or bool(counts[0]) != nonzero:
        return False
    if m.role in ("line", "branch_line"):
        a = "it still owns its allocation." if nonzero else "you still own the Box."
        b = "Allocation still owned." if nonzero else "You still own the Box."
        if (counts[0] != int(nonzero) or full.count(f"You can’t read {name}, but {a}") != 1
                or brief.count("No whole use. " + b) != 1):
            return False
        for when in ("were", "may have been"):
            if (re.search(rf"\b[Tt]he contents of {re.escape(name)} {when} moved out\.", full)
                    and re.search(rf"\b[Cc]ontents {when} moved out of {re.escape(name)}\.", brief)):
                return True
        # A partial move states the field(s), not the whole payload.
        return all("moved out." in s and not re.search(r"\b[Cc]ontents ", s) for s in m.words)
    if m.role != "dot":
        return False
    if nonzero:
        for label in (name, "*" + name):
            # Different normal departures can repeat the allocation
            # sentence on one physical target. Check every occurrence.
            long = full.count(f"Rust frees the Box allocation for {label} without dropping its contents.")
            short = len(re.findall(rf"\b[Oo]nly the Box allocation for {re.escape(label)} is freed\.", brief))
            short += brief.count(f"Only the Box allocation is freed. This counts as a use of {label}.")
            if long == short == counts[0]:
                return True
        return False
    if (f"The contents of {name} aren’t dropped." in full and
            f"No drop of {name}’s contents." in brief):
        return True
    for label in (name, "*" + name):
        if (f"Rust drops the Box for {label} without dropping its contents." in full
                and (f"only the Box for {label} is dropped." in brief or
                     f"Only the Box is dropped. This counts as a use of {label}." in brief)):
            return True
    return False


_CLAIM = re.compile(r"\b(?:its allocation|[Aa]llocation still|Box allocation|own the Box|"
                    r"Rust drops the Box for)\b|[Tt]he contents of \S+ aren’t dropped\.|"
                    r"[Nn]o drop of \S+’s contents\.")


def inspect(d):
    for m in d.marks:
        if not any(_CLAIM.search(s) for s in m.words):
            continue
        k = m.binding
        resolved = k and layout(d, d.bodies[k.body], dict(local=k.local, projection=[]))
        if (not resolved or resolved[0] != k or not m.handle
                or m.endpoints != (m.handle, None)
                or m.column.rstrip("₀₁₂₃₄₅₆₇₈₉") != k.name):
            d.flag(m, "Box layout", "owner or payload layout unresolved")
            continue
        size = resolved[1]
        positive = size not in (0, "unknown")
        if not expected(m, m.column, positive):
            d.flag(m, "Box layout", {"binding": [k.body, k.local], "payload bytes": size})
        else:
            d.stats["nonzero Box payload" if positive else "Box without size premise"] += 1
