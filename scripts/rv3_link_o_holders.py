"""The end of a loan named by the place that holds the reference.

rv3_lending names the holder only when the borrow is assigned straight
to a named local. rustc often stores the reference in a scratch local
first. Two delivery shapes are read here from MIR alone:

* aggregate slot: the scratch local's single read is operand k of an
  aggregate written to a named local p (no projection). The holder is
  the column p.F, where F is the struct field name or the tuple index,
  and that column must be drawn and bound to p;
* indexing: the scratch local's single read is argument 1 of a call to
  Index::index or IndexMut::index_mut, whose result is reborrowed
  (same mutability) straight into a named local e. The holder is e.

The end itself must be an exact NLL edge of this loan (edge_matches)
on the lender's own dot, with the same end phrases rv3_lending accepts,
and the sentence must name the lender's access and the holder:
"The <kind> borrow of <src> (created for|used for|for) <holder> ends <tail>."
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, issue_store, loan_key
from rv3_calls import call
from rv3_contact import access_name, anchors, on_site, qualifier
from rv3_lending import end_phrases
from rv3_observe import READS, only, quote

INDEX = {"std::ops::Index::index": "Shared", "std::ops::IndexMut::index_mut": "Mut { kind: Default }"}


def drawn_field(b, p, label):
    """A drawn column with exactly this label whose binding is p."""
    for h, text in b.d.columns.items():
        key = b.d.chosen.get(h)
        if text == label and key and key.body == b.body and key.local == p:
            return True
    return False


def holders(b, i):
    e = b.events[i]
    j = issue_store(b, i)
    if j is None or e["store"]["projection"] or not b.scratch(e["store"]["local"]):
        return set()
    u = sole(b, j, READS)
    if u is None or b.definition(u) != j:
        return set()
    use = b.events[u]
    if use["k"] not in READS or use["place"] != e["store"]:
        return set()
    labels = set()
    agg = only(a for a in b.peers(use["at"], "Assignment") if b.events[a].get("aggregate")
               and b.events[a]["op"] == "Aggregate")
    if agg is not None and use.get("op") == "Aggregate":
        w = b.events[agg]
        info = w["aggregate"]
        p = w["place"]["local"]
        k = use.get("ordinal")
        if w["place"]["projection"] or not b.root(p) or k is None or b.site(agg)["macros"]:
            return set()
        if info["kind"] == "tuple":
            field = str(k)
        elif (info["kind"] == "struct" and len(info.get("fields", ())) == info["arity"]
              and 0 <= k < info["arity"]):
            field = info["fields"][k]
        else:
            return set()
        for _, name in anchors(b, p):
            label = name + "." + field
            if drawn_field(b, p, label):
                labels.add(label)
        return labels
    c = call(b, u)
    if (agg is None and c and c.block.get("callee") in INDEX and c.args.get(1) == u
            and use.get("ordinal") == 1):
        result = b.events[c.result]
        r = result["place"]
        if r["projection"] or not b.scratch(r["local"]):
            return set()
        k = only(x for x in b.kind["Borrow"] if b.events[x]["place"] == dict(local=r["local"], projection=["deref"]))
        if k is None or b.events[k]["kind"] != INDEX[c.block["callee"]]:
            return set()
        if INDEX[c.block["callee"]] != e["kind"]:
            return set()
        hold = b.events[k]["store"]
        if hold["projection"] or not b.root(hold["local"]) or issue_store(b, k) is None:
            return set()
        labels = {name for _, name in anchors(b, hold["local"])}
    return labels


def run(b):
    for n in b.kind["LoanEnd"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        end = b.events[n]
        issues = [i for i in b.kind["Borrow"] if loan_key(b.events[i]) == loan_key(end)]
        if len(issues) != 1 or end["loan"] is None:
            continue
        i = issues[0]
        q = b.events[i]
        if b.rows[i]["rule"] or not b.root(q["place"]["local"]) or not edge_matches(b, i, n):
            continue
        labels = holders(b, i)
        if not labels:
            continue
        kind = "immutable" if q["kind"] == "Shared" else "mutable"
        found = None
        for t in b.participants[q["place"]["local"]]:
            if t.m.role != "dot" or not on_site(b, n, t.m):
                continue
            src = access_name(b, i, t.m)
            if not src:
                continue
            for tail, terse in end_phrases(b, n):
                for label in sorted(labels):
                    for verb in (" created for ", " used for ", " for "):
                        stem = "[Tt]he " + kind + " borrow of " + quote(src + verb + label + " ends")
                        found = t.match(stem + quote(" " + tail + "."), stem + quote(terse + "."),
                                        context=qualifier(b, n))
                        if found:
                            break
                    if found:
                        break
                if found:
                    break
            if found:
                break
        if found:
            b.record([n], [found], "loan end named by its holder", via=[i])
