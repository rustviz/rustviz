"""Two-phase call inputs with a stated borrow on the receiver.

The borrow may continue past the call. Distinguish an edge on which
it remains live from the explicit 'until return' case. Neither case
here credits the region exit itself.
"""
from rv3_borrows import edge_matches, mut_required
from rv3_boundaries import edges
from rv3_inventory import region_points
from rv3_link_issuance import at_lender, subject, unique_path
from rv3_link_payloads import agreement
from rv3_link_phases import needs, phases, same_row, uninterrupted
from rv3_link_updates import dot
from rv3_link_whole_returns import origin
from rv3_observe import only, quote
from rv3_paths import check_path


def duration(b, ph):
    """Check activation to the successful edge, including the actual region."""
    q, c = b.events[ph.reserve], ph.invoke
    active = b.events[ph.activate]
    result = b.events[c.result]
    normal = only(edges(b, active["at"]))
    if (not normal or list(normal) != result["successor"] or active["at"] != result["at"]
            or active["at"] != b.events[ph.move]["at"]):
        return
    region = region_points(b.raw["indexed"].get(str(q["region"]), ""))
    exits = {tuple(at) for at, loan in b.raw["region_exits"] if loan == q["loan"]}
    if ph.end is not None:
        if edge_matches(b, ph.reserve, ph.end) and normal in exits and normal not in region:
            return "until return"
    elif normal not in exits and normal in region and any(
            edge_matches(b, ph.reserve, e) for e in b.kind["LoanEnd"]):
        return "past return"


def shown(b, ph, t, explain, brief):
    def same(m, seq, j, width):
        cue = seq[j][0]
        return (unique_path(b, ph.reserve, m, cue) and check_path(b, ph.activate, m, cue)
                and not any(p for p, _ in seq[j+1:j+width]))
    hit = t.match(explain, brief, context=same)
    if agreement(t, hit) is not None:
        return hit


def longer(b, ph, t, actor):
    """Pair a requirement with the actual method borrow on this dot.

    In a branched caption the follow-up can inherit the heading.
    A different intervening condition must not lend it a scope.
    """
    i = ph.reserve
    p = b.events[i]["place"]
    if p["projection"] or not mut_required(b, t.m, p):
        return
    fn = ph.invoke.function
    for why in (" (requires mut on " + actor + ")", ""):
        access = shown(b, ph, t, *needs(actor, why))
        if not access:
            continue
        cue = agreement(t, access)
        def follows(m, seq, j, width):
            a = access[1 if seq is t.words[0] else 2][0]
            return (j > a and all(prefix in ("", cue) for prefix, _ in seq[a+1:j+1])
                    and not any(prefix for prefix, _ in seq[j+1:j+width]))
        if why:
            loan = t.match(quote(f"At the {fn} call, the mutable borrow of {actor} blocks direct access until it ends."),
                           [quote(f"Mutable borrow of {actor} at the {fn} call."), quote("Direct access blocked.")],
                           context=follows)
        else:
            loan = t.match(quote(f"{fn} borrows {actor} mutably."),
                           quote(f"Mutable borrow of {actor} for {fn}."), context=follows)
        if agreement(t, loan) in ("", cue):
            return [access, loan]


def words(b, ph, t, actor, term):
    fn = ph.invoke.function
    q = b.events[ph.reserve]
    p = q["place"]
    if ph.method():
        if term == "past return":
            return longer(b, ph, t, actor)
        if p["projection"] or not mut_required(b, t.m, p):
            return
        hit = shown(b, ph, t, quote(f"{fn} borrows {actor} mutably until the call returns."),
                    "[Mm]utable " + quote(f"borrow of {actor} for {fn} until return."))
    else:
        if p["projection"] != ["deref"] or b.v[p["local"]]["immutable_ref"]:
            return
        start = "[Tt]his call borrows " + quote(f"{actor} mutably.")
        brief = "[Mm]utable borrow of " + quote(f"{actor} for the call.")
        if term == "past return":
            hit = shown(b, ph, t, start, brief)
        else:
            end = f"The mutable borrow of {actor}"
            hit = shown(b, ph, t, [start, quote(f"{end} ends when {fn} returns.")],
                        [brief, quote(f"{end} ends on return from {fn}.")])
            if not hit and all(len(seq) == 3 for seq in t.words):
                # The leading limit and the reservation are the very
                # same MIR use. Its heading scopes this entire dot.
                local = p["local"]
                last = only(j for j in b.peers(q["at"], "ReferenceLastUse")
                            if b.events[j]["place"] == dict(local=local, projection=[]))
                name = b.root(local)
                if (last is not None and name and actor == "*" + name
                        and b.site(last) == b.site(ph.reserve)
                        and tuple(b.site(last)["span"]) in b.d.tokens[t.m.handle]
                        and all(seq[0][0] and check_path(b, last, t.m, seq[0][0])
                                for seq in t.words)):
                    limit = quote("last direct use of the current reference in " + name + ".")
                    hit = shown(b, ph, t, ["this is the " + limit, quote(f"This call borrows {actor} mutably."),
                                           quote(f"{end} ends when {fn} returns.")],
                                [limit, quote(f"Mutable borrow of {actor} for the call."),
                                 quote(f"{end} ends on return from {fn}.")])
    if hit:
        return [hit]


def identified(b, ph, m):
    i = ph.reserve
    key = m.binding
    v = b.v[key.local]
    arg_ty = b.v[b.events[i]["store"]["local"]]["ty"]
    if ph.method():
        return (not b.events[i]["place"]["projection"] and arg_ty == "&mut " + v["ty"]
                and origin(b, i, m, key) is True)
    # For a free function the source identifier denotes the reference
    # variable. MIR borrows its referent for the given parameter slot.
    debug = only(x for x in v["names"] if x["place"] == dict(local=key.local, projection=[]))
    use = tuple(b.site(i)["span"])
    bind = (key.start, key.stop)
    return (debug and debug["name"] == key.name and not debug["source"]["macros"]
            and debug["source"]["span"] == debug["source"]["callsite"] == list(bind)
            and b.source(i) == key.name and {use, bind} <= b.d.tokens.get(m.handle, set())
            and v["ref"] and not v["immutable_ref"] and not v["copy_type"]
            and v["ty"].startswith("&mut ") and v["ty"] == arg_ty
            and only(u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == use and u[5:7] == bind)
            and only(d for d in b.d.hir["definition"] if d[4] == b.owner and d[:2] == bind and d[-1] == key.name))


def reading(b, i):
    ph = phases(b, i)
    if not ph or same_row(b, i) != [i] or not uninterrupted(b, ph):
        return
    term = duration(b, ph)
    if not term:
        return
    l = b.events[i]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        actor = subject(b, i, m)
        if (not actor or not dot(b, i, m) or not all(at_lender(b, k, m) for k in ph.cuts())
                or not identified(b, ph, m)):
            continue
        if cites := words(b, ph, t, actor, term):
            return ph, term, cites


def active_inputs(b):
    for i in b.kind["Reservation"]:
        if b.reasons[i] or b.rows[i]["rule"]:
            continue
        if found := reading(b, i):
            ph, term, cites = found
            start = (i, ph.store)
            call = (ph.activate, ph.move)
            b.record(start, cites, "reserve mutable argument " + term, via=call)
            b.record(call, cites, "activate mutable argument " + term, via=start)
