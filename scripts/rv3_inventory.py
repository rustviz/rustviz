"""Independent universe of rustc operations from rustc_events.rs.

No renderer, contract, proof, or typed caption data belongs in this module.
Each row retains the raw event and stable (body, index). Even for events that
fit a carve-out we keep the event, its path and the reason for the exclusion.
Normal paths, cleanup and invalid targets must remain distinguishable.
"""
from collections import defaultdict
import json
import re


def loc(pair):
    return "bb%d[%d]" % tuple(pair) if pair is not None else None


def place(p):
    if p is None:
        return None
    return (p["local"], json.dumps(p["projection"], sort_keys=True, separators=(",", ":")))


def macro_chain(origin):
    return {m[0] for m in origin["macros"]}


def region_points(encoded):
    for bb,start,end in re.findall(r"bb(\d+)\[(\d+)(?:\.\.=(\d+))?\]",encoded):
        for pos in range(int(start),int(end or start)+1):
            yield int(bb),pos


def region_endpoints(b, issue):
    """The compiler may omit a through-reference loan from BorrowSet.

    NLL's result is the set of program points in the region, not an
    origin. Limit it to flow from the actual assignment, cutting off at
    the first outside point on each path, including loop back edges.
    """
    region = str(issue["region"])
    points = set(region_points(b["inferred"][region]))
    work = [tuple(issue["at"])]
    seen = set()
    while work:
        bb,i = work.pop()
        if (bb,i) in seen:
            continue
        seen.add((bb,i))
        data = b["blocks"][bb]
        term = i == data["end"][1]
        succ = data["checked_targets"] if term else [[bb,i+1]]
        for target in sorted(set(map(tuple,succ))):
            if target in points:
                work.append(target)
            else:
                yield dict(k="LoanEnd",at=[bb,i],successor=list(target),loan=None,
                           issue=issue["at"],place=issue["place"],region=issue["region"],
                           imaginary=term and list(target) not in data["targets"])


def immutable_reborrow_end(e, issue, var, loans):
    """C10 has no effect on issuance, using the reference or the lender.

    Only use the compiler's reference kind. No type spelling test. Once
    another pointer is crossed, immutability of the base no longer proves
    immutability of the reference through which the loan was made.
    """
    if e["k"] != "LoanEnd" or e["loan"] is not None or not var["immutable_ref"]:
        return False
    path = e["place"]["projection"]
    if path[:1] != ["deref"] or any(not isinstance(x,dict) or
                                   not (x.keys() & {"field","downcast","index","constant_index","subslice"})
                                   for x in path[1:]):
        return False
    return bool(issue and issue["at"] == e["issue"] and issue["k"] == "Borrow" and
                issue["kind"] == "Shared" and issue["loan"] is None and
                issue["place"] == e["place"] and issue["region"] == e["region"] and
                all(loan["at"] != issue["at"] for loan in loans))


def projected_reborrow_end(b, e, issue):
    """The last dereference can use a shared field or another &T.

    Require rustc's type at every dereference of this specific place.
    A field name, a shared base, or an unindexed region alone would not
    establish the kind of reference through which the loan was made.
    """
    if (not issue or e.get("k") != "LoanEnd" or e.get("loan") is not None
            or e.get("imaginary") or e.get("region") is None
            or issue["k"] != "Borrow" or issue.get("loan") is not None
            or issue["at"] != e["issue"] or issue["kind"] != "Shared"
            or issue["place"] != e["place"] or issue["region"] != e["region"]
            or any(x["at"] == e["issue"] for x in b["loans"])):
        return False
    path = e["place"]["projection"]
    offsets = [i for i, x in enumerate(path) if x == "deref"]
    if not offsets or offsets[-1] == 0:
        return False
    if (len(offsets) == 1 and not any(isinstance(x, dict) and "field" in x
                                     for x in path[:offsets[0]])):
        return False
    if not all(x == "deref" or (isinstance(x, dict) and len(x) == 1 and
               set(x) <= {"field", "downcast", "index", "constant_index", "subslice"})
               for x in path):
        return False
    typed = [x for x in b.get("projected_refs", ()) if x["at"] == issue["at"]]
    if len(typed) != 1 or any(typed[0][k] != issue[k] for k in ("store","region","place")):
        return False
    if typed[0]["deref"] != [[i, "shared"] for i in offsets]:
        return False
    if offsets[0] == 0 and not b["vars"][e["place"]["local"]]["immutable_ref"]:
        return False
    return any(end == e for end in region_endpoints(b, issue))


def unoccupied(b,e,rows,writers):
    """Does this exact drop have any remaining destructor to run?

    The result alone is never an exemption. Some scopes remain live
    in borrowck even when the generated destructor has disappeared.
    Check the all-edges rule and each active discriminant, not merely
    a missing bit in the may-uninitialized union.
    """
    if (not e.get("tracked") or e["place"]["projection"]
            or e.get("drop_origins")!=[] or not e.get("glue_paths")):
        return
    v=b["vars"]
    blocks=b["blocks"]
    l=e["place"]["local"]
    normal_pred=defaultdict(set)
    for bb,block in enumerate(blocks):
        if block["real"] and not block["cleanup"]:
            for dest,_ in block["targets"]:
                normal_pred[dest].add(bb)
    lowered=[d for d in b["runtime"] if d["at"]==e["at"] and not d["cleanup"]]
    at=e["at"][0]
    inbound={r["via"][0]:r for r in e["arrivals"] if len(r["via"])==2}
    if set(inbound)!=normal_pred[at]:
        return

    def gone(place):
        if place not in e["absent"] or place in e["initialized"]:
            return False
        for r in inbound.values():
            if place==e["place"]:
                if r["any"] or not r["absent"]:
                    return False
            elif not any(p["place"]==place and p["absent"] and not p["init"] for p in r["parts"]):
                return False
        return True

    if not lowered and all(gone(p) for p in e["glue_paths"]):
        return "every part with drop glue is uninitialized on all incoming edges"

    arrivals={tuple(r["via"]):r for r in e["arrivals"]}
    def variant_proof(part):
        # Follow the complete predecessor frontier. Every path must cross
        # a test of this exact local, with no intervening redefinition.
        if any(not d.get("variant_gate") for d in lowered):
            return
        if not any(q.get("op")=="Discriminant" and q.get("input")==part for q in rows):
            return
        frontier=[(at,())]
        seen=set()
        tags=set()
        while frontier:
            dest,path=frontier.pop()
            if (dest,path) in seen:
                continue
            seen.add((dest,path))
            if not dest or not normal_pred[dest]:
                return
            if any(r["at"] and r["at"][0]==dest and r["at"]!=e["at"] and
                   r["place"]["local"]==l and r["k"] in
                   ("CallResult","Assignment","Borrow","DropSite","RuntimeDrop") for r in rows):
                return
            for prior in normal_pred[dest]:
                if prior==dest or prior in path:
                    return
                test=blocks[prior]
                tested=test.get("tested")
                discr=next((r for r in rows if r.get("op")=="Discriminant" and r["k"]=="Assignment"
                        and r["place"]==tested and r["input"]==part and r["at"][0]==prior),None)
                if not discr:
                    frontier.append((prior,(dest,)+path))
                    continue
                if (tested["projection"] or len(writers[tested["local"]])!=1 or
                        any(r["at"] and r["at"][0]==prior and r["at"][1]>discr["at"][1]
                            and r["place"]["local"]==l for r in rows)):
                    return
                selected=[z for z in discr["variants"] or ()
                        if dict(test["switch"]).get(z["tag"],test["otherwise"])==dest]
                if not selected:
                    return
                for z in selected:
                    # At a join a field can be maybe-initialized in
                    # the union merely because another incoming edge
                    # selected a different variant. Replay this exact
                    # suffix with rustc before testing its payload.
                    via=(prior,dest)+path
                    arrival=next((arrivals[via[j:]] for j in range(len(via)-1)
                            if via[j:] in arrivals),None)
                    if not arrival or z.get("destructor",True):
                        return
                    # With nested patterns the outer tag can leave a
                    # whole inner enum. Only narrow that payload on a
                    # later switch in THIS write-free suffix.
                    def absent(p, start):
                        if any(x["place"]==p and x["absent"] and not x["init"]
                               for x in arrival["parts"]):
                            return True
                        for j in range(start,len(via)-1):
                            branch=blocks[via[j]]
                            flag=branch.get("tested")
                            if not flag or flag["projection"] or len(writers[flag["local"]])!=1:
                                continue
                            check=next((q for q in rows if q.get("op")=="Discriminant"
                                and q["k"]=="Assignment" and q["place"]==flag and q["input"]==p
                                and q["at"][0]==via[j]),None)
                            if not check:
                                continue
                            active=[t for t in check["variants"] or ()
                                    if dict(branch["switch"]).get(t["tag"],branch["otherwise"])==via[j+1]]
                            return bool(active) and all(not t.get("destructor",True) and "parts" in t
                                and all(absent(f,j+1) for f in t["parts"]) for t in active)
                        return False

                    if "parts" not in z or not all(absent(p,1) for p in z["parts"]):
                        return
                    # Even if the elaborator retained a destructor
                    # for the other variant, this tag must bypass it
                    # at the actual generated switch. Each such block
                    # has a unique predecessor loading this discriminant.
                    for d in lowered:
                        gate=d.get("variant_gate")
                        if (part!=e["place"] or not gate or gate["subject"]!=e["place"] or d["place"]!=e["place"]
                                or gate["flag"]<len(v) or gate["switch"]==d["runtime"][0]):
                            return
                        targets=[t["target"] for t in gate["tags"]
                                 if t["variant"]==z["index"] and t["tag"]==z["tag"]]
                        if len(targets)!=1 or targets[0]==d["runtime"][0]:
                            return
                    tags.add(z["name"])
        return tags

    variants=set()
    for part in e["glue_paths"]:
        if not lowered and gone(part):
            continue
        proof=variant_proof(part)
        if not proof:
            return
        variants.update(proof)
    if variants:
        return "all incoming variants have no remaining drop glue: "+", ".join(sorted(variants))



