#!/usr/bin/env python3
"""Compare the source-independent rustc event stream against the product.

The collector is rustc_events.rs. Inventory creation and classification must
never consume a product row or a renderer witness. Only compare() may open
the product side. Every raw occurrence, even on cleanup, gets a record.
Use --cache on a directory of paired *.rs.z and *.rs.rustc files, or run
the installed cargo rv-plugin directly with --combos DIR.
"""
import argparse
from collections import Counter, defaultdict
import concurrent.futures
import gzip
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import zlib


def loc(pair):
    return "bb%d[%d]" % tuple(pair) if pair is not None else None


def place(p):
    if p is None:
        return None
    return (p["local"], json.dumps(p["projection"], sort_keys=True, separators=(",", ":")))


def macro_chain(origin):
    return {m[0] for m in origin["macros"]}


def region_endpoints(b, issue):
    """The compiler may omit a through-reference loan from BorrowSet.

    NLL's result is the set of program points in the region, not an
    origin. Limit it to flow from the actual assignment, cutting off at
    the first outside point on each path, including loop back edges.
    """
    region = str(issue["region"])
    points = set()
    encoded = b["inferred"][region]
    for bb,start,end in re.findall(r"bb(\d+)\[(\d+)(?:\.\.=(\d+))?\]",encoded):
        for pos in range(int(start),int(end or start)+1):
            points.add((int(bb),pos))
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

    def iterator_reborrow(issue,end):
        ref=by_issue.get(issue)
        if not ref or ref.get("loan") is not None or ref["kind"]!="Shared":
            return False
        src=ref["place"]
        if src["projection"]!=["deref"] or not v[src["local"]].get("immutable_ref"):
            return False
        seen=set()
        current=issue
        while current in outputs and current not in seen:
            seen.add(current)
            local=outputs[current]
            if not scratch(local) or local in named or v[local]["user"] or writers[local]!=[current] or len(users[local])!=1:
                return False
            target=users[local][0]
            call=outputs_at.get(target)
            if not call or call["op"]!="Call":
                return False
            info=blocks[call["at"][0]]
            if current==issue and info.get("bare_receiver")!=sites[issue]["span"]:
                return False
            if info.get("lang")=="IntoIterator" and "Desugaring(ForLoop)" in lowering(sites[target]):
                a,z=sites[target]["callsite"]
                x,y=sites[end]["callsite"]
                return not blocks[int(end.split("[")[0][2:])]["cleanup"] and a<=x<=y<=z
            if not info.get("method"):
                return False
            current=target
        return False

    def compiler_reason(e, at, l):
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
        if k=="LoanEnd" and e.get("loan") is None and iterator_reborrow(loc(e["issue"]),at):
            return "hidden iterator reborrow through an immutable reference"
        if k=="LoanEnd" and e.get("loan") is None and v[l]["immutable_ref"]:
            origin=by_issue.get(loc(e["issue"]))
            if (origin and origin["k"]=="Borrow" and origin["kind"]=="Shared" and
                    origin.get("loan") is None and origin["place"]==e["place"] and
                    origin["region"]==e["region"] and e["place"]["projection"]==["deref"]):
                return "end of unindexed immutable reborrow through an immutable reference"
        if not scratch(l) or k in ("RuntimeDrop","DropSite","ReferentWrite","GuardView","Parameter"):
            return None
        if k in ("Activation","LoanEnd"):
            at = loc(e["issue"] if e["loan"] is None else loans[e["loan"]]["at"])
        if k=="CallResult" and blocks[e["at"][0]].get("ignored_map_insert") and not e["place"]["projection"] and writers[l]==[at]:
            if all(x in drops and drops[x]==e["place"] for x in users[l]):
                return "unused HashMap::insert result"
        if k=="LoanEnd" and (at,loc(e["at"])) in operator_ref:
            return "operator autoref of scratch reference"
        if k=="Borrow" and any(a==at for a,_ in operator_ref):
            return "operator autoref of scratch reference"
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
            if e["place"]["projection"]==["deref"] and v[l]["ref"]:
                return "inner autoref of scratch reference"
        if k=="Assignment" and at in by_issue:
            base=by_issue[at]["place"]
            if not scratch(base["local"]):
                # The assignment and its borrow are paired, not hidden.
                return None
            if base["projection"]==["deref"] and v[base["local"]]["ref"]:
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

    panic_cleanup = set()
    work = [a for bb in blocks if bb.get("panic") and bb["real"] for a,_ in bb["targets"]]
    while work:
        z = work.pop()
        if z not in panic_cleanup and blocks[z]["cleanup"]:
            panic_cleanup.add(z)
            work.extend(x for x,_ in blocks[z]["targets"])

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
        if k in ("Activation", "LoanEnd"):
            at = loc(e["issue"] if e["loan"] is None else loans[e["loan"]]["at"])
        if l in internal:
            return "C1"
        if k in ("Copy", "Move") and e.get("copy_type") and (
                e["op"]=="Operator" or repeated_operand(e) or
                e["op"]=="Use" and at in stage_reads):
            return "C2"
        if k in ("Copy", "Borrow", "LoanEnd") and l not in named and not v[l].get("static"):
            if len(writers[l]) == 1 and not e["place"]["projection"]:
                if any(r.get("constant") and loc(r["at"]) == writers[l][0] for r in rows):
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
        if lane=="cleanup" and e["at"] and "cleanup_keeps" in b:
            block = e["at"][0]
            if block not in panic_cleanup and not blocks[block].get("panic"):
                return "C6"
        if compiler_reason(e,loc(e["at"]),l):
            return "C8"
        return None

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
        if rule=="C5" and b.get("hidden_owner"):
            reason="item hidden on source line "+str(b["hidden_owner"])
        yield dict(body=body, index=index, lane=lane, owner=owner, detail=reason, line=sites[at]["line"] if at else None,
                   rule=rule, raw=e)


