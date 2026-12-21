"""Read the final assignment from the independent MIR inventory.

A Ref into _0 and a storage kill on its operand are different events.
Build the exact, checked normal continuation. Never infer either the
source of the reference or a loan end from a shared lifetime.
"""
from dataclasses import dataclass

from rv3_borrows import issued, issue_store
from rv3_boundaries import edges
from rv3_inventory import loc, region_points
from rv3_link_issuance import reference
from rv3_link_o_tracking import tracked
from rv3_observe import only


@dataclass(frozen=True)
class Output:
    issue: int
    store: int
    path: tuple
    cut: int | None


def checked(b, k):
    block = b.blocks[k]
    return (block["real"] and not block["cleanup"] and block["checked"]
            and block["targets"] == block["checked_targets"]
            and block["end"][0] == k and not block.get("invalid"))


def source(site):
    return site and not site["macros"] and not site["lowering"] and site["span"] == site["callsite"]


def contains(b, i, path):
    q = b.events[i]
    table = b.raw["inferred" if q["loan"] is None else "indexed"]
    region = set(region_points(table.get(str(q["region"]), "")))
    return tuple(q["at"]) in region and region.issuperset(path)


def receipt(b, w):
    if w is None:
        return
    e = b.events[w]
    l = e["place"]["local"]
    if (e["k"] != "Assignment" or e["op"] != "Ref" or e["place"]["projection"]
            or e["successor"] or e["fields"] or e["aggregate"] or e["constant"]
            or e["unsize_slice"] or e["input"] is not None or e["operator"] is not None
            or e["repr"] != dict(glue=False, plain=False) or b.v[l]["needs_drop"]
            or b.rows[w]["lane"] != "normal" or not checked(b, e["at"][0])
            or not source(b.site(w)) or l and not b.scratch(l)):
        return
    i = issued(b, w)
    if i is None:
        return
    q = b.events[i]
    if (b.rows[i]["lane"] == "normal" and issue_store(b, i) == w and b.site(i) == b.site(w)
            and q["store"] == e["place"] and q["at"] == e["at"] and contains(b, i, ())
            and b.raw["events"].count(q) == 1 and b.raw["events"].count(e) == 1):
        return i


def suffix(b, w):
    """No change of the return value and no ambiguous exit.

    Check the end against the HIR body, including closure bodies. At
    intermediate statements accept only actual storage deaths. At a
    terminator allow a checked transfer or a drop of another local.
    """
    body = only(x for x in b.d.hir["body"] if x[4] == b.body)
    pt = tuple(b.events[w]["at"])
    path = []
    while body and pt and pt not in path:
        k, r = pt
        block = b.blocks[k]
        end = tuple(block["end"])
        site = b.sites.get(loc(pt))
        if not checked(b, k) or r > end[1] or not source(site):
            return
        if path:
            if pt != end and not site.get("ends_slot"):
                return
            for n in b.at.get(loc(pt), ()):
                op = b.events[n]
                if op["k"] in ("CallerBoundary", "LoanEnd"):
                    continue
                if op["k"] == "ScopeEnd" and site.get("ends_slot") == op["place"]["local"]:
                    continue
                if (op["k"] == "DropSite" and pt == end and op["place"]["local"]
                        and not op["place"]["projection"]):
                    continue
                return
        path.append(pt)
        if pt == end and not block["targets"]:
            if len(path) > 1 and site["span"] == [body[1], body[1]]:
                return tuple(path)
            return
        pt = only(edges(b, list(pt)))


def storage(b, i, path):
    """Match the one BorrowSet kill while its region still reaches Return."""
    q = b.events[i]
    l = q["place"]["local"]
    loan = q["loan"]
    if (loan is None or not b.scratch(l) or q["place"]["projection"] != ["deref"]
            or not b.v[l]["ref"] or b.v[l]["immutable_ref"] or not b.v[l]["ty"].startswith("&mut ")
            or tuple(q["at"]) != path[0] or not contains(b, i, path)
            or any(j == loan for _, j in b.raw["region_exits"])
            or only(k for k in b.kind["Borrow"] + b.kind["Reservation"] if b.events[k]["loan"] == loan) != i):
        return
    n = only(j for j in b.kind["LoanEnd"] if b.events[j]["loan"] == loan)
    if n is None or not tracked(b, i, n):
        return
    e = b.events[n]
    at = tuple(e["at"])
    deaths = [pt for pt in path[1:] if b.sites[loc(pt)].get("ends_slot") == l]
    if (deaths == [at] and at != path[-1] and tuple(e["successor"]) == path[path.index(at) + 1]
            and source(b.site(n)) and b.rows[n]["lane"] == "normal" and b.raw["events"].count(e) == 1
            and e["at"][0] == q["at"][0] and e["at"][1] > q["at"][1]):
        return n


def outputs(b):
    if (b.raw["kind"] not in ("Fn", "AssocFn", "Closure") or not b.v[0]["ref"]
            or b.v[0]["static"] or b.v[0]["arg"] or b.v[0]["user"] or b.v[0]["guard_ref"]
            or b.users[0]):
        return
    for w in b.defs[0]:
        i = receipt(b, w)
        if i is None:
            continue
        path = suffix(b, w)
        if path and contains(b, i, path):
            yield Output(i, w, path, storage(b, i, path))


def previous(b, i):
    q = b.events[i]
    l = q["place"]["local"]
    a = only(b.defs[l])
    if (not b.scratch(l) or q["place"]["projection"] != ["deref"] or q["fields"]
            or a is None or only(b.users[l]) != i or not b.reaches(a, i)
            or b.v[l]["ty"] != b.v[0]["ty"]):
        return
    n = receipt(b, a)
    if n is not None and reference(b, n) == a and b.events[n]["kind"] == q["kind"]:
        return n

def segment(b, first, last):
    """Normal, single-successor chain to a particular output."""
    pt = tuple(b.events[first]["at"])
    stop = tuple(b.events[last]["at"])
    path = []
    while pt and pt not in path and checked(b, pt[0]) and loc(pt) in b.sites:
        if pt == stop:
            return tuple(path)
        path.append(pt)
        pt = only(edges(b, list(pt)))