def failure_edge(b,src,dest):
    """A generated failure successor, never a statement preceding a panic.

    Check both the diverging function and the expansion's diagnostic
    item, exported from rustc DefIds. A user macro can have the same
    spelling. Directed control flow decides failure, never an inferred
    value or the set of statements on a student-written branch.
    """
    return _to_reporter(b,src,dest,dest)


def _to_reporter(b,src,dest,report):
    test=b.blocks[src]
    stop=b.blocks[report]
    item=stop.get("failure_macro")
    if not item:
        return
    ends={"AssertFailed":"core::panicking::assert_failed","Panic":"core::panicking::panic",
          "PanicFmt":"std::rt::panic_fmt","PanicDisplay":"std::rt::panic_display"}
    target=stop.get("panic_target")
    if (target not in ends or stop.get("callee")!=ends[target]
            or "call_source" not in stop or "panic" not in stop
            or not stop["real"] or stop["cleanup"] or not test["real"] or test["cleanup"]
            or stop["targets"]!=stop["checked_targets"]
            or any(not b.blocks[z]["cleanup"] for z,_ in stop["targets"])):
        return
    if (src==dest or not test.get("switch") or "otherwise" not in test
            or [dest,0] not in test["targets"] or dest in test.get("invalid",())
            or test["targets"]!=test["checked_targets"]
            or {(i,0) for i in {test["otherwise"],*(z for _,z in test["switch"])}}
                !=set(map(tuple,test["targets"]))):
        return
    point=b.sites[loc(test["end"])]
    call=b.sites[loc(stop["end"])]
    tested=test.get("tested")
    uses=[b.events[i] for i in b.at[loc(test["end"])]
          if b.events[i]["k"] in {"Move","Copy"} and b.events[i].get("op")=="SwitchInt"]
    if (not call["macros"] or not tested or tested["projection"]
            or len(uses)!=1 or uses[0]["ordinal"]!=0 or uses[0]["place"]!=tested):
        return
    if item=="unreachable_macro":
        # A real match edge to a whole unreachable!() arm. Its MIR
        # otherwise edge to an impossible discriminant is a different
        # edge. A block with a written statement is not such an arm.
        defs=b.defs[tested["local"]]
        if (not stop["panic"] or target!="Panic" or len(defs)!=1
                or b.events[defs[0]]["op"]!="Discriminant"
                or not any(dest==z for _,z in test["switch"])
                or not any(owner==b.owner and leg[12]=="match"
                           and leg[:2]==tuple(call["callsite"])
                           and leg[4]<=point["callsite"][0]<point["callsite"][1]<=leg[5]
                           for (owner,_),leg in b.d.legs.items())
                or any(b.sites[loc((dest,i))]["macros"]!=call["macros"]
                       for i in range(stop["end"][1]))):
            return
    else:
        kind=item.removeprefix("debug_")
        if kind not in {"assert_macro","assert_eq_macro","assert_ne_macro"} or stop["panic"]:
            return
        # The false edge is failure for assert! and assert_eq!. For
        # assert_ne!, rustc tests equality and the true edge fails.
        if len(test["switch"])!=1 or test["switch"][0][0]!="0":
            return
        zero=test["switch"][0][1]
        other=test["otherwise"]
        if zero==other or (other if kind=="assert_ne_macro" else zero)!=dest:
            return
        if b.v[tested["local"]]["ty"]!="bool":
            return
        if kind=="assert_macro":
            # The built-in check branches on the original operand.
            lo,hi=call["callsite"]
            if target=="AssertFailed" or not lo<=point["callsite"][0]<point["callsite"][1]<=hi:
                return
        elif (target!="AssertFailed" or point["macros"]!=call["macros"]
              or point["callsite"]!=call["callsite"]):
            return
    return item+" failure edge "+loc(test["end"])+" -> "+loc([dest,0])+" to "+loc(stop["end"])+" "+stop["callee"]


