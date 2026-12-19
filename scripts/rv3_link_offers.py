"""Standalone 'The value moved from … supplies …' on a source dot.

Keep the existing transfer, destination and loss checks. This additional
form needs a written product slot, not just a name in the caption.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import access_name, on_site, resolved_use
from rv3_link_branch_ends import unique
from rv3_link_tuple_payloads import transfer
from rv3_observe import only, quote
from rv3_paths import check_path
from rv3_receipts import inputs
from rv3_transfers import noncopy, using


def member(b, i, n):
    """Match the actual constructor parameter or named field to the MIR slot."""
    w = b.events[i]
    s = w.get("aggregate")
    site = b.site(i)
    pos = b.events[n]["ordinal"]
    if (not s or (inputs(b, i) or {}).get(pos) != n or site["macros"]
            or site["callsite"] != site["span"] or w["place"]["projection"]
            or erased(w["type"]) != b.v[w["place"]["local"]]["ty"]):
        return
    k = s["kind"]
    if k in ("struct", "enum"):
        names = s["fields"]
        if (len(names) != s["arity"] or len(set(names)) != len(names)
                or s["adt"] != w["type"].split("<")[0].split("::")[-1]):
            return
    elif k not in ("array", "tuple"):
        return
    span = tuple(site["span"])
    app = only(b.applications.get(span, ()))
    if app:
        if (k not in ("struct", "enum") or app[-2:] != (s["arity"], "call")
                or names != list(map(str, range(s["arity"]))) or not app[0] == app[6] < app[7] < app[1]):
            return
        # The source can import the Option constructor under an alias.
        # The destination caption names the resolved payload. Require
        # the exact Option variant and the named binding written here.
        token = b.d.source[app[6]:app[7]].decode().partition("::<")[0].split("::")[-1]
        if token != s["name"] and not (
                k == "enum" and (s["name"], s["variant"], names) == ("Some", 1, ["0"])
                and w["type"] == "std::option::Option<std::string::String>"
                and b.root(w["place"]["local"])
                and only(q for q in b.d.hir["initializer"] if q[4] == b.owner and q[:2] == span
                         and list(q[10:12]) == b.v[w["place"]["local"]]["source"]["span"])):
            return
        actual = [h for h in b.d.hir["argument"] if h[4:6] == app[4:6]]
        start = app[7]
        fields = list(range(s["arity"]))
    else:
        expr = only(h for h in b.d.hir["product_expr"] if h[4] == b.owner and h[:2] == span)
        kind = "struct" if k == "enum" else k
        if not expr or expr[6:] != (kind, s["arity"]):
            return
        actual = [h for h in b.d.hir["member_expr"] if h[4:6] == expr[4:6]]
        start = expr[0]
        fields = names if kind == "struct" else list(range(s["arity"]))
    if (len(actual) != len(fields) or {h[6] for h in actual} != set(fields)
            or not all(start < h[0] < h[1] < span[1] for h in actual)):
        return
    return only(h[:2] for h in actual if h[6] == fields[pos])


def written_path(b, stage, argument):
    seen = set()
    while stage not in seen:
        seen.add(stage)
        n = sole(b, stage)
        if n is None or not noncopy(b.events[n]):
            return False
        if b.events[n]["op"] == "Call":
            c = call(b, n)
            pos = b.events[n]["ordinal"]
            if (not argument or not c or not c.written or c.args.get(pos) != n
                    or not pos or c.block.get("call_source") != "Normal" or c.site["macros"]
                    or c.target() not in c.names()):
                return False
            arg = c.argument(pos - 1)
            return bool(arg and c.block["arguments"][pos-1]["span"] == list(arg[:2])
                        and transfer(b, n, arg[:2]) == stage)
        i = only(b.peers(b.events[n]["at"], "Assignment"))
        if i is None or not (slot := member(b, i, n)) or transfer(b, n, slot) != stage:
            return False
        if b.root(b.events[i]["place"]["local"]):
            return not argument
        stage = i
    return False


def provided(b, t, stage, read, src, goal, *, argument=False):
    m = t.m
    q = b.events[read]
    l = q["place"]["local"]
    if (not b.root(l) or not noncopy(q) or m.role != "dot" or m.end != m.line
            or m.endpoints != (m.handle, None) or not on_site(b, read, m)
            or using(b, stage) != read or access_name(b, read, m) != src
            or erased(q["type"]) != erased(b.events[stage]["type"])
            or not resolved_use(b, l, b.site(read)["span"], not q["place"]["projection"])):
        return

    def here(mark, words, j, width):
        cue = next((p for p, _ in reversed(words[:j+1]) if p), "")
        return check_path(b, read, mark, cue)

    hit = t.match(quote("This provides the value moved from " + src + " for " + goal + "."),
                  quote("The value moved from " + src + " supplies " + goal + "."), context=here)
    if hit and unique(t, hit) and written_path(b, stage, argument):
        return hit