def contract_site(row):
    ef = row.get("effect") or {}
    occ = ef.get("occurrence", {})
    resolved = row.get("resolved_site")
    if resolved:
        body, *pair = resolved
        return body, loc(pair)
    stmt = row.get("stmt") or ""
    if "#" not in stmt:
        return None, None
    body = int(stmt.split("#")[0])
    return body, loc(occ.get("at"))


def reaches_operand(body, at, arg, read, source):
    """Reconstruct staged reads from the call operand backwards.

    Follow only a single reaching assignment. Keep field paths until
    selection at the aggregate. Do not infer identity through calls.
    """
    pred = defaultdict(list)
    for block in body["blocks"]:
        if block["real"]:
            for dst in block["targets"]:
                pred[tuple(dst)].append(tuple(block["end"]))
    stores = defaultdict(list)
    inputs = defaultdict(list)
    for e in body["events"]:
        where = tuple(e["at"])
        if e["k"] in ("CallResult","Assignment"):
            stores[where].append(e)
        elif e["k"] in ("Borrow","Reservation","Move","Copy"):
            inputs[where].append(e)

    def previous(pt):
        bb,i = pt
        return [(bb,i-1)] if i else pred[pt]

    def unique(pt,l):
        work = list(previous(pt))
        seen = set()
        found = set()
        while work:
            pt = work.pop()
            if pt in seen:
                continue
            seen.add(pt)
            if any(s["place"]["local"] == l for s in stores[pt]):
                found.add(pt)
                if len(found)>1:
                    return None
            elif pt == (0,0):
                return None
            else:
                work.extend(previous(pt))
        return next(iter(found),None)

    pt = tuple(at)
    l,path = arg["local"],list(arg["projection"])
    seen = set()
    while (pt,l) not in seen:
        seen.add((pt,l))
        pt = unique(pt,l)
        if pt is None or len(stores[pt]) != 1:
            break
        st = stores[pt][0]
        if st["place"]["projection"]:
            break
        choices = inputs[pt]
        if st["op"] == "Aggregate":
            if not path or not isinstance(path[0],dict) or "field" not in path[0]:
                break
            index = path.pop(0)["field"]
            choices = [x for x in choices if x.get("ordinal") == index]
        elif st["op"] not in ("Ref","Use"):
            break
        if len(choices) != 1:
            break
        src = choices[0]["place"]
        if loc(pt) == read and place(src) == place(source):
            return True
        if st["op"] == "Ref" and path[:1] == ["deref"]:
            path = path[1:]
        l,path = src["local"],src["projection"] + path
    return False


def partner(body, row, at, site, synthetic):
    """Exact primary obligation identities. No statement inferred from proximity."""
    role = row["role"]
    effect = row.get("effect") or {}
    oc = effect.get("occurrence", {})
    slot = effect.get("slot")
    pos = slot.get("Place") if isinstance(slot, dict) else None
    loan = slot.get("Loan") if isinstance(slot, dict) else None
    kind = {"BorrowEnd":"LoanEnd", "Result":"CallResult", "Drop":"DropSite",
            "TempDrop":"DropSite", "Init":"Assignment", "Consumed":"Move",
            "WildcardParameter":"Parameter"}.get(role, role)
    if kind == "Parameter":
        tag = row["stmt"].split("#", 1)[1]
        for i in site["bb0[0]"]:
            raw = i["raw"]
            if raw["k"] != kind:
                continue
            l = raw["place"]["local"]
            names = body["vars"][l].get("names", ())
            if tag == f"wild:{l}" or any(tag == "param:" + n["name"] for n in names):
                yield i
        return
    if kind == "Transport":
        proof = (row.get("transport") or {}).get("proof")
        if not proof:
            return
        # An argument operand is independent of the callee's destination.
        # A binding receipt must match the store, including its projection.
        end = proof["final_at"]
        if proof["store"]:
            for i in site[end]:
                raw = i["raw"]
                if raw["k"] in ("Assignment", "CallResult") and place(raw["place"]) == place(proof["store"]):
                    yield i
        elif proof["argument"] is not None:
            for i in site[end]:
                raw = i["raw"]
                if (raw["k"] in ("Copy","Move") and raw["op"] == "Call"
                        and raw["ordinal"] == proof["argument"] + 1
                        and ((proof["read"] == end and place(raw["place"]) == place(proof["source"]))
                             or reaches_operand(body,raw["at"],raw["place"],proof["read"],proof["source"]))):
                    yield i
        return
    if kind == "CallerBoundary" and loan:
        refs = [l for l,v in enumerate(body["vars"]) if v["arg"] and v.get("ref",v["ty"].startswith("&"))]
        if body["kind"]=="Closure" and 1 in refs:
            # The Fn receiver is implicit and has no source parameter.
            refs.remove(1)
        offset = loan["loan"] - len(body["loans"])
        if not 0 <= offset < len(refs):
            return
        pos = {"local":refs[offset], "projection":[]}
    if kind=="DropSite" and "exit" in oc:
        start = oc["exit"]
        root = body["blocks"][start[0]]
        if root["end"] != start or oc.get("successor") not in root["targets"]:
            return
    if kind=="DropSite" and not any(
            i["raw"]["k"] == kind and place(i["raw"]["place"]) == place(pos) for i in site[at]):
        # A projected drop can be generated by elaborating the root.
        # Its original scope and runtime field must both agree.
        kind="RuntimeDrop"
    for i in site[at]:
        raw = i["raw"]
        if raw["k"] != kind:
            continue
        if pos and place(pos) != place(raw["place"]):
            continue
        if loan and loan["origin"] == "borrowck" and loan["loan"] != raw.get("loan"):
            if raw.get("loan") is not None or loan["loan"] < len(body["loans"]):
                continue
            issue = loc(raw.get("issue",raw["at"]))
            if synthetic.get((body["body"],loan["loan"])) != issue:
                continue
        if kind not in ("DropSite","RuntimeDrop") and "successor" in oc and oc["successor"] != raw.get("successor"):
            continue
        yield i