def failed_temporary(b,n):
    """An assertion can drop its condition's temporary on *both*
    successors. Only the generated duplicate en route to the reporter
    is internal. Prove both legs and require an exact lowered drop.
    """
    from rv3_observe import only
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    if (e["k"]!="DropSite" or p["projection"] or not b.scratch(l)
            or not e.get("normal") or not e["drop_live"] or e["replace"] or not e["glue"]
            or p not in e["initialized"] or p in e["absent"]):
        return
    dest = e["at"][0]
    report = e["normal"][0]
    stop = b.blocks[report]
    if stop.get("failure_macro")!="assert_macro" or e["normal"]!=[report,0]:
        return
    call = b.sites[loc(stop["end"])]
    if (not only(q for (body,_),q in b.d.legs.items()
                 if body==b.owner and q[12]=="if" and q[:2]==q[4:6]==q[8:10]==tuple(call["callsite"]))):
        return
    def sources(k):
        return [j for j,q in enumerate(b.blocks) if q["real"] and not q["cleanup"]
                and [k,0] in q["targets"]]
    src = only(sources(dest))
    if src is None or sources(report)!=[dest]:
        return
    reason = _to_reporter(b,src,dest,report)
    if not reason:
        return
    def duplicate(k):
        q = b.blocks[k]
        twin = only(i for i in b.at[loc(q["end"])] if b.events[i]["k"]=="DropSite")
        if (twin is None or not q["real"] or q["cleanup"] or q["targets"]!=q["checked_targets"]
                or sources(k)!=[src]):
            return
        drop = b.events[twin]
        selected = [at for at in q["targets"] if not b.blocks[at[0]]["cleanup"]]
        if (selected!=[drop["normal"]] or drop["place"]!=p or drop["replace"]
                or not drop["glue"] or not drop["drop_live"] or p not in drop["initialized"]
                or p in drop["absent"] or b.site(twin)!=b.site(n) or b.site(twin)["macros"]!=call["macros"]
                or b.site(twin)["callsite"]!=call["callsite"]):
            return
        return twin
    passed = duplicate(b.blocks[src]["otherwise"])
    if passed is None or duplicate(dest)!=n or passed==n or b.events[passed]["normal"]==e["normal"]:
        return
    run = only(i for i in b.at[loc(e["at"])] if b.events[i]["k"]=="RuntimeDrop")
    if run is None:
        return
    d = b.events[run]
    if (d["place"]!=p or not d["glue"] or d["cleanup"] or d["guard"] or d["variant_gate"]
            or not only(z for z in b.raw["runtime_graph"] if z["at"]==e["at"] and z["op"]=="drop"
                        and not z["cleanup"] and z["bb"]==d["runtime"][0] and z["flag"] is None)):
        return
    return run, reason+" via duplicated temporary drop "+loc(e["at"])


def check_failures(b):
    """Preserve all existing carve-outs and the effects of written inputs.

    Internal formatting steps have C1. Only events created on the
    failure edge itself are added here. A borrow for the message, a
    student's own panic branch and its preceding work remain required.
    """
    if not any(q.get("failure_macro") for q in b.blocks):
        return
    for n in b.kind["DropSite"]:
        if b.rows[n]["rule"] or not (verified:=failed_temporary(b,n)):
            continue
        run,reason=verified
        if not b.rows[run]["rule"] and b.rows[run]["lane"]=="normal":
            for i in (n,run):
                b.rows[i].update(rule="C6",detail=reason)
    found={}
    for r in b.rows:
        e=r["raw"]
        if (r["rule"] or r["lane"]!="normal" or e.get("imaginary")
                or e["k"] not in {"LoanEnd","ReferenceBranch","CallerBoundary"}
                or not e["at"] or not e.get("successor")):
            continue
        src=e["at"][0]
        dest,pos=e["successor"]
        if pos or e["at"]!=b.blocks[src]["end"]:
            continue
        if any(e.get("loan")==l or e["at"]==pt for l,pt in b.raw["cleanup_keeps"]):
            continue
        if (src,dest) not in found:
            found[src,dest]=failure_edge(b,src,dest)
        if reason:=found[src,dest]:
            r.update(rule="C6",detail=reason)


