"""IndexMut's result used to drop and then replace one Vec element.

Follow the normal successor of the overloaded operation to the
destructor of precisely that referent, and its normal edge to the
store. Both hovers must describe this sequence in both styles.
An additional input caption needs its own proof of the value
computed before the borrow, including a possible field path.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, erased
from rv3_contact import on_site, resolved_use
from rv3_inventory import region_points
from rv3_link_index import subscript
from rv3_link_issuance import subject, unique_path
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_reused_fields import new_string
from rv3_link_updates import dot
from rv3_literals import literal, staged
from rv3_observe import only
from rv3_paths import check_path
from rv3_transfers import noncopy, using
from rv3_writes import written


def disposal(b, q):
    e = b.events[q.result]
    l = e["place"]["local"]
    ptr = dict(local=l, projection=["deref"])
    d = only(b.users[l])
    if d is None:
        return
    drop = b.events[d]
    if (drop["k"] != "DropSite" or drop["place"] != ptr or not drop["replace"]
            or not drop["glue"] or drop["glue_paths"] != [ptr] or drop["tracked"]
            or not e["successor"] or not drop["normal"] or not path_to(b, q.result, d)
            or b.pred[tuple(e["successor"])] != {tuple(e["at"])}
            or e["successor"] != [drop["at"][0], 0]
            or b.blocks[drop["at"][0]]["end"] != drop["at"]
            or b.pred[tuple(drop["normal"])] != {tuple(drop["at"])}):
        return
    r = only(b.peers(drop["at"], "RuntimeDrop"))
    if r is None:
        return
    actual = b.events[r]
    node = only(h for h in b.raw["runtime_graph"] if h["at"] == drop["at"] and not h["cleanup"])
    if (not node or node["op"] != "drop" or not node["targets"] or node["flag"] is not None
            or actual["runtime"] != [node["bb"], drop["at"][1]] or actual["cleanup"] or actual["guard"] is not None
            or actual["variant_gate"] is not None or not actual["glue"] or actual["place"] != ptr):
        return
    a = only(b.peers(drop["normal"], "Assignment", ptr))
    w = only(b.peers(drop["normal"], "ReferentWrite", ptr))
    if (a is None or w is None or b.events[a]["successor"] or b.events[w]["successor"]
            or only(j for j in b.defs[l] if b.events[j]["place"] == ptr) != a
            or not path_to(b, d, a) or not b.events[a]["repr"]["glue"]
            or actual["type"] != b.events[a]["type"] or erased(e["type"]) != "&mut " + erased(actual["type"])):
        return
    return d, r, a, w


def delivery(b, q, a):
    edit = written(b, a)
    mv = using(b, a)
    if (not edit or edit[-1] != "assign" or edit[6:8] != q.op[:2] or mv is None
            or edit[2] != edit[3] or b.site(a)["macros"] or not edit[0] == edit[6] < edit[7] < edit[10]
            or b.site(a)["span"] != b.site(a)["callsite"] or list(q.op[:2]) != b.site(a)["span"]):
        return
    read = b.events[mv]
    maker = b.definition(mv)
    if (not noncopy(read) or read["place"]["projection"] or read["fields"] or not read["repr"]["glue"]
            or read["type"] != b.events[a]["type"] or not b.scratch(read["place"]["local"])
            or maker is None or sole(b, maker) != mv or not path_to(b, maker, q.loan)
            or b.events[maker]["type"] != read["type"] or b.events[maker]["place"] != read["place"]
            or b.site(maker)["macros"] or b.site(maker)["span"] != b.site(maker)["callsite"]
            or list(edit[10:12]) != b.site(maker)["span"] or b.site(a) != b.site(mv)):
        return
    at = b.events[a]["at"]
    end = only(j for j in b.peers(at, "LoanEnd") if edge_matches(b, q.loan, j)
               and b.events[j]["successor"] == [at[0], at[1]+1])
    if end is not None:
        return mv, maker, end


def trace(b, n):
    q = subscript(b, n)
    if (not q or not q.mutable or not (drop := disposal(b, q))
            or not (write := delivery(b, q, drop[2]))):
        return
    d, r, a, w = drop
    mv, maker, end = write
    if any(b.site(j) != b.site(a) for j in (w, d, r, end)):
        return
    loan = b.events[q.loan]
    l = loan["place"]["local"]
    v = b.v[l]
    ty = "std::vec::Vec<" + erased(b.events[a]["type"]) + ">"
    if (loan["kind"] != "Mut { kind: Default }" or loan["loan"] is None or b.events[q.stage]["place"] != loan["store"]
            or erased(b.events[q.stage]["type"]) != "&mut " + ty
            or not path_to(b, q.loan, n) or loan["fields"] or not b.root(l)
            or b.body != b.owner or b.raw["kind"] != "Fn"):
        return
    region = set(region_points(b.raw["indexed"].get(str(loan["region"]), "")))
    if any(tuple(b.events[j]["at"]) not in region for j in (q.loan, n, d, a)):
        return
    last = []
    if loan["place"]["projection"] == ["deref"]:
        use = only(b.peers(loan["at"], "ReferenceLastUse", dict(local=l, projection=[])))
        if (not v["ref"] or v["immutable_ref"] or v["copy_type"] or v["ty"] != "&mut " + ty
                or use is None or b.events[use]["also_defines"] or b.site(use) != b.site(q.loan)):
            return
        last = [use]
    elif loan["place"]["projection"] or v["ty"] != ty:
        return
    return q, l, [n, a, w], [d, r, mv, maker, end, *last]


def supplier(b, maker, target):
    """Trace a named move (possibly one field) or the exact written call."""
    e = b.events[maker]
    if e["k"] == "CallResult":
        fn = new_string(b, maker, tuple(b.site(maker)["span"]))
        if (fn != "String::from" or e["arity"] != 1 or e.get("callable") or e["fields"]
                or e["type"] != "std::string::String" or not e["repr"]["glue"]
                or b.v[e["place"]["local"]]["ty"] != e["type"]):
            return
        return "result of " + fn, target, [maker], []
    if e["k"] != "Assignment":
        return
    if e["op"] == "Aggregate":
        product = literal(b, maker)
        if (not product or product.shape["kind"] != "struct" or product.shape["arity"] != 1
                or product.shape["constants"] or not (steps := staged(b, product, 0))):
            return
        read, stage, into = steps
        if (not noncopy(b.events[into]) or b.site(into) != b.site(maker)
                or not path_to(b, stage, maker) or not b.events[into]["repr"]["glue"]
                or member(b, maker, into) != tuple(b.site(read)["span"])):
            return
        target += "." + product.shape["fields"][0]
        extra = [stage, into]
    else:
        read = using(b, maker)
        if read is None:
            return
        stage, extra = maker, []
    source = b.events[read]
    site = b.site(read)
    place = source["place"]
    l = place["local"]
    name = b.root(l)
    d = b.d
    if (not name or place["projection"] or source["fields"] or not noncopy(source)
            or source["type"] != b.events[stage]["type"] or not source["repr"]["glue"]
            or site != b.site(stage) or site["macros"] or site["span"] != site["callsite"]
            or site["lowering"] or not resolved_use(b, l, site["span"], True)
            or erased(source["type"]) != b.v[l]["ty"] or b.v[l]["copy_type"]):
        return
    use = only(u for u in d.hir["use"] if u[4] == b.owner and list(u[:2]) == site["span"])
    if (not use or use[-1] != name or not name.encode() == d.source[slice(*use[:2])]
            == d.source[slice(*use[5:7])]
            or not only(h for h in d.hir["definition"] if h[4] == b.owner
                        and h[:2] == use[5:7] and h[-1] == name)
            or not only(h for h, spans in d.tokens.items() if {use[:2], use[5:7]} <= spans
                        and d.columns.get(h) == name)):
        return
    return "value moved from " + name, target, [], [read, *extra]


def captions(b, q, l, ids, via, t):
    n, a, w = ids
    d, r, mv, maker, end, *last = via
    m = t.m
    key = m.binding
    actor = subject(b, q.loan, m)
    if (not actor or not dot(b, q.loan, m) or m.symbols != (key.name, "")
            or actor != ("*" if last else "") + key.name or q.op[6:8] not in b.d.tokens[m.handle]
            or (key.start, key.stop) not in b.d.tokens[m.handle]
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or b.d.source[slice(*q.op[6:8])].decode() != key.name):
        return
    other = only(c for c in b.lines[m.line] if c.m.role == "call" and c.m.handle == m.handle)
    if (not other or subject(b, q.loan, other.m, roles=("call",)) != actor or other.m.lane
            or other.m.binding != key or other.m.symbols != m.symbols or other.words != t.words):
        return
    cue = t.words[0][0][0] if t.words[0] else None
    if cue is None or cue == "On this path, ":
        return
    rows = [(cue, f"Rust borrows {actor} mutably for {q.text}.",
             ("m" if cue else "M") + f"utable borrow of {actor} for {q.text}.")]
    if last and not b.v[l]["arg"]:
        rows.append(("", f"This is the last direct use of the reference in {key.name}.",
                     f"Last direct use of {key.name}."))
    if last and b.v[l]["arg"]:
        rows.append(("", f"This reborrow is the last direct use of parameter {key.name}.",
                     f"Last direct use of {key.name} for this reborrow."))
    claim, chain = [], []
    drop_cue = cue
    returned = any(body.startswith(("Indexing returns ", "indexing returns ")) for _, body in t.words[0])
    if len(t.words[0]) == 4 + len(last) + int(returned):
        details = supplier(b, maker, q.text)
        if not details:
            return
        origin, target, result, chain = details
        claim = [mv, *result]
        rows.insert(0, (cue, ("t" if cue else "T") + f"his provides the {origin} for {target}.",
                        ("t" if cue else "T") + f"he {origin} supplies {target}."))
        drop_cue = ""
    if returned:
        rows.append((drop_cue, ("i" if drop_cue else "I") + f"ndexing returns a mutable reference to {q.text}.",
                     ("m" if drop_cue else "M") + f"utable reference to {q.text} from indexing."))
        drop_cue = ""
    rows.extend([(drop_cue, f"Rust drops the old element of {actor} before storing the new one.",
                  ("d" if drop_cue else "D") + f"rop the old element of {actor} before replacing it."),
                 ("", f"The mutable borrow of {actor} ends here.", f"The mutable borrow of {actor} ends.")])
    if any(seq != [(row[0], row[i+1]) for row in rows] for i, seq in enumerate(t.words)):
        return
    for carrier in (m, other.m):
        if (not unique_path(b, q.loan, carrier, cue)
                or not all(on_site(b, j, carrier) and check_path(b, j, carrier, cue)
                           for j in [*ids, *via, *chain, *q.inputs()])):
            return
    return [(u.target, [0, len(rows)], [0, len(rows)]) for u in (t, other)], claim, chain


def index_replacements(b):
    for n in b.kind["CallResult"]:
        if b.rows[n]["rule"] or b.reasons[n] or not (data := trace(b, n)):
            continue
        q, l, ids, via = data
        if any(b.rows[j]["rule"] or b.reasons[j] for j in ids):
            continue
        match = only(h for t in b.participants[l] if (h := captions(b, q, l, ids, via, t)))
        if match:
            refs, claim, chain = match
            # The receiver borrow, old element and replacement name the
            # store. They do not say that indexing returns a reference.
            result, store, write = ids
            b.record([store, write], refs, "replace an element via the returned mutable reference",
                     via=[*q.inputs(), result, *via, *chain])
            if claim and not any(b.rows[j]["rule"] or b.reasons[j] for j in claim):
                b.record(claim, refs, "supply the new value for this indexed replacement",
                         via=[*q.inputs(), *ids, *(j for j in via if j not in claim), *chain])