def movement_components(bodies, events, audit, withheld):
    """Link only typed MIR sub-operations of an already printed transfer.

    This is a second derivation over the raw rustc dump. Reconstruct the
    producer, normal output and exact receiving operand. Do not search for
    English tokens or reuse the product transfer matcher. Leave the old
    stated/required and reverse controls unchanged.
    """
    groups = defaultdict(list)
    for item in events:
        if item["lane"] == "normal":
            groups[item["body"]].append(item)
    printed = defaultdict(list)
    for n,rec in enumerate(audit["records"]):
        if (n not in withheld and rec.get('explain') and rec.get('brief')
                and "#extra-" not in rec["mark"] and ":fn:result" not in rec["mark"]):
            printed[rec["body"]].append((n,rec))
    for body,group in groups.items():
        blocks = bodies[body]["blocks"]
        vars_ = bodies[body]["vars"]
        defs = defaultdict(list)
        site = defaultdict(list)
        by_at = {}
        for item in group:
            e = item["raw"]
            pt = loc(e["at"])
            site[pt].append(item)
            if e["k"] in ("Assignment","CallResult"):
                defs[e["place"]["local"]].append(item)
                by_at[pt] = item
        pred = defaultdict(list)
        for bb,block in enumerate(blocks):
            if block["real"] and not block["cleanup"]:
                for dest in block["targets"]:
                    if not blocks[dest[0]]["cleanup"]:
                        pred[tuple(dest)].append(tuple(block["end"]))
        def scratch(p):
            l = p["local"]
            v = vars_[l]
            return l>0 and not (p["projection"] or v["arg"] or v["user"] or
                                 v.get("static") or v.get("names") or v.get("guard_ref"))
        def reaches(producer, consumer):
            # The only definition must occur on the current visit. Every
            # predecessor of the operand must reach this exact definition,
            # including the success edge for a function result.
            e = producer["raw"]
            p = e["place"]
            if not scratch(p) or len(defs[p["local"]])!=1:
                return False
            at = tuple(e["at"])
            target = tuple(consumer["raw"]["at"])
            if target == at:
                return False
            found = False
            pending = [target]
            seen = set()
            while pending:
                x = pending.pop()
                if x in seen:
                    continue
                seen.add(x)
                bb,n = x
                prior = [(bb,n-1)] if n else pred[x]
                if x==(0,0) or not prior:
                    return False
                for y in prior:
                    if y == at:
                        if e.get("successor") and tuple(e["successor"])!=x:
                            return False
                        found=True
                        continue
                    if any(row["raw"]["place"]["local"]==p["local"] and
                           row["raw"]["k"] in ("Move","DropSite","ScopeEnd","Assignment","CallResult")
                           for row in site[loc(y)]):
                        return False
                    pending.append(y)
            return found
        def callee(call, expected):
            return (call is not None and call['raw']['k']=='CallResult' and expected
                    and (call['raw'].get('callee') or '').split('::')[-1]==expected)
        def input_at(pt, position, p):
            hits = [row for row in site[pt] if row["raw"]["k"] in ("Copy","Move")
                    and row["raw"]["op"]=="Call" and row["raw"]["ordinal"]==position
                    and row["raw"]["place"]==p]
            return hits[0] if len(hits)==1 else None
        def qualified_call(call,name):
            if callee(call,name):
                return True
            if not (call and call["raw"]["k"]=="CallResult" and name):
                return False
            q=call["raw"]
            path=q.get("callee") or ""
            out=q["place"]
            # From::from is a trait method. Its output is Self. Do
            # not equate String::from and some other impl of From.
            if name=="String::from" and path in ("core::convert::From::from","std::convert::From::from"):
                return not out["projection"] and vars_[out["local"]]["ty"]=="std::string::String"
            if name=="Rc::strong_count":
                return path in ("std::rc::Rc::<T, A>::strong_count","alloc::rc::Rc::<T, A>::strong_count")
            return False
        def exact_read(pt, p, mode, op, ordinal):
            rows=[i for i in site[pt] if i["raw"]["place"]==p and
                    i["raw"]["k"]==mode and i["raw"].get("op")==op and
                    i["raw"].get("ordinal")==ordinal]
            return rows[0] if len(rows)==1 else None
        def from_edge(r, name):
            for pt in r['route']:
                src=by_at.get(pt)
                if not callee(src,name) or not src['raw'].get('successor'):
                    continue
                end=loc(src['raw']['successor'])
                if r['witness']==f"Edge({pt}, {end})":
                    return src
        def try_steps(r, branch, split, first, tag, projected, continuation):
            # Reconstruct the Try::branch result, its tested discriminant
            # and the concrete operand on the selected continuation.
            # FalseEdge's imaginary target is not an execution path.
            call=by_at.get(branch)
            if not call or not callee(call,"branch"):
                return
            q=call["raw"]
            if (blocks[q["at"][0]].get("lang")!="TryBranch" or
                    not q.get("successor") or not scratch(q["place"]) or
                    projected!=dict(local=q["place"]["local"],projection=[{"downcast":tag},{"field":0}])):
                return
            bb=q["successor"][0]
            test=blocks[bb]
            if (loc(test["end"])!=split or not test.get("tested") or
                    pred[bb,0]!=[tuple(q["at"])]):
                return
            operand=test["tested"]
            if not scratch(operand) or len(defs[operand["local"]])!=1:
                return
            discr=defs[operand["local"]][0]
            d=discr["raw"]
            if (d["at"][0]!=bb or d["op"]!="Discriminant" or d["place"]!=operand
                    or d.get("input")!=q["place"] or not reaches(call,discr)):
                return
            start=dict(test.get("switch",[])).get(str(tag))
            assign=by_at.get(first)
            if start is None or not assign or assign["raw"]["op"]!="Use":
                return
            block=assign["raw"]["at"][0]
            # At most one intermediate FalseEdge/Goto block.
            if start!=block and (blocks[start]["targets"]!=[[block,0]] or
                    pred[block,0]!=[tuple(blocks[start]["end"])]):
                return
            if pred[start,0]!=[tuple(test["end"])]:
                return
            new=assign["raw"]["place"]
            if (new["projection"] or len(defs[new["local"]])!=1
                    or "Desugaring(QuestionMark)" not in vars_[new["local"]].get("pattern",{}).get("lowering",())):
                return
            take=[op for op in site[first] if op["raw"]["k"] in ("Move","Copy")
                    and op["raw"]["place"]==projected and op["raw"].get("ordinal")==0]
            if len(take)!=1 or not reaches(call,take[0]):
                return
            prev=assign
            chain=[assign,take[0]]
            for point in continuation:
                out=by_at.get(point)
                if not out:
                    return
                val=out["raw"]
                pos=1 if val["op"]=="Call" else 0
                reads=[op for op in site[point] if op["raw"]["k"] in ("Move","Copy")
                       and op["raw"]["place"]==new and op["raw"].get("ordinal")==pos]
                if (len(reads)!=1 or val["op"] not in ("Use","Call")
                        or val["at"][0]!=block or val["at"][1]<=prev["raw"]["at"][1]
                        or any(j["raw"]["place"]==new and j["raw"]["at"][0]==block
                            and prev["raw"]["at"][1]<j["raw"]["at"][1]<val["at"][1]
                            and j["raw"]["k"] in ("Move","ScopeEnd","DropSite","Assignment","CallResult")
                            for j in group)):
                    return
                prev=out
                new=val["place"]
                chain.extend((out,reads[0]))
            if tag==0:
                if (new!=r["fact"]["dest"]["id"] or r["witness"]!=f"Point(At({continuation[-1]}))" or
                        chain[-1]["raw"]["k"]!=r["fact"]["stored"]["mode"]):
                    return
            else:
                if (new!=dict(local=0,projection=[]) or blocks[block].get("lang")!="FromResidual"
                        or prev["raw"]["op"]!="Call" or not prev["raw"]["successor"]
                        or r["witness"]!=f"Edge({continuation[-1]}, {loc(prev['raw']['successor'])})"):
                    return
            for part in chain:
                stage(part,"? success payload to binding" if tag==0 else "? residual to caller")
        def stage(row, why):
            if not row["rule"] and not row["stated"]:
                row.setdefault("steps",[]).append([proof,why])
        for proof,r in printed[body]:
            f = r["fact"]
            role = f["kind"]
            if role=="Store" and f.get("stored"):
                receipt=f["stored"]
                key=receipt.get("source")
                payload=key.get("Payload") if isinstance(key,dict) else None
                if payload and payload["question"] and len(r["route"])==3:
                    branch,first,last=r["route"]
                    if branch==payload["call"] and receipt["read"]==last:
                        try_steps(r,branch,payload["split"],first,0,payload["selected"],[last])
                supply=key.get("Produced") if isinstance(key,dict) else None
                form=(f.get("origin") or {})
                element=form.get("Element") if isinstance(form,dict) else None
                if not supply or not element or not element.get("vector"):
                    continue
                pt=supply["at"]
                src=by_at.get(pt)
                at=receipt["read"]
                val=receipt["input"]
                if (not qualified_call(src,supply["callee"]) or src["raw"]["place"]!=val
                        or not src["raw"]["successor"] or loc(src["raw"]["successor"])!=supply["normal"]
                        or receipt["definitions"]!=[pt] or element["read"]!=at
                        or receipt["operand"]!=element["operand"] or receipt["mode"]!="Move"):
                    continue
                move=exact_read(at,val,"Move","Aggregate",receipt["operand"])
                aggregate=by_at.get(at)
                if (not move or not reaches(src,move) or not aggregate or
                        aggregate["raw"]["place"]!=element["aggregate"] or
                        len(r["route"])!=4 or r["route"][:2]!=[pt,at]):
                    continue
                # Rebuild the two steps of vec![...] from the Box
                # aggregate through the final helper with its actual
                # operand index. The printed index must be this element.
                h,last=r["route"][2:]
                output=by_at.get(last)
                components=f["dest"].get("components",[])
                if (not output or output["raw"].get("callee")!="std::boxed::box_assume_init_into_vec_unsafe"
                        or output["raw"]["place"]!=f["dest"]["id"]
                        or r["witness"]!=f"Point(AfterNormal({last}))"
                        or len(components)!=1 or components[0].get("Array",{}).get("index")!=receipt["operand"]):
                    continue
                hand=by_at.get(h)
                root=dict(local=element["aggregate"]["local"],projection=[])
                if not hand or not exact_read(h,root,"Move","Use",0):
                    continue
                use=input_at(last,1,hand["raw"]["place"])
                if use and reaches(hand,use):
                    stage(src,"constructor supplying vector element")
                    stage(move,"move of constructor result to indexed element")
            elif role=="Result":
                if isinstance(f["via"],dict) and f["via"].get("EarlyReturn") and len(r["route"])==5:
                    reason=f["via"]["EarlyReturn"]
                    branch,split,first,*tail=r["route"]
                    if reason["branch"]==branch and input_at(branch,1,reason["input"]):
                        try_steps(r,branch,split,first,1,reason["residual"],tail)
                source=from_edge(r,f["callee"])
                if not source:
                    continue
                q=source["raw"]
                pt=loc(q["at"])
                out=q["place"]
                dst=f["dest"]["id"]
                via=f["via"]
                if via=="Temporary" and dst==out and scratch(out):
                    stage(source,"direct result in a displayed temporary")
                if not isinstance(via,dict):
                    continue
                if "ForFormatting" in via and dst==out and scratch(out):
                    loan=via["ForFormatting"]["loan"]
                    if loan["issue"] in r["route"] and loan["source"]["id"]==out:
                        for op in site[loan["issue"]]:
                            e=op["raw"]
                            if (e["k"]=="Borrow" and e["place"]==out and
                                    e["region"]==loan["region"] and e["loan"]==loan["index"]
                                    and reaches(source,op)):
                                stage(source,"named result lent for formatting")
                                stage(op,"borrow of this result for formatting")
                if "IntegerCast" in via and via["IntegerCast"]["source"]==out:
                    for target in r["route"]:
                        value=by_at.get(target)
                        if not value or value["raw"]["place"]!=dst:
                            continue
                        move=exact_read(target,out,"Move","Cast",0)
                        if move and reaches(source,move):
                            stage(source,"integer result before conversion")
                            stage(move,"cast operand")
                            stage(value,"converted result")
                if "Selection" in via:
                    pick=via["Selection"]
                    target=pick["store"]
                    slot=pick["selected"]
                    value=by_at.get(target)
                    if (not value or value["raw"]["place"]!=dst or pick["call"]!=pt or
                            pick["normal"]!=loc(q["successor"]) or target not in r["route"] or
                            pick["through"] or pick["reborrow"] or pick["final_input"]!=slot or
                            slot!={"local":out["local"],"projection":["deref"]}):
                        continue
                    take=exact_read(target,slot,"Copy","Use",0)
                    if take and reaches(source,take):
                        stage(source,"selected reference read for its value")
                        stage(take,"copy of selected value")
                        stage(value,"destination of selected value")
            elif role in ("Move","Copy") and f["to"]=="Return":
                # The source dot explicitly states the destination. Check
                # that the same MIR read really writes the return place.
                if not r["route"]:
                    continue
                pt=r["route"][0]
                if r["witness"]!=f"Point(At({pt}))":
                    continue
                writer=by_at.get(pt)
                if (writer and writer["raw"]["place"]==dict(local=0,projection=[])
                        and writer["raw"]["op"]=="Use" and f.get("operand")==0):
                    read=exact_read(pt,f["source"]["id"],role,"Use",0)
                    if read:
                        stage(writer,"direct transfer into the return place")
                        stage(read,"operand returned directly")
            elif role=="Relay":
                target = r["delivery"]
                p = f["passed"]
                transfer = input_at(target, f["argument"], p)
                if not transfer or not scratch(p) or not callee(by_at.get(target),f["receiver"]):
                    continue
                for source in defs[p["local"]]:
                    q=source["raw"]
                    if not callee(source,f["callee"]) or q["place"]!=p or not q["successor"]:
                        continue
                    a,b=loc(q["at"]),loc(q["successor"])
                    if (r["witness"]!=f"Edge({a}, {b})" or a not in r["route"] or
                            target not in r["route"] or not reaches(source,transfer)):
                        continue
                    stage(source,"returned value passed to next call")
                    stage(transfer,"returned value consumed as argument")
            elif role=="MacroInput" and f.get("producer"):
                p=f["loan"]["source"]["id"]
                if not scratch(p) or len(f.get("source_call") or [])!=1:
                    continue
                source=by_at.get(f["source_call"][0])
                if not qualified_call(source,f["producer"]) or source["raw"]["place"]!=p:
                    continue
                loan=f["loan"]
                for op in site[loan["issue"]]:
                    e=op["raw"]
                    if (e["k"]=="Borrow" and e["loan"]==loan["index"] and e["place"]==p and
                            e["region"]==loan["region"] and reaches(source,op)):
                        stage(source,"call result borrowed as a macro input")
                        stage(op,"loan of temporary to macro")
            elif role in ("Borrow","Reserve"):
                to=f.get("to") or {}
                arg=to.get("Call") if isinstance(to,dict) else None
                loan=f.get("loan")
                if not arg or not loan or not callee(by_at.get(arg["at"]),arg["callee"]):
                    continue
                start=loan["issue"]
                if start not in r["route"] or arg["at"] not in r["route"]:
                    continue
                for row in site[start]:
                    e=row["raw"]
                    if (e["k"]!=("Borrow" if role=="Borrow" else "Reservation")
                            or e["loan"]!=loan["index"] or e["region"]!=loan["region"]
                            or e["place"]!=loan["source"]["id"]):
                        continue
                    out=by_at.get(start)
                    if not out or out["raw"]["op"]!="Ref" or out["raw"]["place"]!=e["store"]:
                        continue
                    arg_op=input_at(arg["at"],arg["argument"],e["store"])
                    if arg_op and reaches(out,arg_op):
                        stage(out,"temporary receiving reference for a call")
                        stage(arg_op,"reference passed to the exact formal")