def inventory(b):
    """Classify from compiler data before considering any product events."""
    body = b["body"]
    v = b["vars"]
    sites = b["sites"]
    blocks = b["blocks"]
    loans = b["loans"]
    rows = []
    writers = defaultdict(list)
    users = defaultdict(list)
    outputs = {}
    touches = defaultdict(set)
    by_issue = {}
    for original in b["events"]:
        at = loc(original["at"])
        k = original["k"]
        e = dict(original)
        l = e["place"]["local"]
        rows.append(e)
        if k in ("Assignment", "CallResult"):
            if e.get("op")=="Ref" and not e["place"]["projection"] and v[l].get("guard_ref"):
                rows.append(dict(k="GuardView",at=e["at"],place=e["place"]))
            if e["place"]["projection"][:1]==["deref"] and v[l]["ref"]:
                rows.append(dict(k="ReferentWrite",at=e["at"],place=e["place"],successor=e["successor"]))
            writers[l].append(at)
            outputs[at] = l
            if e.get("input"):
                users[e["input"]["local"]].append(at)
        elif k in ("Move", "Copy", "Borrow", "Reservation", "DropSite", "FakeLoan"):
            users[l].append(at)
        if k in ("Borrow", "Reservation", "FakeLoan"):
            by_issue[at] = e
            if k == "Borrow" and e["loan"] is None and "inferred" in b:
                rows.extend(region_endpoints(b,e))
        if k not in ("LoanEnd", "CallerBoundary", "Activation", "Parameter"):
            touches[at].add(l)
    for e in b["runtime"]:
        rows.append(dict(e, k="RuntimeDrop"))

    def macro_internal(l):
        # Local provenance and every producer and consumer must share a
        # rustc expansion. A written argument or a result escaping it
        # breaks the chain. _0 is externally observable.
        if not l or l >= len(v) or v[l].get("static"):
            return False
        common = macro_chain(v[l]["source"])
        if not common:
            return False
        for at in writers[l] + users[l]:
            common &= macro_chain(sites[at])
        return bool(common)

    # The macro can write the declaration while the identifier or
    # initializer comes from the invocation. Check for uses visible
    # outside that invocation. Classify only the local slot. An input
    # from another binding has a separate operand with its own place.
    drops={loc(e["at"]):e["place"] for e in rows if e["k"]=="DropSite"}
    def local_to_expansion(l):
        vv=v[l]
        if not l or vv["arg"] or not vv["user"] or vv.get("static") or vv.get("guard_ref"):
            return False
        decl=vv.get("introducer",vv["source"])
        outer=decl.get("callsite")
        if not outer or not macro_chain(decl):
            return False
        # An automatic drop of a private macro binding can inherit
        # the closing brace span. Require one macro-internal definition
        # and check every non-drop use against that same invocation.
        owned=(len(writers[l])==1 and macro_chain(decl)&macro_chain(sites[writers[l][0]]))
        for site in [vv["source"]]+[sites[at] for at in writers[l]+users[l]
                if not (owned and drops.get(at)=={"local":l,"projection":[]})]:
            if macro_chain(site)&macro_chain(decl):
                continue
            a,z=site["callsite"]
            if not outer[0]<=a<z<=outer[1]:
                return False
        return True

    internal = {l for l in range(len(v)) if macro_internal(l) or local_to_expansion(l)}
    # C1 on a loan of an unnamed argument value. The temporary
    # itself may have been made by student code. Require a fresh
    # reference created AND consumed within the same expansion,
    # including every real normal point where the loan ends.
    # Its producer, any dereference into a named value and the drop
    # of the student's temporary are still independent obligations.
    internal_loans=set()
    endpoints=defaultdict(list)
    for q in rows:
        if (q["k"]=="LoanEnd" and q.get("loan") is not None and not q.get("imaginary")
                and not blocks[q["at"][0]]["cleanup"] and not blocks[q["successor"][0]]["cleanup"]):
            endpoints[q["loan"]].append(loc(q["at"]))
    for issue,q in by_issue.items():
        key=q.get("loan")
        if (q["k"]!="Borrow" or q.get("kind")!="Shared" or key not in endpoints
                or q["place"]["projection"] or q["store"]["projection"]):
            continue
        origin=q["place"]["local"]
        src=v[origin]
        slot=q["store"]["local"]
        if (not origin or src["arg"] or src["user"] or src.get("names") or src.get("static")
                or slot not in internal or writers[slot]!=[issue] or not users[slot]):
            continue
        common=macro_chain(sites[issue]) & macro_chain(v[slot]["source"])
        for at in endpoints[key]+users[slot]:
            common &= macro_chain(sites[at])
        if common:
            internal_loans.add(key)
    hidden = {l for l, var in enumerate(v) if var.get("skip")}
    named = {l for l, var in enumerate(v) if var["arg"] or var["user"] or var.get("names")} | {0}
    named -= internal

    def only_skipped(at, l):
        if l not in hidden or (touches[at] & named) - hidden:
            return False
        work = [at]
        seen = set()
        while work:
            out = outputs.get(work.pop())
            if out is None or out in seen or out in hidden:
                continue
            seen.add(out)
            if out in named:
                return False
            work.extend(users[out])
        return True

    def generated_unit(e,l):
        if e["k"] not in ("Assignment","CallResult") or not e.get("unit"):
            return False
        if e["place"]["projection"] or l != 0 and l in named:
            return False
        if e["k"]=="Assignment" and (not e["constant"] or e["unit_literal"]):
            return False
        # Never hide an argument, a value stored in a binding, or
        # the written operand of an expression just because it is ().
        return not users[l]

    # C8 is about the compiler's own slots. A desugaring span
    # alone is never sufficient. The original operand of a for loop,
    # the referent of an autoref, captures, the pattern binding and
    # the two externally visible outcomes of ? remain candidates.
    def lowering(s):
        return {x for x in s.get("lowering",()) if x in {
            "Desugaring(ForLoop)", "Desugaring(QuestionMark)",
            "Desugaring(Await)", "Desugaring(WhileLoop)"}}

    outputs_at = {loc(e["at"]): e for e in rows if e["k"] in ("Assignment","CallResult")}
    synthetic = set()
    for l,vv in enumerate(v):
        if not l or vv["arg"] or vv.get("static"):
            continue
        if vv.get("guard_ref"):
            synthetic.add(l)
            continue
        if lowering(vv.get("pattern",vv["source"])) and all(
                lowering(n["source"]) for n in vv.get("names",())):
            synthetic.add(l)
    # In the Continue arm of ?, the debug span for rustc's 'val'
    # can be the entire expression. Prove its definition structurally,
    # without matching that spelling or the student's source text.
    residuals = set()
    question_payload = {}
    for e in rows:
        if e["k"] not in ("Copy","Move") or e.get("op") != "Use":
            continue
        at = loc(e["at"])
        slot = outputs.get(at)
        path = e["place"]["projection"]
        if (not slot or slot not in named or len(writers[slot]) != 1
                or "Desugaring(QuestionMark)" not in lowering(v[slot].get("pattern", sites[at]))
                or not path or "downcast" not in path[0]):
            continue
        src=e["place"]["local"]
        if src in named or len(writers[src])!=1:
            continue
        origin=outputs_at[writers[src][0]]
        if (origin["k"]=="CallResult" and
                blocks[origin["at"][0]].get("lang")=="TryBranch"):
            synthetic.add(slot)
            pattern = v[slot].get("pattern",{})
            introducer = v[slot].get("introducer",{})
            if ("Desugaring(QuestionMark)" in lowering(pattern) & lowering(introducer)
                    and path in ([{"downcast":0},{"field":0}], [{"downcast":1},{"field":0}])
                    and not outputs_at[at]["place"]["projection"]):
                question_payload[slot] = path[0]["downcast"]
            if path[0]["downcast"]==1:
                residuals.add(slot)

    def scratch(l):
        return (0 < l < len(v) and not v[l]["arg"] and not v[l].get("static")
                and (l in synthetic or l not in named))

    # C2. A checked built-in operator has two extra kinds of MIR
    # operands. A Use can stage its Copy operand. The panic diagnostic
    # can then consume that same operand again. Check the entire path
    # of the scratch value, not just the line or arithmetic type.
    operands=defaultdict(list)
    operator_reads=defaultdict(list)
    for event in rows:
        if event["k"] not in ("Move","Copy"):
            continue
        ref=event["place"]
        operands[ref["local"]].append(event)
        if event.get("copy_type") and event.get("op")=="Operator":
            operator_reads[place(ref)].append(event["at"])
    def repeated_operand(event):
        if event.get("op")!="ArithmeticCheck" or not event.get("ordinal",0):
            return False
        bb,stmt=event["at"]
        return any(a==bb and n<stmt for a,n in operator_reads[place(event["place"])])
    stage_reads=set()
    for site,out in outputs_at.items():
        slot=out["place"]["local"]
        if (out["op"]!="Use" or not scratch(slot) or slot in named or
                writers[slot]!=[site] or out["place"]["projection"] or out["constant"]):
            continue
        uses=operands[slot]
        if (not uses or len(users[slot])!=len(uses)
                or not any(u["op"]=="Operator" for u in uses)):
            continue
        if all(u["place"]==out["place"] and u["copy_type"] and
               (u["op"]=="Operator" or repeated_operand(u)) for u in uses):
            stage_reads.add(site)

    # Rustc can first build a diagnostic for a zero divisor,
    # then test for overflow, then evaluate Div or Rem on success.
    # A diagnostic is compiler-only. Keep the input read and actual
    # arithmetic independently due. Require the exact projected slot.
    diagnostics=set()
    for l,uses in operands.items():
        if (not scratch(l) or l in named or len(writers[l])!=1 or len(uses)!=len(users[l])
                or not any(u["op"]=="ArithmeticCheck" and u["ordinal"]>0 for u in uses)):
            continue
        origin=outputs_at[writers[l][0]]
        if (origin["op"]!="Use" or origin["place"]["projection"] or origin["constant"]
                or any(u["place"]!=origin["place"] or not u["copy_type"] or
                    u["op"]!="Operator" and not (u["op"]=="ArithmeticCheck" and u["ordinal"]>0)
                    for u in uses)):
            continue
        if any(u["op"]=="Operator" and outputs_at[loc(u["at"])].get("operator") in ("Div","Rem")
                for u in uses):
            diagnostics.add(l)
    # The comparison borrows the student's operands independently. Its
    # *additional* autoref of a scratch reference feeds a single operator
    # operand. Do not extend this to direct borrows, named refs or loans
    # ending at some later call.
    operator_ref=set()
    for issue,ref in by_issue.items():
        src=ref["place"]["local"]
        dest=outputs.get(issue)
        if (ref["kind"]!="Shared" or ref["place"]["projection"] or
                not scratch(src) or not v[src]["ref"] or not dest or not scratch(dest)
                or len(writers[src])!=1 or writers[src][0] not in by_issue
                or users[src]!=[issue] or writers[dest]!=[issue] or len(users[dest])!=1):
            continue
        sink=outputs_at.get(users[dest][0])
        if sink and blocks[sink["at"][0]].get("call_source")=="OverloadedOperator" and sink["op"]=="Call":
            operator_ref.add((issue,users[dest][0]))

    # Fn/FnMut/FnOnce's second ABI parameter is a tuple packed
    # by the compiler. Even f() supplies the unit tuple. The capture
    # and every operand placed into the tuple are still required.
    rust_call_tuple=set()
    for l,uses in operands.items():
        if (l in named or not scratch(l) or len(uses)!=1 or len(writers[l])!=1
                or uses[0].get("ordinal")!=2 or uses[0].get("op")!="Call"
                or uses[0]["place"]["projection"] or users[l]!=[loc(uses[0]["at"])]):
            continue
        slot=outputs_at[writers[l][0]]
        consumer=outputs_at.get(users[l][0])
        if ((slot.get("aggregate") or {}).get("kind")=="tuple" and not slot["place"]["projection"]
                and consumer and consumer.get("callable") and consumer["arity"]==2
                and sites[writers[l][0]]==sites[users[l][0]]
                and slot["at"][0]==consumer["at"][0] and slot["at"][1]<consumer["at"][1]):
            rust_call_tuple.add(l)

    # The Range struct generated for a subscript or a for loop is
    # internal to that desugaring. Explicit Range constructors and
    # ranges passed to user code are excluded. The lower and upper
    # bound operands, and all actual iterator items, remain separate.
    range_slots=set()
    for l,ds in writers.items():
        if (not scratch(l) or l in named or len(ds)!=1 or len(users[l])!=1 or
                v[l]["needs_drop"] or len(operands[l])!=1):
            continue
        start=ds[0]
        end=users[l][0]
        read=operands[l][0]
        agg=outputs_at[start]
        call=outputs_at.get(end)
        if (not call or call["k"]!="CallResult" or read["op"]!="Call" or
                read["place"]!=agg["place"] or agg["place"]["projection"] or
                read["at"][0]!=agg["at"][0] or read["at"][1]<=agg["at"][1] or
                (agg.get("aggregate") or {}).get("kind")!="struct" or
                "Desugaring(RangeExpr)" not in sites[start].get("lowering",())):
            continue
        consumer=blocks[read["at"][0]]
        if ((read["ordinal"]==2 and consumer.get("call_source")=="OverloadedOperator" and
                call["callee"] in ("std::ops::Index::index","std::ops::IndexMut::index_mut",
                "core::ops::index::Index::index","core::ops::index::IndexMut::index_mut")) or
                (read["ordinal"]==1 and consumer.get("lang")=="IntoIterator"
                 and "Desugaring(ForLoop)" in lowering(sites[end]))):
            range_slots.add(l)

    def hidden_await_slot(e,l):
        if (e["k"] not in ("DropSite","RuntimeDrop") or
                not l or v[l]["arg"] or len(writers[l])!=1):return False
        def original(d):
            if not (tag:=d.get("saved")):return d["place"]
            if (tag["local"]==l and d["place"]["projection"]==
                    ["deref",{"downcast":tag["state"]},{"field":tag["field"]}]):return dict(local=l,projection=[])
        if (origin:=original(e))!=dict(local=l,projection=[]):return False
        # Prove the generated slot by its binder, the language item
        # and the unique move from IntoFuture on normal completion.
        # Neither that input nor any field, loan or output inherits C8.
        if not all("Desugaring(Await)" in lowering(v[l].get(k,{}))
                   for k in ("introducer","pattern","source")):return False
        if not v[l].get("names") or any("Desugaring(Await)" not in lowering(n["source"])
                                       for n in v[l]["names"]):return False
        bind=writers[l][0]
        q=outputs_at[bind]
        if q["op"]!="Use" or q["place"]!=origin:return False
        takes=[x for x in rows if x["k"]=="Move" and x["at"]==q["at"] and x["op"]=="Use" and x["ordinal"]==0]
        if len(takes)!=1:return False
        src=takes[0]["place"]
        j=src["local"]
        if src["projection"] or not scratch(j) or j in named or len(writers[j])!=1:return False
        call=outputs_at[writers[j][0]]
        if (call["k"]!="CallResult" or call["place"]!=src or blocks[call["at"][0]].get("lang")!="IntoFuture"
                or call["successor"]!=[q["at"][0],0] or "Desugaring(Await)" not in lowering(sites[writers[j][0]])):return False
        sites_of_drop=[x for x in rows if x["k"]=="DropSite" and x["at"]==e["at"] and x["place"]==origin]
        return (len(sites_of_drop)==1 and sites_of_drop[0].get("drop_origins")==[] and
                not sites_of_drop[0]["replace"] and
                not any(d["at"]==e["at"] and original(d)!=origin for d in b["runtime"]))

    def extra_adjustment(at):
        """A scratch-to-scratch reborrow alone does not prove C8.

        Require a typed HIR adjustment at this exact span, or a further
        adjustment to call Deref on the same expression, with its input
        and the compiler's OverloadedOperator call visible in MIR.
        """
        ref = by_issue.get(at)
        out = outputs_at.get(at)
        if (not ref or not out or out["op"] != "Ref" or ref["store"] != out["place"]
                or ref["place"]["projection"] != ["deref"] or ref["store"]["projection"]):
            return False
        src = ref["place"]["local"]
        dst = ref["store"]["local"]
        if not scratch(src) or not scratch(dst) or not v[src]["ref"] or not v[dst]["ref"]:
            return False
        if out.get("auto_ref"):
            return True
        if (ref["kind"]!="Shared" or len(writers[src])!=1 or writers[dst]!=[at]
                or len(users[dst])!=1 or len(operands[dst])!=1
                or sites[writers[src][0]]["span"]!=sites[at]["span"]):
            return False
        read = operands[dst][0]
        block = blocks[ref["at"][0]]
        return (read["op"]=="Call" and read["ordinal"]==1 and read["place"]==ref["store"]
                and read["at"]==block["end"] and read["at"][1]>ref["at"][1]
                and sites[users[dst][0]]["span"]==sites[at]["span"]
                and block.get("call_source")=="OverloadedOperator"
                and block.get("callee") in ("std::ops::Deref::deref","core::ops::deref::Deref::deref"))

    def compiler_reason(e, at, l):
        if e["k"]=="RuntimeDrop" and e.get("saved"):l=e["saved"]["local"]
        if hidden_await_slot(e,l):
            return "hidden await slot from the unique IntoFuture result, no user drop regions"
        # The lhs slot of a destructuring assignment exists only in
        # rustc. Killing it retires the compiler reborrow of *that slot*,
        # even when the borrow of the original owner is still required
        # through the new holder. Never show this as a loan return.
        if (e["k"]=="LoanEnd" and v[l].get("lhs") and not v[l].get("names")
                and v[l]["user"] and v[l]["ref"] and not v[l]["arg"]
                and e["place"]["projection"]==["deref"] and e["loan"] is not None
                and sites[at].get("ends_slot")==l and e["successor"]==[e["at"][0],e["at"][1]+1]):
            loan=loans[e["loan"]]
            if (loan["place"]==e["place"] and loan["kind"]=="Mut { kind: Default }"
                    and loan["loan"]==e["loan"] and scratch(loan["store"]["local"])
                    and len(writers[l])==1 and users[l]==[loc(loan["at"])]
                    and outputs_at[writers[l][0]]["op"]=="Use" and
                    any(u["k"]=="Move" and u["op"]=="Use" and loc(u["at"])==writers[l][0]
                        and u["place"]["projection"] for u in rows)):
                return "StorageDead of AssignDesugar slot retires only its compiler reborrow"
        # Check the hidden Try::branch output, not a type name. An
        # explicitly created ControlFlow (and every payload operand)
        # remains independently due.
        if (e["k"]=="DropSite" and scratch(l) and l not in named and
                not e["place"]["projection"] and len(writers[l])==1 and
                not any(d["at"]==e["at"] and not d["cleanup"] for d in b["runtime"])):
            build=writers[l][0]
            made=outputs_at[build]
            if (made["k"]=="CallResult" and made["place"]==e["place"]
                    and blocks[made["at"][0]].get("lang")=="TryBranch"
                    and "Desugaring(QuestionMark)" in lowering(v[l]["source"]) & lowering(sites[build])
                    and sites[build]["callsite"]==v[l]["source"]["callsite"]):
                return "drop of the hidden Try::branch result"
        if (e["k"]=="ScopeEnd" and not writers[l] and v[l]["user"] and
                not v[l]["arg"] and not v[l].get("static") and not users[l]):
            # No whole or projected definition and no read, borrow
            # or drop of any part, including on unreachable blocks.
            return "storage only, never receives a value"
        if l<len(v) and v[l].get("resume") and e["k"] in ("Parameter","Copy","Assignment","ScopeEnd"):
            return "hidden poll argument"
        if (e["k"] in ("Parameter","CallerBoundary") and b["kind"]=="Closure" and
                l==1 and v[l]["arg"] and not e["place"]["projection"]):
            return "implicit Fn receiver"
        if (e["k"]=="DropSite" and e.get("tracked") and not e["place"]["projection"]
                and e.get("drop_origins")==[] and not any(d["at"]==e["at"] for d in b["runtime"])):
            frame=v[l].get("frame")
            if (frame and frame["body"]==body and l==1 and v[l]["arg"] and not writers[l]
                    and not e["replace"] and not any(x["at"]==e["at"] and x["op"] in ("call","box","drop")
                        for x in b.get("runtime_graph",()))):
                # The future's hidden receiver is not any of its
                # captures. Require a real entry move of every owning
                # field before all branches and before this Drop.
                for field in frame["resources"]:
                    part=dict(local=l,projection=[dict(field=field)])
                    if part in e["initialized"] or not any(x["k"]=="Move" and x["place"]==part and
                            x["at"][0]==0 and x["at"][1]<blocks[0]["end"][1] and
                            (e["at"][0]!=0 or x["at"][1]<e["at"][1]) for x in rows):break
                else:
                    return "hidden async receiver without retained resources after initial capture moves"
            # Hidden container only. Its ownership of each capture or
            # loop element is checked separately. If even one field
            # could still be dropped or a region must stay live here,
            # leave the site open for a proof.
            if (b["kind"]=="Closure" and l==1 and v[l]["arg"] and v[l].get("closure")==body
                    and v[l].get("drop_fields") and not writers[l]):
                captures=[dict(local=l,projection=[dict(field=f)]) for f in v[l]["drop_fields"]]
                if all(p in e["absent"] and p not in e["initialized"] and
                       any(q["k"]=="Move" and q["place"]==p for q in operands[l]) for p in captures):
                    return "implicit Fn receiver with all droppable captures moved"
            if scratch(l) and l not in named and len(writers[l])==1:
                origin=outputs_at[writers[l][0]]
                if (origin["k"]=="CallResult" and not origin["place"]["projection"]
                        and blocks[origin["at"][0]].get("lang")=="IteratorNext"
                        and "Desugaring(ForLoop)" in lowering(sites[writers[l][0]])):
                    return "desugared Iterator::next slot without destructor or drop demand"
        if e["k"]=="FakeLoan" and e["kind"]=="Fake(Shallow)":
            return "shallow guard loan"
        if e["k"]=="Assignment" and at in by_issue and by_issue[at]["kind"]=="Fake(Shallow)":
            return "shallow guard assignment"
        if e["k"]=="LoanEnd" and e["loan"] is not None and loans[e["loan"]]["kind"]=="Fake(Shallow)":
            return "shallow guard loan end"
        if generated_unit(e,l):
            return "implicit unit "+e["k"]
        k=e["k"]
        if not scratch(l) or k in ("RuntimeDrop","DropSite","ReferentWrite","GuardView","Parameter"):
            return None
        if k in ("Activation","LoanEnd"):
            at = loc(e["issue"] if e["loan"] is None else loans[e["loan"]]["at"])
        if k=="LoanEnd" and (at,loc(e["at"])) in operator_ref:
            return "operator autoref of scratch reference"
        if k=="Borrow" and any(a==at for a,_ in operator_ref):
            return "operator autoref of scratch reference"
        if (k=="Assignment" and any(a==at for a,_ in operator_ref)
                and e["op"]=="Ref" and not e["place"]["projection"]):
            return "operator autoref storage for scratch reference"
        if (k in ("Move","Copy") and e.get("op")=="Call" and not e["place"]["projection"]
                and any(outputs[a]==l and z==at for a,z in operator_ref)):
            return "operator autoref supplied by scratch reference"
        # The compiler's pattern and let introducer both belong to
        # this lowering. The payload operand, the FromResidual result
        # and any assignment to a student binding remain separate.
        if k=="Assignment" and question_payload.get(l)==0 and writers[l]==[at]:
            return "question mark internal Continue slot"
        if (k in ("Move","Copy") and question_payload.get(l)==1 and e["op"]=="Use"
                and not e["place"]["projection"] and users[l]==[at]
                and blocks[e["at"][0]].get("lang") in ("FromResidual","ResidualIntoTryType")):
            to=outputs.get(at)
            if (to and scratch(to) and to not in named and writers[to]==[at] and
                    users[to]==[loc(blocks[e["at"][0]]["end"])] and
                    not outputs_at[at]["place"]["projection"]):
                return "question mark internal residual argument staging"
        if l in range_slots and k in ("Assignment","Move","Copy"):
            return "range literal lowering to an index or loop operand"
        if l in diagnostics and (k=="Assignment" or k=="Copy" and e["op"]=="ArithmeticCheck"):
            return "operand staging for the division or remainder diagnostic"
        if l in rust_call_tuple and k in ("Assignment","Move","Copy"):
            return "compiler tuple for rust-call ABI"
        if v[l].get("guard_ref"):
            return "guard reference storage"
        if k in ("ReferenceLastUse","ReferenceBranch") and l in synthetic:
            # This is a compiler-only slot, e.g. the binding extracting
            # Continue. The delivery of its contents is independently due.
            return "direct use of desugared slot"
        if k=="ScopeEnd" and l in synthetic:
            return "desugared storage lifetime"
        if k=="Assignment" and l not in named and not e["place"]["projection"]:
            if at in stage_reads:
                return "compiler slot for a Copy operand of a built-in operator"
            if e["op"]=="Operator":
                return "built-in operator scratch result"
        if (k in ("Copy","Move") and e.get("op")=="ArithmeticCheck"
                and e.get("ordinal")==0 and e.get("copy_type") and l not in named):
            return "compiler condition for arithmetic check"
        if k=="Assignment" and e["op"] in ("Discriminant","CopyForDeref"):
            return "compiler "+e["op"]+" slot"
        op = outputs_at.get(at)
        if k in ("Borrow","LoanEnd","Activation","Reservation"):
            # Never hide a retained reference in a student's binding.
            if op is None or not scratch(op["place"]["local"]):
                return None
            if e["place"]==by_issue.get(at,{}).get("place") and extra_adjustment(at):
                return "inner autoref of scratch reference"
        # An implicit reborrow of an anonymous reference, followed
        # by the move of exactly that adjustment into a call. Check
        # rustc's HIR adjustment target or a two-phase reservation and
        # activation at this call. The original borrow and call remain
        # separate obligations, as do any named receiver or argument.
        if (k=="Move" and e["op"]=="Call" and e["ordinal"]>0 and not e["place"]["projection"]
                and l not in named and v[l]["ref"] and len(writers[l])==1 and users[l]==[at]):
            pt=writers[l][0]
            ref=by_issue.get(pt)
            out=outputs_at.get(pt)
            if (ref and out and ref["store"]==e["place"]==out["place"] and out["op"]=="Ref"
                    and ref["place"]["projection"]==["deref"] and ref["at"][0]==e["at"][0]
                    and ref["at"][1]<e["at"][1]):
                base=ref["place"]["local"]
                reserved=(ref["k"]=="Reservation" and ref["loan"] is not None
                    and loans[ref["loan"]].get("activate")==e["at"])
                if (scratch(base) and v[base]["ref"] and
                        (out.get("auto_ref") or reserved or v[base].get("guard_ref"))):
                    return "call operand of a compiler-adjusted scratch reference"
        # A literal may be staged as t = const "..."; p = &*t;
        # f(move p). The last operation copies the implicit shared
        # reference. Only its argument slot is compiler-created.
        if (k=="Move" and e.get("copy_type") and e["op"]=="Call" and l not in named
                and len(writers[l])==1 and users[l]==[at] and not e["place"]["projection"]):
            issue=by_issue.get(writers[l][0])
            if (issue and issue["kind"]=="Shared" and issue["store"]==e["place"]
                    and issue["place"]["projection"]==["deref"] and issue.get("loan") is None):
                ptr=issue["place"]["local"]
                if (scratch(ptr) and ptr not in named and v[ptr]["immutable_ref"]
                        and len(writers[ptr])==1 and users[ptr]==writers[l]
                        and outputs_at[writers[ptr][0]]["constant"] and not outputs_at[writers[ptr][0]]["place"]["projection"]
                        and v[ptr]["ty"]==v[l]["ty"]=="&str"):
                    return "call staging for an immutable string constant"
        if k=="Assignment" and at in by_issue:
            base=by_issue[at]["place"]
            if not scratch(base["local"]):
                # The assignment and its borrow are paired, not hidden.
                return None
            if extra_adjustment(at):
                return "inner autoref storage"
        if k in ("Move","Copy") and e["op"] in ("SwitchInt","Assert"):
            return "branch test operand temporary"
        kinds=lowering(sites[at])
        if not kinds:
            return None
        if k in ("Move","Copy"):
            # Keep any delivery to a student binding or the return
            # place, plus each actual payload of a ? or a for loop.
            if op and not scratch(op["place"]["local"]):
                return None
            if e["place"]["projection"] or l in residuals:
                return None
        if (k=="CallResult" and blocks[e["at"][0]].get("lang") in
                ("IntoIterator","IteratorNext","TryBranch","IntoFuture")):
            return "desugared call result"
        if k=="CallResult":
            return None
        if l in synthetic or lowering(v[l]["source"]) & kinds:
            return "internal "+sorted(kinds)[0]+" step"
        return None

    # Keep the existing reasons for steps already independently
    # classified inside an explicit panic's landing pad. Only residual
    # cleanup effects change category under the revised C6 rule.
    panic_cleanup = set()
    work = [a for bb in blocks if bb.get("panic") and bb["real"] for a,_ in bb["targets"]]
    while work:
        z = work.pop()
        if z not in panic_cleanup and blocks[z]["cleanup"]:
            panic_cleanup.add(z)
            work.extend(x for x,_ in blocks[z]["targets"])

    def vacated_slot(e,l,lane):
        # Async cancellation edges may have bottom in both dataflows.
        # Certify the empty slot separately by a must-move calculation
        # on *all* raw normal edges, including cancellation itself.
        if (lane!="normal" or not l or e["place"]["projection"] or e.get("initialized")!=[]
                or e.get("absent")!=[] or not e["tracked"] or e["drop_live"] or e["replace"]
                or e["drop_origins"] or any(d["at"]==e["at"] for d in b["runtime"])
                or any(t["at"]==e["at"] for t in b["runtime_graph"])):return False
        moves=[q for q in rows if q["k"]=="Move" and q["place"]==e["place"]]
        if len(moves)!=1:return False
        start,n=moves[0]["at"]
        writes=[q["at"] for q in rows if q["place"]["local"]==l and q["k"] in ("Assignment","CallResult")]
        if any(bb==start and i>=n for bb,i in writes):return False
        seen=set()
        pending=[e["at"][0]]
        while pending:
            k=pending.pop()
            if k in seen:continue
            if not k or k==start and n>=e["at"][1] and k==e["at"][0]:return False
            seen.add(k)
            if k==start:continue
            if any(bb==k for bb,_ in writes):return False
            preds=[j for j,bb in enumerate(blocks) if not bb["cleanup"] and [k,0] in bb["targets"]]
            if not preds:return False
            pending.extend(preds)
        return start in seen

    def empty_temporary(e,l,lane):
        # Decide only the destruction of an unnamed place. Its inputs,
        # transfers out, loans and region endpoints keep their own rows.
        if (lane!="normal" or not e.get("tracked") or not scratch(l)
                or l in named or v[l]["user"] or e["place"]["projection"]
                or e.get("drop_origins")!=[] or not e.get("glue_paths")):
            return
        return unoccupied(b,e,rows,writers)

    def category(e, at, l, lane):
        k = e["k"]
        if lane == "unreachable":
            return "C4"
        if k == "RuntimeDrop":
            # New locals created by elaboration have different identities.
            source = next((r for r in rows if r["k"] == "DropSite" and r["at"] == e["at"]), None)
            if source is None:
                return None
            l = source["place"]["local"]
            if e.get("variant_gate") and empty_temporary(source,l,lane):
                return "C4"
        if k in ("Activation", "LoanEnd"):
            at = loc(e["issue"] if e["loan"] is None else loans[e["loan"]]["at"])
        if l in internal:
            return "C1"
        if k in ("Borrow","LoanEnd") and e.get("loan") in internal_loans and lane=="normal":
            return "C1"
        if k in ("Copy", "Move") and e.get("copy_type") and (
                e["op"]=="Operator" or repeated_operand(e) or
                e["op"]=="Use" and at in stage_reads):
            return "C2"
        # Constant operands in MIR can be materialized before their use.
        # Only a direct Copy into an anonymous slot, a read of that
        # constant, or an immutable reborrow of the literal qualifies.
        # Keep named destinations, _0, addresses of statics, and reads
        # through a pointer to some other storage outside this rule.
        if scratch(l) and l not in named and len(writers[l])==1:
            origin=outputs_at[writers[l][0]]
            if origin.get("constant") and not origin["place"]["projection"]:
                path=e["place"]["projection"]
                if k=="Assignment" and not e["unit"] and v[l].get("copy_type"):
                    return "C3"
                if k in ("Copy","Borrow","LoanEnd") and not path:
                    return "C3"
                if (k in ("Borrow","LoanEnd") and path==["deref"] and v[l]["immutable_ref"]
                        and by_issue.get(at,{}).get("kind")=="Shared"):
                    return "C3"
        # C5 also covers the body omitted with an explicit hide.
        # Use its DefId ancestry, never a line range or callee name.
        # Argument supply, the call, its result and effects on outer
        # variables all have their own occurrences in the visible body.
        # An external write or a capture is not local to this item.
        if (b.get("hidden_owner") and b["kind"] not in ("Closure","Coroutine")
                and k!="ReferentWrite" and l<len(v) and not v[l].get("static") and
                not (k in ("Assignment","CallResult","DropSite","RuntimeDrop") and
                    "deref" in e["place"]["projection"])):
            return "C5"
        if hidden and only_skipped(at, l):
            return "C5"
        if (k=="DropSite" and e.get("tracked") and e.get("drop_live") is False
                and not e["initialized"] and e["place"] in e["absent"]
                and not any(d["at"] == e["at"] for d in b["runtime"])):
            return "C7"
        cleanup = lane=="cleanup" and e["at"] and "cleanup_keeps" in b
        if cleanup and e["at"][0] not in panic_cleanup and not blocks[e["at"][0]].get("panic"):
            return "C6"
        if (k=="LoanEnd" and e["loan"] is None and
                immutable_reborrow_end(e,by_issue.get(at),v[l],loans)):
            return "C10"
        if compiler_reason(e,loc(e["at"]),l):
            return "C8"
        # Empty glue alone says nothing about a static use. Under
        # C7, keep even a compiler temporary when it remains live.
        if (k=="DropSite" and e.get("drop_live") is False and not e["initialized"]
                and (vacated_slot(e,l,lane) or empty_temporary(e,l,lane))):
            return "C7"
        # A written panic and its message are ordinary actions.
        # The call's unwind edge and cleanup blocks are separate.
        if cleanup:
            return "C6"
        return None

    from rv3_internal import Adjustments
    adjustments = Adjustments(b, rows, writers, users, outputs_at, by_issue,
                              rust_call_tuple, question_payload, stage_reads, internal_loans, internal)
    # The only instructions in these switch targets are FakeRead,
    # PlaceMention and Nop, then Unreachable. NLL can end *inside*
    # this block as well as at its incoming edge.
    empty_invalid = {z for bb in blocks for z in bb.get("invalid",())}
    for index, e in enumerate(rows):
        at = loc(e["at"])
        to = e.get("successor")
        block = blocks[e["at"][0]] if at else None
        l = e["place"]["local"]
        if e["k"] == "RuntimeDrop":
            lane = "cleanup" if e["cleanup"] else "normal"
        elif not block["real"] or e["at"][0] in empty_invalid or e.get("imaginary") or to and to[0] in block.get("invalid",[]):
            lane = "unreachable"
        elif block["cleanup"] or to and blocks[to[0]]["cleanup"]:
            lane = "cleanup"
        else:
            lane = "normal"
        owner = ("return" if not l else "lowered" if l >= len(v) else
                 "argument" if v[l]["arg"] else "binding" if l in named else "temporary")
        if e["k"] == "CallResult" and v[l]["ty"] == "()":
            owner += "-unit"
        if e["k"] == "Move" and e["copy_type"]:
            owner += "-copy-type"
        if e["k"] == "DropSite" and not e["initialized"]:
            owner += "-no-init"
        if e["k"] == "Borrow" and e["loan"] is None:
            owner += "-no-index"
        rule = category(e, at, l, lane)
        reason = compiler_reason(e,at,l) if rule=="C8" else None
        if rule=="C10":
            reason="end of unindexed shared reborrow through immutable reference at "+loc(e["issue"])
        # The amendments overlap some proved statements. Determine
        # eligibility here using only compiler facts. Let the final
        # count retain any original exception or actual observation.
        extension = None
        if not rule and lane == "normal":
            if (e["k"] == "LoanEnd" and e["loan"] is None
                    and projected_reborrow_end(b, e, by_issue.get(loc(e["issue"])))):
                extension = ("C10", "unindexed reborrow through shared references or a shared field at "
                             + loc(e["issue"]))
            else:
                extension = adjustments.classify(e)
        if rule=="C4" and e["k"]=="RuntimeDrop" and e.get("variant_gate"):
            reason="the generated variant switch excludes this destructor on every arriving tag"
        if rule=="C7":
            reason=("whole move dominates all cancellation paths without a refill" if vacated_slot(e,l,lane)
                    else empty_temporary(e,l,lane) or "uninitialized with no static or runtime drop")
        if rule=="C5" and b.get("hidden_owner"):
            reason="item hidden on source line "+str(b["hidden_owner"])
        row = dict(body=body, index=index, lane=lane, owner=owner, detail=reason,
                   line=sites[at]["line"] if at else None, rule=rule, raw=e)
        if extension:
            row["extension"] = extension
        yield row


def unnamed_value(body, row, instruction):
    """C9. Check every end of this instruction, including explicit projections.

    Require a second certificate derived by the MIR visitor. That pass sees
    implicit uses, reopens the substituted type and runs needs_drop itself.
    """
    e = row["raw"]
    if e["k"] not in {"Assignment","CallResult","Move","Copy"}:
        return False
    if e.get("repr") != {"glue":False, "plain":True} or body["kind"].startswith("Static"):
        return False
    def anonymous(p):
        v = body["vars"][p["local"]]
        if (v["arg"] or v["user"] or v.get("names") or v.get("guard_ref")
                or v.get("static") or "deref" in p["projection"]):
            return False
        return all("index" not in step or anonymous(dict(local=step["index"],projection=[]))
                   for step in p["projection"] if isinstance(step,dict))
    for peer in instruction:
        q = peer["raw"]
        if q["k"] in {"Assignment","CallResult","Move","Copy","Borrow","Reservation","FakeLoan"}:
            if not anonymous(q["place"]) or q.get("input") and not anonymous(q["input"]):
                return False
    return e.get("checked_c9") is True


def runtime_place(body,drop):
    """Replay fresh pointer assignments recorded in elaborated MIR.

    Fresh locals must have unique definitions dominating the drop,
    in the scope that originated at the same static terminator. The
    exporter checks these facts plus the pointee type and cast kind.
    """
    p=drop["place"]
    if p["local"]<len(body["vars"]):
        return p
    pointer=drop.get("pointer")
    if not pointer:
        return
    seen=set()
    for step in pointer["path"]:
        l=p["local"]
        if (l<len(body["vars"]) or l in seen or p["projection"][:1]!=["deref"]
                or step["dest"]!=dict(local=l,projection=[])):
            return
        seen.add(l)
        src=step["input"]
        path=src["projection"]
        if step["op"]=="Box":
            if path[-2:]!=[{"field":0},{"field":0}]:
                return
            path=path[:-2]
        elif step["op"]!="Copy":
            return
        p=dict(local=src["local"],projection=path+p["projection"])
    if p["local"]<len(body["vars"]) and pointer["place"]==p:
        return p