def compare(bodies, audit, withheld=()):
    events = [i for b in bodies for i in inventory(b)]
    indexed = {b["body"]:b for b in bodies}
    sites = defaultdict(lambda:defaultdict(list))
    for i in events:
        sites[i["body"]][loc(i["raw"]["at"])].append(i)
        i["required"] = []
        i["stated"] = []
    synthetic = {}
    for row in audit["obligations"]:
        if row["role"] != "Borrow":
            continue
        body,at = contract_site(row)
        loan = row["effect"]["slot"]["Loan"]
        if loan["origin"] == "borrowck":
            synthetic[body,loan["loan"]] = at
    reverse = []
    consumed = set()
    for n,row in enumerate(audit["obligations"]):
        body,at = contract_site(row)
        role = row["role"]
        hits = list(partner(indexed[body],row,at,sites[body],synthetic)) if body in indexed else []
        if role in ("Copy","Move"):
            # Duplicate operands at one issue are distinct. One row may
            # never cover the other by sharing the place or even the text.
            hits = [i for i in hits if (body,i["index"]) not in consumed][:1]
            if hits:
                consumed.add((body,hits[0]["index"]))
        if len(hits) != 1:
            reverse.append(dict(body=body,role=role,stmt=row["stmt"],at=at,count=len(hits),row=n))
            continue
        if role == "Consumed":
            # Derived consequence, not an alternative to a Move.
            continue
        i = hits[0]
        e = i["raw"]
        if role == "Transport" and e["k"] != "Assignment":
            # Matching a transfer supports its own reverse check, not a
            # missing Move/Copy or a missing result.
            continue
        i["required"].append(n)
        proof = row["proof"]
        if proof is None or proof in withheld:
            continue
        rec = audit["records"][proof]
        if "#extra-" in rec["mark"] or ":fn:result" in rec["mark"]:
            continue
        i["stated"].append(proof)
    for n,row in enumerate(audit.get("components",())):
        body, at = row["body"], loc(row["at"])
        hits = []
        for i in sites[body][at]:
            e = i["raw"]
            if (e["k"] == row["role"] and e.get("loan") == row.get("loan")
                    and ("ordinal" not in row or e.get("ordinal")==row["ordinal"])
                    and e.get("successor") == row.get("successor")
                    and ("place" not in row or place(e["place"]) == place(row["place"]))):
                hits.append(i)
        if len(hits) != 1:
            reverse.append(dict(body=body,role=row["role"],stmt=at,at=at,count=len(hits),component=n))
            continue
        i = hits[0]
        i["required"].append("component/" + str(n))
        proof = row["proof"]
        if proof is None or proof in withheld:
            continue
        record = audit["records"][proof]
        if "#extra-" in record["mark"] or ":fn:result" in record["mark"]:
            continue
        if proof not in i["stated"]:
            i["stated"].append(proof)
    # This raw row is the loss of direct liveness of an argument
    # slot. It does not assert that an incoming loan has ended. In
    # particular a parameter can be reassigned before this point.
    # The independent incoming-origin contract remains separate.
    for i in events:
        e=i["raw"]
        if e["k"]!="CallerBoundary" or i["stated"] or not e.get("successor"):
            continue
        body=i["body"]
        p=e["place"]
        at=loc(e["at"])
        arg=indexed[body]["vars"][p["local"]]
        if not arg["arg"] or not arg["ref"] or p["projection"] or e.get("imaginary"):
            continue
        for peer in sites[body][at]:
            q=peer["raw"]
            if place(q["place"])!=place(p):
                continue
            if q["k"]=="ReferenceBranch":
                if q["successor"]!=e["successor"]:
                    continue
            elif q["k"]!="ReferenceLastUse" or q.get("also_defines"):
                continue
            for n in peer["stated"]:
                rec=audit["records"][n]
                fact=rec["fact"]
                if (fact["kind"] not in ("LastUse","DirectLimit","CallerBoundary")
                        or rec["body"]!=body or place(fact["holder"]["id"])!=place(p)):
                    continue
                if n not in i["stated"]:
                    i["stated"].append(n)
                    i["required"].append("argument-slot/"+str(peer["index"]))
    # Replay runtime drop decisions independently. A static use at a
    # Drop terminator does not prove that a destructor executes. A drop
    # flag or a variant test is part of the statement, never an excuse
    # to treat a conditional destructor as unconditional.
    destruction = defaultdict(list)
    for n,record in enumerate(audit["records"]):
        f=record["fact"]
        if f["kind"] not in ("Drop","NoPayload","CheckedUse") or n in withheld:
            continue
        if "#extra-" in record["mark"] or ":fn:result" in record["mark"]:
            continue
        at = re.fullmatch(r"Point\(At\((bb\d+\[\d+\])\)\)",record["witness"])
        if at:
            destruction[record["body"],at[1]].append((n,f))
    for i in events:
        e = i["raw"]
        if e["k"]!="RuntimeDrop" or not e["glue"]:
            continue
        at=loc(e["at"])
        b=indexed[i["body"]]
        block=e["runtime"][0]
        parent=next((j for j in sites[i["body"]][at] if j["raw"]["k"]=="DropSite"),None)
        if not parent:
            continue
        base=parent["raw"]["place"]
        same=place(e["place"])==place(base)
        if same:
            i["required"].extend(x for x in parent["required"] if x not in i["required"])
        candidates=destruction[i["body"],at]
        members={}
        for n,f in candidates:
            if f["kind"]!="Drop" or f["block"]!=block:
                continue
            op=f["decision"]
            if op=="Runtime":
                if place(f["retained"])!=place(e["place"]) or bool(f["cleanup"])!=e["cleanup"]:
                    continue
                if isinstance(f["how"],dict) and "Member" in f["how"]:
                    p=f["place"]["id"]
                    if (same and p["local"]==base["local"] and len(p["projection"])==1
                            and "field" in p["projection"][0] and not base["projection"]):
                        members[p["projection"][0]["field"]]=n
                    continue
            elif op in ("Direct","Replacement","Guard","Alongside","Unwind"):
                if ((op=="Unwind")!=e["cleanup"] or place(f["place"]["id"])!=place(e["place"])
                        or not parent["raw"]["initialized"]):
                    continue
            else:
                continue
            if n not in i["stated"]:
                i["stated"].append(n)
        if members:
            v=b["vars"][base["local"]]
            fields=v.get("drop_fields",[])
            if fields and v.get("closure")==i["body"] and set(members)==set(fields):
                i["stated"].extend(members.values())
                # ABI receiver is hidden but its destruction remains
                # required. All fields with drop glue must be covered.
                if parent["raw"]["initialized"] and not parent["raw"]["absent"]:
                    parent["stated"].extend(members.values())
    for i in events:
        e=i["raw"]
        if e["k"]!="DropSite" or i["stated"] or not e["initialized"]:
            continue
        at=loc(e["at"])
        for n,f in destruction[i["body"],at]:
            if f["kind"]=="NoPayload" and f.get("checked") and place(f["subject"])==place(e["place"]):
                if not any(t["at"]==e["at"] and not t["cleanup"] for t in indexed[i["body"]]["runtime"]):
                    i["stated"].append(n)
    movement_components(indexed,events,audit,withheld)
    return events,reverse


ROOT = Path(__file__).resolve().parents[1]
TESTS = ROOT / "rustviz-plugin/tests"


def inspect_cache(path):
    packed = path.with_suffix(".rustc")
    bodies = [json.loads(row) for row in zlib.decompress(packed.read_bytes()).splitlines()]
    return bodies, json.loads(zlib.decompress(path.read_bytes()))["audit"]


def inspect_source(source):
    with tempfile.TemporaryDirectory() as tmp:
        d = Path(tmp)
        (d/"src").mkdir()
        (d/"src/lib.rs").write_bytes(source.read_bytes())
        (d/"rust-toolchain.toml").write_bytes((ROOT/"rust-toolchain.toml").read_bytes())
        (d/"Cargo.toml").write_text('[package]\nname="event-input"\nversion="0.1.0"\nedition="2024"\n')
        data,log = d/"inventory.jsonl",d/"audit.json"
        env = dict(os.environ,RV3_TOOLTIP_V2="1",RV3_CONTRACT="1",
                   RV3_RUSTC_EVENTS=str(data),RV3_TOOLTIP_LOG=str(log))
        subprocess.run(["cargo","rv-plugin"],cwd=d,env=env,check=True,stdout=subprocess.DEVNULL)
        return [json.loads(line) for line in data.read_bytes().splitlines()],json.loads(log.read_bytes())