def every_exit(body,site,paths):
    """Cover every incoming execution suffix. The front of a path
    may itself be a join; stop only at an actual proved departure."""
    end=(site["at"][0],)
    if not paths:return
    prefix={key[i:] for key in paths for i in range(len(key))}
    stack=[end]
    covered=[]
    while stack:
        suffix=stack.pop()
        if suffix in paths:
            covered.append(paths[suffix])
            continue
        if suffix not in prefix or not suffix[0]:return
        prev=[(k,)+suffix for k,bb in enumerate(body["blocks"]) if
            bb["real"] and not bb["cleanup"] and [suffix[0],0] in bb["targets"]]
        if not prev:return
        stack.extend(prev)
    return covered


def postdominates(body,at,bb,cleanup=False):
    # Use the independently tagged runtime graph. Least fixed point
    # rejects cycles and any normal bypass to a different scope.
    graph={b["bb"]:b for b in body.get("runtime_graph",())}
    inside={k for k,v in graph.items() if v["at"]==at and v["cleanup"]==cleanup}
    if bb not in inside:return False
    roots=inside & {0}
    for k,v in graph.items():
        if k not in inside:roots.update(inside.intersection(v["targets"]))
    if not roots:return False
    must={bb}
    while True:
        more=set()
        for k in inside-must:
            targets={t for t in graph[k]["targets"] if graph[t]["cleanup"]==cleanup}
            if targets and targets<=must:more.add(k)
        if not more:return roots<=must
        must.update(more)