def control():
    # Only the fault-injection build has RV3_DROP_FACT. A normal
    # binary must fail this test instead of pretending to kill a fault.
    fixture = TESTS/"book/c4_04_move_let_plain.rs"
    os.environ.pop("RV3_DROP_FACT",None)
    raw, clean = inspect_source(fixture)
    os.environ["RV3_DROP_FACT"] = "Move"
    other, faulty = inspect_source(fixture)
    def moves(bodies, audit):
        events,_ = compare(bodies, audit)
        return [e for e in events if e["raw"]["k"] == "Move"
                and e["owner"] == "binding" and not e["rule"]]
    before, after = moves(raw,clean), moves(other,faulty)
    assert len(before) == len(after) == 1
    assert before[0]["raw"] == after[0]["raw"]
    assert before[0]["required"] and before[0]["stated"]
    assert not after[0]["required"] and not after[0]["stated"], after
    print("product_event killed",after[0]["body"],after[0]["raw"])


def main():
    p = argparse.ArgumentParser(description=__doc__)
    c = p.add_mutually_exclusive_group(required=True)
    c.add_argument("--combos",type=Path)
    c.add_argument("--cache",type=Path)
    c.add_argument("--control",action="store_true",help="run with the fault-injection build only")
    p.add_argument("--withhold",type=Path,action="append",default=[])
    p.add_argument("-o",type=Path,help="compressed JSONL, including all disagreements")
    p.add_argument("-j",type=int,default=4)
    p.add_argument("--book",action="store_true")
    opt = p.parse_args()
    if opt.control:
        control()
        return 0
    if opt.o is None:
        p.error("-o required for a comparison")
    if opt.cache:
        pairs = [(str(f.relative_to(opt.cache))[:-2],f) for f in opt.cache.rglob("*.rs.z")]
    else:
        pairs = [(str(f.relative_to(TESTS)),f) for f in TESTS.rglob("*.rs")]
        pairs += [("combos/"+f.name,f) for f in opt.combos.glob("*.rs")]
    if opt.book:
        pairs = [(n,f) for n,f in pairs if n.startswith("book/")]
    assert pairs
    pairs.sort(key=lambda p:-p[1].stat().st_size)
    held = defaultdict(set)
    for path in opt.withhold:
        with gzip.open(path,"rt") as file:
            for line in file:
                name,index,*_ = line.split("\t")
                held[name].add(int(index))
    stats = defaultdict(Counter)
    extras = Counter()
    keeps = Counter()
    with gzip.open(opt.o,"wt",compresslevel=2) as out, concurrent.futures.ThreadPoolExecutor(opt.j) as pool:
        paths = (f for _,f in pairs)
        results = map(inspect_cache,paths) if opt.cache else pool.map(inspect_source,paths)
        for (name,_),(bodies,audit) in zip(pairs,results,strict=True):
            events,reverse = compare(bodies,audit,held[name])
            restriction = [(b["body"],loan,pt) for b in bodies for loan,pt in b.get("cleanup_keeps",())]
            print(json.dumps(dict(program=name,events=events,reverse=reverse,cleanup_keeps=restriction),separators=(",",":")),file=out)
            suites = ["combos"] if name.startswith("combos/") else ["corpus"]
            if name.startswith("book/"):
                suites.append("book")
            for tag in suites:
                extras.update((tag,r["role"]) for r in reverse)
                keeps[tag,"points"] += len(restriction)
                keeps[tag,"programs"] += int(bool(restriction))
                keeps[tag,"loans"] += len({(body,k) for body,k,_ in restriction})
                for i in events:
                    c = stats[tag,i["raw"]["k"]]
                    c["all"] += 1
                    if i.get("steps"):
                        c["verified-step"] += 1
                    if not (i.get("steps") or i["stated"] or i["rule"]):
                        c["unlinked"] += 1
                    if i["lane"]=="cleanup" and not i["rule"] and not i["stated"]:
                        c["cleanup-uncovered"] += 1
                    if i["rule"] and not i["stated"]:
                        c[i["rule"]+"-total"] += 1
                    if not i["required"]:
                        c["absent"] += 1
                        c[i["rule"] or "new"] += 1
                    c["stated" if i["stated"] else "carved" if i["rule"] else "missing"] += 1
    print(len(pairs),"programs")
    keys = "all absent C1 C2 C3 C4 C5 C6 C7 C8 new stated carved missing cleanup-uncovered C1-total C2-total C3-total C4-total C5-total C6-total C7-total C8-total verified-step unlinked".split()
    print("suite kind",*keys)
    for (suite,k),c in sorted(stats.items()):
        print(suite,k,*(c[x] for x in keys))
    for k,v in sorted(keeps.items()):
        print("cleanup-dependent",*k,v)
    for k,v in sorted(extras.items()):
        print("reverse",*k,v)
    return int(bool(extras or any(c["new"] or c["missing"] for c in stats.values())))


if __name__ == "__main__":
    raise SystemExit(main())
