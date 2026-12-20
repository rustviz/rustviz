#!/usr/bin/env python3
"""Compare the source-independent rustc event stream against the product.

This is a product bookkeeping regression check, not a test of what a
student can read. The latter starts separately from rv3_inventory.py
and the two rendered panels. Every raw occurrence gets a record.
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


from rv3_inventory import (inventory, loc, macro_chain, place, region_endpoints, unnamed_value,
                           runtime_place, every_exit, postdominates)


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


def joined_loan(a,b):
    """Check a two-part phrase in the bookkeeping oracle.

    Pair on both byte intervals, the original loan and the same path.
    The raw operation checks below still have to accept the witnesses.
    """
    p,q=a["fact"],b["fact"]
    loan=p.get("loan")
    if (not loan or loan!=q.get("loan") or not isinstance(loan.get("index"),int)
            or not loan.get("issue") or a["witness"]!="Point(At("+loan["issue"]+"))"
            or any(a.get(k)!=b.get(k) for k in ("arm","label","cue"))
            or any(r.get(k) is not None for k in ("both","contrast") for r in (a,b))
            or any(b[k][0]-a[k][1]!=1 for k in ("range","brief_range"))):
        return False
    if a["phrase"]=="Pointer":
        arg=b.get("pointer_input") or {}
        def step(x):
            m=re.fullmatch(r"bb(\d+)\[(\d+)\]",x or "")
            return (int(m[1]),int(m[2])) if m else None
        u,v,w,z=[step(x) for x in (loan["issue"],arg.get("address"),arg.get("after"),arg.get("call"))]
        return (p["kind"]=="Borrow" and q["kind"]=="End" and loan["kind"]=="Shared"
                and arg.get("argument") in (1,2) and arg.get("holder") is None
                and isinstance(arg.get("callee"),str) and arg.get("source") and arg.get("passed")
                and arg["source"]!=arg["passed"] and all((u,v,w,z))
                and u[0]==v[0]==w[0]==z[0] and u[1]+1==v[1] and v[1]+1==w[1]<=z[1]
                and b["witness"]==f'Edge({arg["address"]}, {arg["after"]})'
                and all(q.get(k) is None for k in ("returning","secondary","link","possible",
                                                  "purpose","guard_end","operand")))
    if (p["kind"]!="Reserve" or q["kind"]!="Activate" or loan["kind"]!="Mutable"
            or p["slice_coercion"] is not False or q.get("method") is not None):
        return False
    dest=p.get("aggregate")
    if a["phrase"]=="Build":
        return (q["site"]=="Aggregate" and isinstance(dest,list) and len(dest)==2
                and isinstance(dest[1],int) and b["witness"]==f'Point(At({dest[0]}))')
    if q["site"]!="Call" or dest is not None:
        return False
    point=re.fullmatch(r"Point\(At\((bb\d+\[\d+\])\)\)",b["witness"])
    if point:
        return (b["home"]==f'Operand({point[1]})' and f'ActivatedAt({point[1]})' in b["evidence"]
                and b["evidence"].startswith(f'BorrowSet bw{loan["index"]} {loan["issue"]} '))
    edge=re.fullmatch(r"Edge\((bb\d+\[\d+\]), (bb\d+\[0\])\)",b["witness"])
    return bool(edge and b["evidence"].startswith((
        edge[1]+" ",f'BorrowEnd@{edge[1]}~{edge[2]}/loan{loan["index"]}; {edge[1]} ')))


def sentence_units(audit):
    """A proof id can own half a sentence. Such fragments stand or
    fall together. Use the typed phrase, same mark and actual byte
    order in both styles; never reconstruct a fact from English."""
    ordered=defaultdict(list)
    units={}
    records=audit["records"]
    for n,r in enumerate(records):
        if r.get("phrase") is None:
            units[n]=(n,)
            if r["fact"]["kind"]=="StorageEnd" and r["fact"].get("parameter"):
                ordered[r["body"],r["panel"],r["node"],r["mark"]].append(n)
        else:
            key=(r["body"],r["panel"],r["node"],r["mark"])
            ordered[key].append(n)
    def part(n):
        q=records[n].get("phrase")
        return next(iter(q)) if isinstance(q,dict) else q
    # Set membership is insufficient when two calls share one mark.
    for group in ordered.values():
        group.sort(key=lambda n:records[n]["range"])
        offset=0
        while offset<len(group):
            first=group[offset]
            tail=group[offset:offset+3]
            roles=tuple(map(part,tail))
            if roles[0] is None:
                # A shortened "nothing dropped" follows, and depends
                # on, the *same parameter's* preceding scope sentence.
                # The scope sentence itself is independently meaningful.
                if roles[:2]==(None,"EmptyParameter"):
                    n=tail[1]
                    a,b=records[first],records[n]
                    p,q=a["fact"],b["fact"]
                    ok=(p["place"]==q.get("place") and q["kind"]=="NoPayload"
                        and q.get("subject")==p["place"]["id"]
                        and q.get("checked") is True and q.get("boxed") is False
                        and not q.get("known") and not q.get("variant")
                        and b.get("drop_regions")==[] and not b.get("moved_string")
                        and all(x.get("arm") is None and x.get("label") is None for x in (a,b))
                        and all(b[k][0]-a[k][1]==1 for k in ("range","brief_range"))
                        and b.get("explain")=="Nothing is left to drop."
                        and b.get("brief")=="Nothing dropped.")
                    units[n]=(first,n) if ok else ()
                    offset+=1
                offset+=1
                continue
            size=0
            if roles[:2] == ("EitherScope", "EitherOutcome"):
                bundle = tuple(tail[:2])
                a, b = (records[n] for n in bundle)
                f, g = a["fact"], b["fact"]
                x, y = ((r.get("arm") or "").partition(" -> ") for r in (a, b))
                ok = (a.get("witness") != b.get("witness") and x[1] and x[0] == y[0] and x[2] != y[2]
                      and all(b[key][0] - a[key][1] == 1 for key in ("range", "brief_range"))
                      and all(f.get(k) == g.get(k) for k in
                              ("kind", "place", "initialized", "scope_resource", "decision"))
                      and all((h["kind"] == "StorageEnd" and h.get("initialized") is True
                               and not h.get("parameter"))
                              or (h["kind"] == "Drop" and h.get("decision") == "Direct"
                                  and h.get("flag") is False and h.get("temporary") is False
                                  and h.get("scope_resource") is True
                                  and h.get("leg") is None and h.get("exit") is None)
                              for h in (f, g)))
                for n in bundle:
                    units[n] = bundle if ok else ()
                offset += 2
                continue
            if roles[:2] in (("Pointer","Address"),("Build","DuringBuild"),("UnnamedCall","DuringCall")):
                bundle=tuple(tail[:2])
                ok=joined_loan(*(records[i] for i in bundle))
                for n in bundle:
                    units[n]=bundle if ok else ()
                offset+=2
                continue
            for accepted in [
                ("SourceLoan","Adapted","FinalCall"),
                ("Subject","Action","Finish"), ("Input","Finish"),
                ("LastDirect","BothPaths","ReturnCopy"),
                ("Coerced","AsParameter"),("Subject","Action"),("Slice","Coercion"),
                ("PackedValue","PackedArgument"),("StaticSource","StaticReceipt"),("SliceFor","Coercion"),
                ("FieldOwner","FieldReceipt","FieldOrigin"),
                ("OptionOwner","OptionValue"),("TryExit","TryRead"),
                ("LastDirect","BothPaths"),("NonCopyReason","NonCopyMove"),
                ("CommonScope","CommonEmpty"), ("EmptyArgument",)
            ]:
                if roles[:len(accepted)]==accepted:
                    size=len(accepted)
                    break
            if not size:
                units[first]=()
                offset+=1
                continue
            bundle=tuple(tail[:size])
            adjacent=all(0<=records[j][key][0]-records[i][key][1]<=1
                for key in ("range","brief_range") for i,j in zip(bundle,bundle[1:]))
            for n in bundle:
                units[n]=bundle if adjacent else ()
            offset+=size
    return units


def movement_components(bodies, events, audit, withheld, units):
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
        def reaches(producer, consumer, *, disjoint_field=None):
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
                    for row in site[loc(y)]:
                        other=row["raw"]
                        if (other["place"]["local"]!=p["local"] or
                                other["k"] not in ("Move","DropSite","ScopeEnd","Assignment","CallResult")):
                            continue
                        # This is only valid for two distinct fields in
                        # rustc's exhaustive partition of a product.
                        part=other["place"]["projection"]
                        if (disjoint_field is not None and other["k"]=="Move" and part
                                and isinstance(part[0],dict) and "field" in part[0]
                                and part[0]["field"]!=disjoint_field
                                and 0<=part[0]["field"]<vars_[p["local"]]["product_fields"]):
                            continue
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
            if (call and name=="vec!" and call["raw"].get("callee") in
                    ("std::boxed::box_assume_init_into_vec_unsafe","alloc::boxed::box_assume_init_into_vec_unsafe")):
                e=call["raw"]
                p=e["place"]
                span=bodies[body]["sites"][loc(e["at"])]
                return (e["k"]=="CallResult" and any(name=="vec" for _,name in span["macros"])
                        and not p["projection"] and vars_[p["local"]]["ty"].startswith(("std::vec::Vec<","alloc::vec::Vec<")))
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
                if not qualified_call(src,name) or not src['raw'].get('successor'):
                    continue
                end=loc(src['raw']['successor'])
                if r['witness']==f"Edge({pt}, {end})":
                    return src
        def try_input(branch, split, first, tag, projected, continuation, *, poll=False):
            # Reconstruct the Try::branch result, its tested discriminant
            # and the concrete operand on the selected continuation.
            # FalseEdge's imaginary target is not an execution path.
            call=by_at.get(branch)
            if not call or not callee(call,"poll" if poll else "branch"):
                return
            q=call["raw"]
            if (blocks[q["at"][0]].get("lang")!=("FuturePoll" if poll else "TryBranch") or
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
                    or ("Desugaring(Await)" if poll else "Desugaring(QuestionMark)") not in
                       vars_[new["local"]].get("pattern",{}).get("lowering",())):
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
            return chain,block,prev,new
        def try_steps(r, branch, split, first, tag, projected, continuation):
            selected=try_input(branch,split,first,tag,projected,continuation)
            if not selected:return
            chain,block,prev,new=selected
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
        def interval_steps(r):
            # This assertion is additional to the occurrence on which
            # the sentence is attached. In particular a successful test
            # cannot account for the failure-report's borrow.
            h=r.get("interval")
            if not h:
                return
            loan=h["loan"]
            start=h["issue"]
            end=h["from"]
            via=h["limit"]
            if start!=loan["issue"]:
                return
            if loan["index"] is None:
                # Not in the BorrowSet. This is the inferred region
                # of a reborrow behind an immutable reference.
                if not isinstance(via,dict) or "Payload" not in via:
                    return
                view=via["Payload"]
                source=loan["source"]["id"]
                f=r["fact"]
                if (f["kind"]!="Store" or loan["receiver"]!=f["dest"]
                        or r["witness"]!=f"Point(At({start}))" or loan["kind"]!="Shared"):
                    return
                projection=source["projection"]
                if (len(projection)!=3 or projection[0]!="deref" or "downcast" not in projection[1]
                        or projection[2]!={"field":0}):
                    return
                origin=by_at.get(view["borrow"])
                if not origin or origin["raw"]["place"]!=dict(local=source["local"],projection=[]):
                    return
                if not any(q["raw"]["k"]=="Borrow" and q["raw"]["kind"]=="Shared" and
                        q["raw"]["store"]==origin["raw"]["place"] and q["raw"]["place"]==view["root"]["id"]
                        for q in site[view["borrow"]]):
                    return
                issues=[item for item in site[start] if item["raw"]["k"]=="Borrow"
                    and item["raw"]["place"]==source and item["raw"]["region"]==loan["region"]
                    and item["raw"]["loan"] is None and item["raw"]["store"]==f["dest"]["id"]]
                ends=[item for item in site[end] if item["raw"]["k"]=="LoanEnd"
                    and item["raw"]["place"]==source and item["raw"]["loan"] is None
                    and loc(item["raw"]["issue"])==start and item["raw"]["region"]==loan["region"]
                    and loc(item["raw"]["successor"])==h["to"]]
                call=by_at.get(end)
                if (len(issues)!=1 or len(ends)!=1 or not reaches(origin,issues[0]) or
                        not call or call["raw"]["k"]!="CallResult" or loc(call["raw"]["successor"])!=h["to"]
                        or not any(m[1]==view["mac"] for m in bodies[body]["sites"][end]["macros"])):
                    return
                dest=by_at.get(start)
                if (dest and dest["raw"]["k"]=="Assignment" and dest["raw"]["op"]=="Ref" and
                        dest["raw"]["place"]==issues[0]["raw"]["store"]==loan["receiver"]["id"]):
                    prove([origin,issues[0],dest,ends[0]],"binding receives immutable reborrow of the selected payload")
                for step in [origin,issues[0],ends[0]]:
                    stage(step,"immutable reborrow of the selected payload")
                return
            idx=loan["index"]
            table=bodies[body]["loans"]
            if idx>=len(table):
                return
            source=loan["source"]["id"]
            if loc(table[idx]["at"])!=start or table[idx]["place"]!=source:
                return
            issues=[item for item in site[start] if item["raw"]["k"]=="Borrow"
                and item["raw"]["place"]==source and item["raw"]["region"]==loan["region"]
                and item["raw"]["loan"]==idx and item["raw"]["store"]==table[idx]["store"]]
            receiver=isinstance(via,dict) and "Receiver" in via
            if receiver and loan["kind"]=="Mutable":
                issues=[item for item in site[start] if item["raw"]["k"]=="Reservation"
                    and item["raw"]["place"]==source and item["raw"]["region"]==loan["region"]
                    and item["raw"]["loan"]==idx and item["raw"]["store"]==table[idx]["store"]]
            ends=[item for item in site[end] if item["raw"]["k"]=="LoanEnd"
                and item["raw"]["place"]==source and item["raw"]["loan"]==idx
                and loc(item["raw"]["successor"])==h["to"]]
            if len(issues)!=1 or len(ends)!=1:
                return
            e=ends[0]["raw"]
            bb=blocks[e["at"][0]]
            if not scratch(source):
                return
            f=r["fact"]
            if receiver:
                route=via["Receiver"]
                root=by_at.get(route["producer"])
                call=by_at.get(end)
                slot=table[idx]["store"]
                ptr=by_at.get(start)
                read=input_at(end,1,slot)
                on=route.get("on")
                if "iterator" in route: # Previously serialized intervals.
                    on={"Iterator":route["iterator"]} if route["iterator"] else "Receipt"
                if on=="Receipt":
                    if (f["kind"]!="Result" or f["via"]!="Temporary" or f["dest"]!=loan["source"]
                            or f["dest"]["ty"]!="Value"):
                        return
                    maker=f["callee"]
                elif isinstance(on,dict) and set(on)=={"Method"}:
                    maker=on["Method"]
                    if (loan["kind"]!="Shared" or f["kind"]!="Result" or f["via"]!="Temporary"
                            or route["method"]!=f["callee"] or not call or point_edge(call)!=r["witness"]
                            or call["raw"]["place"]!=f["dest"]["id"]):
                        return
                elif isinstance(on,dict) and set(on)=={"Iterator"}:
                    iterator=on["Iterator"]
                    if isinstance(iterator,dict):
                        maker=iterator["maker"]
                        if not root or (iterator["ty"] is not None and
                                root["raw"]["type"].partition("<")[0].split("::")[-1]!=iterator["ty"]):
                            return
                    else:
                        maker=iterator
                    if (bb.get("lang")!="IteratorNext" or loan["kind"]!="Mutable"
                            or table[idx].get("activate")!=e["at"]):
                        return
                    if f["kind"]=="Relay":
                        if ("Direct" not in f["mode"] or f["argument"]!=1 or f["callee"]!=route["method"]):
                            return
                    elif f["kind"]=="Result" and isinstance(f["via"],dict) and "WithInputs" in f["via"]:
                        chain=f["via"]["WithInputs"]
                        inner=chain["first"]
                        result=by_at.get(r["delivery"])
                        moved=input_at(r["delivery"],1,inner["temporary"])
                        if (chain["second"] or chain["producer"]!=route["method"] or not call
                                or inner["argument"]!=1 or inner["call"]!=end or inner["normal"]!=h["to"]
                                or inner["temporary"]!=call["raw"]["place"] or not moved
                                or not reaches(call,moved) or not qualified_call(result,f["callee"])
                                or result["raw"]["place"]!=f["dest"]["id"] or point_edge(result)!=r["witness"]):
                            return
                    else:
                        return
                else:
                    return
                if (not qualified_call(root,maker)
                        or root["raw"]["place"]!=source or not reaches(root,issues[0])
                        or not ptr or ptr["raw"]["op"]!="Ref" or ptr["raw"]["place"]!=slot
                        or slot!=route["receiver"] or not read or read["raw"]["k"]!="Move"
                        or not reaches(ptr,read) or not callee(call,route["method"])
                        or not bb.get("method") or bb.get("call_source")!="Normal"
                        or call["raw"]["successor"]!=e["successor"] or e["imaginary"]
                        or [e["successor"],idx] not in bodies[body]["region_exits"]):
                    return
                activation=[q for q in site[end] if q["raw"]["k"]=="Activation" and
                            q["raw"]["place"]==source and q["raw"]["loan"]==idx]
                if loan["kind"]=="Mutable":
                    if (issues[0]["raw"]["kind"]!="Mut { kind: TwoPhaseBorrow }" or
                            table[idx].get("activate")!=e["at"] or len(activation)!=1):
                        return
                elif (loan["kind"]!="Shared" or issues[0]["raw"]["kind"]!="Shared" or
                        activation or table[idx].get("activate")):
                    return
                prove([root,issues[0],ptr,*activation,read,ends[0]],"temporary borrowed as method receiver")
                return
            if isinstance(via,dict) and "Argument" in via:
                ride=via["Argument"]
                root=by_at.get(ride["producer"])
                slot=table[idx]["store"]
                ptr=by_at.get(start)
                again=ride["reborrow"]
                second=by_at.get(again)
                use=by_at.get(ride["call"])
                if (f["kind"]!="Result" or f["via"]!="Temporary" or f["dest"]!=loan["source"]
                        or not qualified_call(root,f["callee"]) or root["raw"]["place"]!=source
                        or not reaches(root,issues[0]) or not ptr or ptr["raw"]["op"]!="Ref"
                        or ptr["raw"]["place"]!=slot or not scratch(slot)
                        or not second or second["raw"]["op"]!="Ref" or not reaches(ptr,second)
                        or not qualified_call(use,ride["callee"]) or use["raw"]["arity"]!=1):
                    return
                arg=second["raw"]["place"]
                read=input_at(ride["call"],1,arg)
                if not read or read["raw"]["k"]!="Move" or not reaches(second,read):
                    return
                j=ride["index"]
                base=dict(local=slot["local"],projection=["deref"])
                extra=[q["raw"] for q in site[again] if q["raw"]["k"] in ("Borrow","Reservation")
                       and q["raw"]["place"]==base and q["raw"]["store"]==arg and q["raw"]["loan"]==j
                       and q["raw"]["region"]==ride["region"]]
                last=[q["raw"] for q in site[end] if q["raw"]["k"]=="LoanEnd" and q["raw"]["place"]==base
                      and q["raw"]["loan"]==j and not q["raw"]["imaginary"]
                      and q["raw"]["successor"]==e["successor"]]
                if len(extra)!=1 or len(last)!=1 or e["imaginary"]:
                    return
                if j is None:
                    if (loan["kind"]!="Shared" or extra[0]["kind"]!="Shared"
                            or loc(last[0]["issue"])!=again or last[0]["region"]!=ride["region"]):
                        return
                elif (j>=len(table) or loan["kind"]!="Mutable" or extra[0]["k"]!="Reservation"
                        or table[j].get("activate")!=use["raw"]["at"]
                        or [e["successor"],j] not in bodies[body]["region_exits"]):
                    return
                mac=ride["assertion"]
                if mac:
                    if (mac not in ("assert_eq","assert_ne") or not bb.get("switch")
                            or len(bb["targets"])!=2 or not any(name==mac for _,name in
                                bodies[body]["sites"][end]["macros"])):
                        return
                    good="1" if mac=="assert_eq" else "0"
                    chosen=dict(bb["switch"]).get(good,bb["otherwise"])
                    if (e["successor"]!=[chosen,0] or not reaches(use,ends[0]) or
                            not any(k!=chosen and blocks[k].get("callee")=="core::panicking::assert_failed"
                                    for k,_ in bb["targets"])):
                        return
                elif ride["call"]!=end or e["successor"]!=use["raw"]["successor"]:
                    return
                prove([root,issues[0],ptr,ends[0]],"explicit temporary reference supplied to function")
                return
            if isinstance(via,dict) and "Guard" in via:
                route=via["Guard"]
                if f["kind"]!="Result" or f["via"]!="Temporary" or f["dest"]["id"]!=source:
                    return
                root=by_at.get(route["guard"]["call"])
                if not (qualified_call(root,f["callee"]) and root["raw"]["place"]==source
                        and reaches(root,issues[0])):
                    return
                mutable=loan["kind"]=="Mutable"
                if issues[0]["raw"]["kind"]!=("Mut { kind: Default }" if mutable else "Shared"):
                    return
                slot=table[idx]["store"]
                ptr=by_at.get(start)
                deref=by_at.get(route["deref"])
                read=input_at(route["deref"],1,slot)
                if (not read or not ptr or ptr["raw"]["place"]!=slot or ptr["raw"]["op"]!="Ref"
                        or not reaches(ptr,read) or not callee(deref,"deref_mut" if mutable else "deref")):
                    return
                referent=dict(local=deref["raw"]["place"]["local"],projection=["deref"])
                if route["call"]:
                    if len(route["through"])!=1 or not callee(by_at.get(end),route["call"]):
                        return
                    ref=by_at.get(route["through"][0])
                    if not ref or ref["raw"]["op"]!="Ref":
                        return
                    uses=[q for q in site[route["through"][0]] if q["raw"]["k"] in ("Borrow","Reservation")
                        and q["raw"]["place"]==referent and q["raw"]["store"]==ref["raw"]["place"]]
                    last=input_at(end,1,ref["raw"]["place"])
                    if (len(uses)!=1 or not reaches(deref,uses[0]) or not last or not reaches(ref,last)
                            or by_at[end]["raw"]["successor"]!=e["successor"]):
                        return
                else:
                    write=by_at.get(end)
                    if (not mutable or route["through"] or not write or write["raw"]["k"]!="Assignment"
                            or write["raw"]["place"]!=referent):
                        return
                    # DerefMut's result itself is the pointer. A store
                    # through it does not assign to the pointer slot.
                    if defs[referent["local"]]!=[deref,write] or not deref["raw"]["successor"]:
                        return
                for step in [ptr,read,deref,issues[0],ends[0]]:
                    stage(step,"borrow of temporary guard through dereference")
                return
        def prove(path,why):
            # Record every site in this chain, including its already
            # accounted for endpoints. No operation receives credit
            # unless the whole typed linkage succeeded.
            if not path or not all(path):
                return
            chain=dict(proofs=list(units[proof]),reason=why,events=[i["index"] for i in path])
            for step in path:
                if step["rule"] or step["stated"]:
                    continue
                step.setdefault("chains",[]).append(chain)
                stage(step,why)

        def receiver_call(call,name):
            if qualified_call(call,name):
                return True
            if not call or call["raw"]["k"]!="CallResult" or not name:
                return False
            # Type-qualified inherent methods. Match the owner and
            # actual operation on this same MIR call, e.g. Box::new.
            path=call["raw"].get("callee") or ""
            return bool(re.search(r"(?:^|::)"+re.escape(name.split("::")[0])+
                        r"(?:::\<[^<>]*\>)?::"+re.escape(name.split("::")[-1])+r"$",path)
                        and name.count("::")==1)

        def point_edge(row):
            if not row or row["raw"]["k"]!="CallResult" or not row["raw"]["successor"]:
                return None
            return f'Edge({loc(row["raw"]["at"])}, {loc(row["raw"]["successor"])})'

        def component(agg,what):
            # Check the aggregate actually installed by rustc. MIR
            # operand ordinals are field indices, not source order.
            ty=agg.get("aggregate")
            if not ty or len(what)!=1:
                return
            (kind,desc),=what.items()
            n=desc if kind=="Tuple" else desc.get("index") if isinstance(desc,dict) else None
            if type(n)!=int or not 0<=n<ty["arity"]:
                return
            suffix=[{"field":n}]
            if kind=="Array" and ty["kind"]=="array":
                if ty["arity"]!=desc.get("length"):
                    return
                suffix=[dict(constant_index=dict(offset=n,from_end=False,min_length=ty["arity"]))]
            elif kind=="Field" and ty["kind"]=="struct":
                if ty["fields"][n]!=desc["field"] or ty["adt"]!=desc["adt"]:
                    return
            elif kind=="Variant" and ty["kind"]=="enum":
                if (desc["variant"]!=ty["variant"] or ty["name"]!=desc["variant_name"] or
                        ty["arity"]!=desc["arity"] or desc["field"]!=ty["fields"][n]):
                    return
                suffix.insert(0,{"downcast":ty["variant"]})
            elif kind!="Tuple" or ty["kind"]!="tuple":
                return
            root=agg["place"]
            return n,dict(local=root["local"],projection=root["projection"]+suffix)

        products=defaultdict(lambda:defaultdict(list))
        def product_transfer(r):
            f=r["fact"]
            route=r["route"]
            if len(route)<2 or r["delivery"]!=route[-1]:
                return
            first,*mid,last=route
            item=by_at.get(first)
            operation=by_at.get(last)
            if not item or not operation:
                return
            q=item["raw"]
            dst=operation["raw"]
            what=f["kind"]
            if what=="Borrow" and not mid and isinstance(f["to"],dict):
                issue=f["loan"]
                if (issue["issue"]!=first or r["witness"]!=f"Point(At({first}))"
                        or q["op"]!="Ref" or not scratch(q["place"])):
                    return
                borrow=[i for i in site[first] if i["raw"]["k"]=="Borrow"
                    and i["raw"]["store"]==q["place"] and i["raw"]["loan"]==issue["index"]
                    and i["raw"]["region"]==issue["region"] and i["raw"]["place"]==issue["source"]["id"]]
                if len(borrow)!=1:
                    return
                if "Capture" in f["to"]:
                    arg=f["to"]["Capture"]
                    closure=arg["closure"]["id"]
                    shape=dst.get("aggregate") or {}
                    if (shape.get("kind")!="closure" or dst["place"]!=closure
                            or arg["field"]>=shape["arity"]):
                        return
                    read=exact_read(last,q["place"],"Move","Aggregate",arg["field"])
                elif "Invocation" in f["to"]:
                    recipient=f["to"]["Invocation"]
                    if (recipient["at"]!=last or dst.get("arity")!=2 or
                            dst.get("callable") not in ("Fn","FnMut")):
                        return
                    read=input_at(last,1,q["place"])
                else:
                    return
                if read and reaches(item,read):
                    prove([borrow[0],item,read],"reference supplied to closure capture or receiver")
                return
            if what=="Relay" and isinstance(f["mode"],dict) and "Packed" in f["mode"]:
                via=f["mode"]["Packed"]
                if (not mid or len(mid)!=len(via["parts"]) or r["witness"]!=point_edge(item)
                        or not receiver_call(item,f["callee"]) or not receiver_call(operation,f["receiver"])):
                    return
                prev=item
                steps=[item]
                chain=[]
                for pt,what in zip(mid,reversed(via["parts"])):
                    pack=by_at.get(pt)
                    if not pack:
                        return
                    slot=component(pack["raw"],what)
                    if not slot:
                        return
                    source=prev["raw"]["place"]
                    take=exact_read(pt,source,"Move","Aggregate",slot[0])
                    if not take:
                        take=exact_read(pt,source,"Copy","Aggregate",slot[0])
                    if not take or not reaches(prev,take):
                        return
                    q=take["raw"]
                    mode="ByValue" if q["k"]=="Move" and q["copy_type"] else q["k"]
                    if not chain and mode!=via["how"]:
                        return
                    chain.append((pack,take,slot[0]))
                    steps.extend([take,pack])
                    prev=pack
                use=input_at(last,f["argument"],f["passed"])
                if not use or prev["raw"]["place"]!=f["passed"] or not reaches(prev,use):
                    return
                # Each printed leaf must have a complete route. A
                # composite transfer is due until all leaves agree
                # on this exact constructor AND consumption.
                prove([item,chain[0][1]],"returned operand packed for the exact formal")
                steps.append(use)
                child=None
                for j,(pack,take,field) in enumerate(chain):
                    consumer=chain[j+1][1] if j+1<len(chain) else use
                    key=(pack["index"],consumer["index"])
                    products[key][field].append((child,proof,steps))
                    child=key
                return
            if mid or dst["op"]!="Aggregate":
                return
            if what in ("Copy","Move") and isinstance(f["to"],dict) and "Place" in f["to"]:
                place=f["to"]["Place"]
                mode="Move"
                read=exact_read(first,f["source"]["id"],what,"Use",f["operand"])
                if not read or q["op"]!="Use" or r["witness"]!=f"Point(At({first}))":
                    return
                path=[read,item]
            elif what=="Result" and isinstance(f["via"],dict) and "Staged" in f["via"]:
                place=f["dest"]
                stage_info=f["via"]["Staged"]
                if (not receiver_call(item,f["callee"]) or r["witness"]!=point_edge(item)
                        or stage_info["source"]!=q["place"] or stage_info["assignment"] is not None):
                    return
                mode="Copy" if stage_info["copy"] else "Move"
                path=[item]
            else:
                return
            if not place.get("components"):
                return
            expected=component(dst,place["components"][-1])
            if not expected or expected[1]!=place["id"]:
                return
            if what=="Result" and stage_info["operand"]!=expected[0]:
                return
            take=exact_read(last,q["place"],mode,"Aggregate",expected[0])
            if take and reaches(item,take):
                # A field transfer does not imply the other fields
                # were initialized. Do not credit the entire assignment.
                prove(path+[take],"value supplied to exact aggregate field")
        def loan_assignment(at,place=None):
            assign=by_at.get(at)
            if not assign or assign["raw"]["op"]!="Ref":
                return
            issues=[i for i in site[at] if i["raw"]["k"] in ("Borrow","Reservation")
                    and i["raw"]["store"]==assign["raw"]["place"]
                    and (place is None or i["raw"]["place"]==place)]
            if len(issues)==1:
                return issues[0],assign

        def supplied_temp(producer, endpoint):
            if not isinstance(endpoint,dict):
                return
            at=endpoint["at"]
            p=producer["raw"]["place"]
            if not scratch(p) or not receiver_call(by_at.get(at),endpoint["callee"]):
                return
            arg=exact_read(at,p,"Move","Call",endpoint["argument"])
            if arg and endpoint["argument"]>=1 and reaches(producer,arg):
                return arg

        def macro_boundary(r):
            f=r["fact"]
            def names(at,name):
                path=bodies[body]["sites"][at]["macros"]
                return path and path[-1][1].split("::")[-1]==name
            if f["kind"]=="Store" and isinstance(f.get("origin"),dict):
                origin=f["origin"].get("Aggregate",{})
                field=origin.get("expanded")
                if not field or not r["route"]:
                    return
                start=field["produce"]
                end=r["route"][-1]
                product=by_at.get(end)
                src=by_at.get(start)
                if (not src or not product or not names(start,field["mac"]) or
                        src["raw"]["place"]!=field["slot"] or f["dest"]["id"]!=product["raw"]["place"] or
                        r["witness"]!=f"Point(At({end}))"):
                    return
                shape=product["raw"].get("aggregate") or {}
                index=field["index"]
                if (shape.get("kind")!="struct" or shape["adt"]!=origin["form"].get("Struct") or
                        not 0<=index<shape["arity"] or shape["fields"][index]!=field["name"]):
                    return
                take=exact_read(end,field["slot"],"Move","Aggregate",index)
                if take and reaches(src,take):
                    prove([src,take,product],"macro expression supplying the selected struct field")
            if f["kind"]=="Borrow" and isinstance(f.get("usage"),dict):
                x=f["usage"].get("MacroTuple")
                if not x or not names(x["pack"],x["mac"]):
                    return
                loan=f["loan"]
                start=loan["issue"]
                pair=loan_assignment(start,loan["source"]["id"])
                product=by_at.get(x["pack"])
                if (not pair or not product or pair[0]["raw"]["loan"]!=loan["index"]
                        or pair[0]["raw"]["region"]!=loan["region"] or loan["kind"]!="Shared"
                        or r["witness"]!=f"Point(At({start}))"):
                    return
                shape=product["raw"].get("aggregate") or {}
                if shape.get("kind")!="tuple" or not 0<=x["field"]<shape["arity"]:
                    return
                take=exact_read(x["pack"],pair[1]["raw"]["place"],"Move","Aggregate",x["field"])
                if take and reaches(pair[1],take):
                    prove([*pair,take],"reference passed directly into this macro expansion")

        def empty_argument(r):
            f=r["fact"]
            x=r.get("supplied")
            if not x or f["kind"]!="Result" or f["via"]!="Whole" or len(r["route"])!=1:
                return
            at=r["route"][0]
            c=by_at.get(at)
            slot=x["slot"]
            build=by_at.get(x["build"])
            if (not receiver_call(c,f["callee"]) or c["raw"]["place"]!=f["dest"]["id"] or
                    r["witness"]!=point_edge(c) or not build or not scratch(slot) or build["raw"]["place"]!=slot):
                return
            q=build["raw"]
            shape=q.get("aggregate") or {}
            if shape.get("arity")!=0 or q.get("repr",{}).get("glue") is not False:
                return
            if shape["kind"]=="closure":
                if shape["owner"]!=x["closure"] or x["variant"] is not None:
                    return
            elif (shape["kind"]!="enum" or c["raw"]["arity"]!=1 or
                    [shape["adt"],shape["variant"],shape["name"]]!=x["variant"]):
                return
            operand=exact_read(at,slot,"Move","Call",x["argument"])
            if operand and reaches(build,operand):
                prove([build,operand,c],"named result of call with explicit empty variant or captureless closure")

        deliveries=[]

        def immutable_view(issue):
            # A second, unindexed &*tmp through a unique anonymous
            # immutable reference. The incoming loan itself must have
            # its own statement. A mutable downgrade, named intermediate,
            # indexed reborrow, or end cannot inherit this proof.
            e=issue["raw"]
            p=e["place"]
            l=p["local"]
            if (e["k"]!="Borrow" or e["kind"]!="Shared" or e["loan"] is not None
                    or p["projection"]!=["deref"] or not vars_[l]["immutable_ref"]
                    or len(defs[l])!=1):
                return
            made,=defs[l]
            origin=loan_assignment(loc(made["raw"]["at"]))
            if (origin and origin[0]["stated"] and origin[0]["raw"]["k"]=="Borrow" and
                    origin[0]["raw"]["kind"]=="Shared" and reaches(made,issue)):
                return origin

        def store_delivery(n,r):
            # Only a complete assignment of the named aggregate gives
            # each of its immediate operands the same delivery. A receipt
            # for one field, a partial write or a pattern does not.
            f=r["fact"]
            if f["kind"]!="Store" or len(r["route"])!=1:
                return
            origin=f["origin"]
            at,=r["route"]
            if not isinstance(origin,dict) or "Aggregate" not in origin:
                if (r["witness"]!=f"Point(At({at}))" or f["dest"]["ty"]!="SharedRef"
                        or f["dest"].get("components")):
                    return
                pair=loan_assignment(at)
                if not pair or pair[1]["raw"]["place"]!=f["dest"]["id"] or n not in pair[1]["stated"]:
                    return
                prev=immutable_view(pair[0])
                if prev:
                    cover_rows([*prev,*pair],[prev[0]["stated"][0],n],units,
                               "immutable borrow through an unnamed reference into its stated holder")
                return
            pack=by_at.get(at)
            if (not pack or r["witness"]!=f"Point(At({at}))" or
                    pack["raw"]["k"]!="Assignment" or pack["raw"]["op"]!="Aggregate" or
                    pack["raw"]["place"]!=f["dest"]["id"] or n not in pack["stated"]):
                return
            a=origin["Aggregate"]
            shape=pack["raw"].get("aggregate")
            if not shape or a["arity"]!=shape["arity"] or a.get("expanded"):
                return
            form=a["form"]
            kind=shape["kind"]
            if kind=="enum":
                if form!={"Variant":dict(name=shape["name"],index=shape["variant"])}:
                    return
            elif kind=="struct":
                if form!={"Struct":shape["adt"]} or a.get("record_copy"):
                    return
            elif (kind,form) not in (("array","Array"),("tuple","Tuple")):
                return
            deliveries.append((n,[pack]))

        def discarded_product(n,r):
            # A direct whole drop is a terminal receipt too. Require
            # independent receipts on the static and lowered drops,
            # an initialized root on every incoming path and no alias
            # through which the unnamed value could have been replaced.
            f=r["fact"]
            if (f["kind"]!="Drop" or not f["temporary"] or f["flag"] or
                    f["decision"]!="Direct" or f.get("exit") is not None):
                return
            p=f["place"]["id"]
            if not scratch(p) or len(defs[p["local"]])!=1:
                return
            pack,=defs[p["local"]]
            if pack["raw"]["place"]!=p or pack["raw"]["op"]!="Aggregate":
                return
            drops=[x for x in group if x["raw"]["k"]=="DropSite" and
                   x["raw"]["place"]==p and n in x["stated"]]
            if len(drops)!=1:return
            drop,=drops
            q=drop["raw"]
            arrivals=q.get("arrivals")
            if (r["witness"]!=f'Point(At({loc(q["at"])}))' or q["replace"] or
                    not q["tracked"] or not q["drop_live"] or not q["glue"] or
                    q["absent"] or p not in q["initialized"] or not arrivals or
                    not all(v["whole"] and v["root"] and not v["absent"] for v in arrivals)
                    or not reaches(pack,drop)):
                return
            if any(i["raw"]["place"]["local"]==p["local"]
                   and i["raw"]["k"] in ("Borrow","Reservation","Move","Copy","ReferentWrite")
                   for i in group):
                return
            lowered=[i for i in group if i["raw"]["k"]=="RuntimeDrop" and
                     i["raw"]["at"]==q["at"] and i["raw"]["place"]==p and n in i["stated"]]
            if len(lowered)!=1:return
            row,=lowered
            e=row["raw"]
            if (e["runtime"][0]!=f["block"] or e["guard"] or e["cleanup"] or e["pointer"]
                    or e["variant_gate"] or not e["glue"]):
                return
            prove([pack,drop,row],"complete unnamed product at its direct destructor")
            deliveries.append((n,[pack,drop,row]))

        def deliver_components(proof,terminal):
            # Walk back from a proved whole-value delivery on normal
            # execution. A child must be the very operand at that field,
            # with one dominating producer and no intervening move or
            # write. Never infer a loan, call result, or use of a binding
            # from the fact that its output gets packed.
            pending=[terminal]
            while pending:
                path=pending.pop()
                pack=path[0]
                raw=pack["raw"]
                shape=raw.get("aggregate")
                if not shape or shape["kind"] not in ("array","tuple","enum","struct"):
                    continue
                at=loc(raw["at"])
                operands=[x for x in site[at] if x["raw"]["k"] in ("Copy","Move")
                          and x["raw"]["op"]=="Aggregate"]
                positions=[x["raw"]["ordinal"] for x in operands]+shape["constants"]
                if sorted(positions)!=list(range(shape["arity"])):
                    continue
                for read in operands:
                    p=read["raw"]["place"]
                    if not scratch(p) or len(defs[p["local"]])!=1:
                        continue
                    producer,=defs[p["local"]]
                    if (producer["raw"]["place"]!=p or producer in path or
                            not reaches(producer,read)):
                        continue
                    q=producer["raw"]
                    chain=[producer,read,*path]
                    sources=[proof]
                    if q["k"]=="Assignment" and q["op"]=="Aggregate":
                        if (not q.get("aggregate") or
                                q["aggregate"]["kind"] not in ("array","tuple","enum","struct")):
                            continue
                        pending.append(chain)
                    elif q["k"]=="Assignment" and q["op"]=="Ref":
                        pair=loan_assignment(loc(q["at"]))
                        if not pair:
                            continue
                        chain.insert(0,pair[0])
                        if pair[0]["stated"]:
                            sources.append(pair[0]["stated"][0])
                        else:
                            prev=immutable_view(pair[0])
                            if not prev:
                                continue
                            chain=[*prev,*chain]
                            sources.append(prev[0]["stated"][0])
                    elif q["op"]=="Use" and q["k"]=="Assignment" and not producer["stated"]:
                        # A hidden staging move must start with the
                        # printed transfer of the actual source.
                        take=[i for i in site[loc(q["at"])] if i["raw"]["k"]=="Move"
                              and i["raw"]["op"]=="Use" and i["raw"]["ordinal"]==0 and i["stated"]]
                        if len(take)!=1:continue
                        first,=take
                        ids=[n for n in first["stated"] if audit["records"][n]["fact"]["kind"] in ("Consumed","Move")
                             and audit["records"][n]["fact"]["source"]["id"]==first["raw"]["place"]
                             and audit["records"][n]["witness"]==f'Point(At({loc(q["at"])}))']
                        if not ids:continue
                        sources.append(ids[0])
                        chain.insert(0,first)
                    else:
                        if q["k"]=="CallResult" and not q["successor"]:
                            continue
                        if not producer["stated"]:
                            continue
                        sources.append(producer["stated"][0])
                    cover_rows(chain,sources,units,"unnamed operand delivered inside the complete aggregate")

        def constructed_argument(r):
            f=r["fact"]
            if f["kind"]!="Constructed" or len(r["route"])!=2 or ":fn:" not in r["mark"]:
                return
            build,call=r["route"]
            item=by_at.get(build)
            if (not item or item["raw"]["place"]!=f["slot"] or call!=f["passed"]["at"]
                    or r["witness"]!=f"Point(At({call}))" or item["raw"]["op"]!="Aggregate"):
                return
            shape=item["raw"].get("aggregate") or {}
            if (shape.get("kind") not in ("enum","struct") or shape["adt"]!=f["adt"] or
                    shape["name"]!=f["variant"] or shape["variant"]!=f["tag"] or
                    shape["arity"]!=f["fields"] or
                    shape["fields"] and f["tuple"]!=(shape["fields"][0]=="0")):
                return
            given=supplied_temp(item,f["passed"])
            if given:
                deliveries.append((proof,[item,given]))
                prove([item,given],"complete unnamed constructor passed at the corresponding call mark")

        def reborrow_chain(r):
            f=r["fact"]
            route=r["route"]
            role=f["kind"]
            if role=="Borrow":
                usage=f.get("usage")
                if not isinstance(usage,dict) or "Environment" not in usage:
                    return
                env=usage["Environment"]
                loan=f["loan"]
                issue=loan["issue"]
                at=env["aggregate"]
                agg=by_at.get(at)
                subject=loan_assignment(issue,loan["source"]["id"])
                if (not agg or not subject or r["witness"]!=f"Point(At({issue}))" or
                        subject[0]["raw"]["loan"]!=loan["index"] or subject[0]["raw"]["region"]!=loan["region"]):
                    return
                shape=agg["raw"].get("aggregate") or {}
                if (shape.get("kind")!="closure" or shape["owner"]!=env["owner"]
                        or env["field"]>=shape["arity"]):
                    return
                use=exact_read(at,subject[1]["raw"]["place"],"Move","Aggregate",env["field"])
                if use and reaches(subject[1],use):
                    prove([*subject,use],"capture in matching closure environment")
                    arg=supplied_temp(agg,env.get("passed"))
                    if arg and env["closure"] is None:
                        prove([*subject,use,agg,arg],"the closure capturing this borrow goes to the named call")
                return
            if role not in ("Relay","Result"):
                return
            call=next((by_at[p] for p in route if p in by_at and point_edge(by_at[p])==r["witness"]),None)
            if not call or not receiver_call(call,f["callee"]):
                return
            q=call["raw"]
            at=loc(q["at"])
            suffix=route[route.index(at)+1:]
            prefix=route[:route.index(at)]
            ref=lambda output:dict(local=output["local"],projection=["deref"])
            if role=="Result":
                dst=f["dest"]["id"]
                via=f["via"]
                if isinstance(via,dict) and "Selection" in via:
                    selection=via["Selection"]
                    if (not selection["reborrow"] or selection["call"]!=at or not suffix
                            or selection["selected"]!=ref(q["place"])
                            or selection["normal"]!=loc(q["successor"])
                            or selection["through"]!=suffix[:-1] or selection["store"]!=suffix[-1]):
                        return
                elif via=="Reborrow" and len(suffix)==1:
                    selection=None
                else:
                    return
                previous=call
                path=[call]
                for i,pt in enumerate(suffix):
                    source=ref(previous["raw"]["place"])
                    view=loan_assignment(pt,source)
                    if not view or not reaches(previous,view[0]):
                        return
                    previous=view[1]
                    path.extend(view)
                if (selection and source!=selection["final_input"] or
                        previous["raw"]["place"]!=dst or r["delivery"]!=suffix[-1]):
                    return
                prove(path,"returned reference reborrowed into exact destination")
                return
            mode=f["mode"]
            if (len(suffix)<2 or not isinstance(mode,dict)
                    or not mode.keys() & {"Lent","Reborrow"}):
                return
            *hops,use,target=suffix
            previous=call
            route_prefix=[call]
            for hop in hops:
                relay=loan_assignment(hop,ref(previous["raw"]["place"]))
                if not relay or not reaches(previous,relay[0]) or relay[0]["raw"]["kind"]!="Shared":
                    return
                route_prefix.extend(relay)
                previous=relay[1]
            via=loan_assignment(use,ref(previous["raw"]["place"]))
            formal=input_at(target,f["argument"],f["passed"])
            if (not via or not formal or via[1]["raw"]["place"]!=f["passed"]
                    or not receiver_call(by_at.get(target),f["receiver"])
                    or r["delivery"]!=target or not reaches(previous,via[0]) or not reaches(via[1],formal)):
                return
            final_kind=(mode.get("Lent") or mode["Reborrow"])["kind"]
            actual=via[0]["raw"]["kind"]
            if not (actual==final_kind=="Shared" or final_kind=="Mutable" and actual.startswith("Mut ")):
                return
            path=[*route_prefix,*via,formal]
            if "Reborrow" in mode:
                # Establish the incoming operand back to the named
                # owner. With a stated coercion target also require
                # the corresponding Deref operation.
                if not prefix:
                    return
                if mode["Reborrow"].get("target") is not None:
                    if f["callee"] not in ("deref","deref_mut"):
                        return
                elif not (blocks[q["at"][0]].get("method") and prefix[-1] in by_at):
                    return
                entry=loan_assignment(prefix[0],mode["Reborrow"]["source"]["id"])
                if not entry:
                    return
                prev=entry[1]
                head=list(entry)
                for pt in prefix[1:]:
                    next_=loan_assignment(pt,ref(prev["raw"]["place"]))
                    if not next_ or not reaches(prev,next_[0]):
                        return
                    head.extend(next_)
                    prev=next_[1]
                arg=input_at(at,1,prev["raw"]["place"])
                if not arg or not reaches(prev,arg):
                    return
                path=head+[arg]+path
            prove(path,"call result reborrowed into exact receiving parameter")

        def selected_path(origin,read,info):
            # Require the switch to test this output and dispatch
            # exactly one variant to the stated arm. Every normal
            # predecessor of the payload read has to cross that edge.
            e=origin["raw"]
            edge=e.get("successor")
            if not edge or not reaches(origin,read):
                return
            bb=edge[0]
            test=blocks[bb]
            p=test.get("tested")
            if (not p or not scratch(p) or len(defs[p["local"]])!=1
                    or pred[bb,0]!=[tuple(e["at"])] or loc(test["end"])!=info["split"]):
                return
            discr=defs[p["local"]][0]
            d=discr["raw"]
            if (d["op"]!="Discriminant" or d["place"]!=p or d["input"]!=e["place"]
                    or d["at"][0]!=bb or not reaches(origin,discr)):
                return
            tags=dict(test.get("switch",[]))
            leg=[t for t in test["targets"] if loc(t)==info["leg"]]
            if len(leg)!=1:
                return
            start=leg[0][0]
            selected=[z for z in d.get("variants") or []
                      if tags.get(z["tag"],test.get("otherwise"))==start]
            if len(selected)!=1 or selected[0]["name"]!=info["variant"]:
                return
            want=read["raw"]["place"]
            path=want["projection"]
            if (want!=info["selected"] or want["local"]!=e["place"]["local"] or len(path)<2
                    or path[0]!={"downcast":selected[0]["index"]}
                    or not isinstance(path[1],dict) or not 0<=path[1].get("field",-1)<selected[0]["arity"]):
                return
            pair=info.get("pair")
            if pair:
                index,deref=pair
                if (index not in (0,1) or not info["iterator"] or read["raw"]["k"]!="Copy" or
                        path[2:]!=[{"field":index}]+(["deref"] if deref else [])):
                    return
            elif len(path)>2:
                return
            current=read["raw"]["at"][0]
            visited=set()
            while current!=start:
                if current in visited or not current or len(pred[current,0])!=1:
                    return
                visited.add(current)
                current=pred[current,0][0][0]
            if pred[start,0]==[tuple(test["end"])]:
                return discr

        def stored_input(r):
            f=r["fact"]
            route=r["route"]
            kind=f["kind"]
            if kind not in ("Store","StaticCopy","IndirectWrite","WriteThrough","ReferentWrite"):
                return
            endpoint=re.fullmatch(r"(?:Point\(At\((bb[0-9]+\[[0-9]+\])\)\)|Edge\((bb[0-9]+\[[0-9]+\]), (bb[0-9]+\[[0-9]+\])\))",r["witness"])
            if not endpoint:
                return
            end=endpoint[1] or endpoint[2]
            store=by_at.get(end)
            if not store or store["raw"]["op"]!="Use":
                return
            e=store["raw"]
            bb,j=e["at"]
            if endpoint[3] and endpoint[3]!=loc((bb,j+1)):
                return
            target=f.get("slot") if kind=="IndirectWrite" else (f.get("dest") or {}).get("id")
            if target!=e["place"]:
                return
            reads=[i for i in site[end] if i["raw"]["k"] in ("Move","Copy")
                and i["raw"]["op"]=="Use" and i["raw"]["ordinal"]==0]
            if len(reads)!=1:
                return
            read=reads[0]
            source=read["raw"]["place"]
            l=source["local"]
            if len(defs[l])!=1:
                return
            producer=defs[l][0]
            q=producer["raw"]
            first=loc(q["at"])
            if kind=="StaticCopy":
                if (vars_[l].get("static") and vars_[l].get("item")==f["item"]
                        and q["constant"] and not q["place"]["projection"]
                        and f["source"]==source and source["projection"]==["deref"]
                        and q["at"][0]==bb and q["at"][1]+1==j
                        and route==[first,end] and f["address"]==first and read["raw"]["k"]=="Copy"):
                    prove([producer,read,store],"copy through the named static address")
                    d=f.get("initialized")
                    static=bodies.get(d)
                    if (static and vars_[l].get("item_body")==d and static["kind"].startswith("Static")
                            and "mutability: Not" in static["kind"] and static["vars"][0]["immutable_ref"]
                            and len(static["blocks"])==1 and static["blocks"][0]["end"]==[0,1]):
                        target=[s for s in groups[d] if s["raw"]["at"]==[0,0] and s["raw"]["k"]=="Assignment"
                            and s["raw"]["op"]=="Use" and s["raw"]["constant"]
                            and s["raw"]["place"]==dict(local=0,projection=[])]
                        if len(target)==1:
                            stage(target[0],"initializer of the same immutable static preserved by this copy")
                return
            if q.get("operator") in ("AddWithOverflow","MulWithOverflow","SubWithOverflow"):
                op=q["at"][0]
                check=blocks[op]["end"]
                guard=blocks[op].get("overflow")
                # The check moves field 1. A whole-place reachability
                # test would fail. Establish adjacency and the unique
                # success edge, then insist that the read is of field 0.
                if (not scratch(q["place"]) or not guard or guard["op"]+"WithOverflow"!=q["operator"]
                        or guard["normal"]!=e["at"] or pred[bb,j]!=[tuple(check)]
                        or q["at"][1]+1!=check[1] or read["raw"]["k"]!="Move"
                        or not read["raw"]["copy_type"] or source["projection"]!=[{"field":0}]):
                    return
                flag=exact_read(loc(check),dict(local=l,projection=[{"field":1}]),"Move","ArithmeticCheck",0)
                # The hidden pair only supplies the checked value of
                # this write. Never discharge either source operand.
                if flag and (proof in store["stated"] or any(proof in x["stated"] and
                        x["raw"]["k"]=="ReferentWrite" and x["raw"]["place"]==target for x in site[end])):
                    prove([producer,flag,read,store],"checked arithmetic value of the stated write")
                return
            if not reaches(producer,read):
                return
            rec=f.get("stored")
            if (kind!="Store" or not rec or rec["read"]!=end or rec["input"]!=source
                    or rec["definitions"]!=[first] or rec["mode"]!=read["raw"]["k"]
                    or route!=[first,end] or r["delivery"]!=end or not isinstance(rec["source"],dict)):
                return
            info=rec["source"].get("Payload")
            if info and not info["question"] and info["call"]==first and receiver_call(producer,info["callee"]):
                if info["iterator"] and blocks[q["at"][0]].get("lang")!="IteratorNext":
                    return
                discr=selected_path(producer,read,info)
                if discr:
                    # Only the selected payload is transferred. A
                    # distinct call outcome still needs its own proof.
                    prove([discr,read,store],"selected result payload into binding")
            item=rec["source"].get("Produced")
            if (item and item["at"]==first and receiver_call(producer,item["callee"]) and
                    q["place"]==source and loc(q["successor"])==item["normal"]):
                prove([producer,read,store],"named result through staging to binding")

        def activation_union(r):
            f=r["fact"]
            both=r.get("both")
            if f["kind"]!="Activate" or not both or not both.get("second"):
                return
            pair=(f["loan"],both["second"])
            if pair[0]["source"]["id"]!=pair[1]["source"]["id"]:
                return
            split=next((i for i,b in enumerate(blocks) if loc(b["end"])==both["split"]
                        and b.get("switch") and len(b["targets"])==2),None)
            if split is None:
                return
            calls=[]
            steps=[]
            pending=[]
            legs=set()
            for loan,method in zip(pair,[both["first_method"],both["second_method"]]):
                n=loan["index"]
                issue=loan["issue"]
                reservation=[i for i in site[issue] if i["raw"]["k"]=="Reservation" and
                            i["raw"]["loan"]==n and i["raw"]["region"]==loan["region"]
                            and i["raw"]["place"]==loan["source"]["id"]]
                active=activated.get(n)
                store=by_at.get(issue)
                if not method or len(reservation)!=1 or not active or not store:
                    return
                b=reservation[0]["raw"]
                data=bodies[body]["loans"][n]
                use=active["raw"]
                dest=loc(use["at"])
                call=by_at.get(dest)
                arg=input_at(dest,1,b["store"])
                if (data["activate"]!=use["at"] or data["at"]!=b["at"] or data["store"]!=b["store"]
                        or data["place"]!=b["place"] or b["place"]!=use["place"]
                        or b["store"]!=method["receiver"] or b["store"]!=store["raw"]["place"]
                        or not arg or not reaches(store,arg) or not callee(call,method["method"])
                        or not point_edge(call)):
                    return
                bb=b["at"][0]
                if pred[bb,0]!=[tuple(blocks[split]["end"])] or [bb,0] not in blocks[split]["targets"]:
                    return
                legs.add(bb)
                calls.append(point_edge(call))
                steps.extend([arg,active])
                pending.append((reservation[0],store))
            if len(legs)==2 and r["witness"]=="Union(["+", ".join(calls)+"])":
                prove(steps,"activation on the two exact method edges")
                # Activation alone cannot establish a reservation.
                # Require the separate reservation statement for both
                # loan identities, both issue points and this switch.
                (x,a),(y,b)=pending
                if any(i["raw"]["op"]!="Ref" or i["raw"]["k"]!="Assignment" for i in (a,b)):
                    return
                issues=", ".join(f'Point(At({l["issue"]}))' for l in pair)
                for n in sorted(set(x["stated"]) & set(y["stated"])):
                    claim=audit["records"][n]
                    if (claim["fact"]["kind"]=="Reserve" and claim["fact"]["loan"]==pair[0]
                            and claim.get("both")==both and claim["witness"]=="Union(["+issues+"])"):
                        cover_rows([x,a,y,b,*steps],[n,proof],units,
                                   "reserved receiver stored and activated on both named arms")
                        break

        def unpacked_step(source, read):
            # Destructuring assignment creates HIR lhs variables even
            # though no Rust binding was declared. A prior move of
            # another tuple field does not invalidate the selected one.
            # Require the exact AssignDesugar marker or an actual tuple
            # constructor. Never infer disjointness through deref/index.
            if reaches(source,read):
                return True
            q=source["raw"]
            p=q["place"]
            l=p["local"]
            v=vars_[l]
            take=read["raw"]["place"]
            if (l!=take["local"] or p["projection"] or l==0 or len(defs[l])!=1 or
                    v["arg"] or v.get("guard_ref") or v.get("names") or v.get("static")):
                return False
            shape=q.get("aggregate") or {}
            def member(p):
                path=p["projection"]
                if len(path)==1 and isinstance(path[0],dict):
                    if shape.get("kind")=="array":
                        index=path[0].get("constant_index")
                        if (index and not index["from_end"] and index["min_length"]==shape["arity"]
                                and 0<=index["offset"]<shape["arity"]):
                            return index["offset"]
                        return
                    return path[0].get("field")
            part=member(take)
            separate=(scratch(p) and shape.get("kind") in ("struct","tuple","array") and
                      part is not None and part<shape["arity"])
            if not separate and not (v.get("lhs") and v["user"] and q["op"]=="Use"
                    and read["raw"]["k"] in ("Move","Copy") and take==p):
                return False
            target=tuple(read["raw"]["at"])
            first=tuple(q["at"])
            if target==first:
                return False
            pending=[target]
            seen=set()
            found=False
            while pending:
                pt=pending.pop()
                if pt in seen:
                    continue
                seen.add(pt)
                bb,j=pt
                incoming=[(bb,j-1)] if j else pred[pt]
                if pt==(0,0) or not incoming:
                    return False
                for before in incoming:
                    if before==first:
                        found=True
                        continue
                    for x in site[loc(before)]:
                        e=x["raw"]
                        if e["place"]["local"]!=l or e["k"] in ("Copy","LoanEnd","ReferenceLastUse"):
                            continue
                        sibling=member(e["place"])
                        if not (separate and e["k"]=="Move" and sibling is not None
                                and sibling!=part and sibling<shape["arity"]):
                            return False
                    pending.append(before)
            return found

        def callable_identity(call,shown,required):
            # The display can use the local's source name while the
            # called MIR item is FnOnce::call_once. Require the same
            # language item, receiver slot and reaching binding.
            if receiver_call(call,shown):
                return True
            q=call["raw"]
            if q.get("callable")!="FnOnce" or q["arity"]!=2:
                return False
            read=[r for r in site[loc(q["at"])] if r["raw"]["k"]=="Move"
                  and r["raw"]["op"]=="Call" and r["raw"]["ordinal"]==1]
            if len(read)!=1:return False
            p=read[0]["raw"]["place"]
            if not scratch(p) or len(defs[p["local"]])!=1:return False
            first,=defs[p["local"]]
            e=first["raw"]
            if e["op"]!="Use" or e["place"]!=p or not reaches(first,read[0]):return False
            sources=[
                         r for r in site[loc(e["at"])] if r["raw"]["k"]=="Move"
                         and r["raw"]["op"]=="Use" and r["raw"]["ordinal"]==0 and r["stated"]]
            if len(sources)!=1:return False
            src=sources[0]["raw"]["place"]
            required.append(sources[0]["stated"][0])
            return any(n["name"]==shown and n["place"]==src for n in vars_[src["local"]].get("names",()))

        def packed_reborrow(r):
            f=r["fact"]
            if f["kind"]!="Result" or f["via"]!="Reborrow":return
            dest=f["dest"]
            parts=dest.get("components")
            route=r["route"]
            if (not parts or len(route)!=len(parts)+2 or r["delivery"]!=route[-1]):
                return
            call=by_at.get(route[0])
            required=[proof]
            if (not call or point_edge(call)!=r["witness"] or proof not in call["stated"]
                    or not callable_identity(call,f["callee"],required)):
                return
            p=call["raw"]["place"]
            if not scratch(p) or not vars_[p["local"]]["ref"]:return
            pair=loan_assignment(route[1],dict(local=p["local"],projection=["deref"]))
            if not pair or pair[0]["raw"]["k"]!="Borrow" or not reaches(call,pair[0]):return
            kind=pair[0]["raw"]["kind"]
            if not (kind=="Shared" and dest["ty"]=="SharedRef" or
                    kind.startswith("Mut ") and dest["ty"]=="MutRef"):
                return
            steps=[call,*pair]
            packs=[]
            prev=pair[1]
            prefix=[]
            for pt,part in zip(route[2:],reversed(parts)):
                pack=by_at.get(pt)
                if not pack or pack["raw"]["op"]!="Aggregate":return
                q=pack["raw"]
                slot=component(q,part)
                if not slot:return
                field,place=slot
                prefix=place["projection"][len(q["place"]["projection"]):]+prefix
                take=exact_read(pt,prev["raw"]["place"],"Move","Aggregate",field)
                if not take or not reaches(prev,take):return
                packs.append((pack,field,take))
                steps.extend([pack,take])
                prev=pack
            root=q["place"]
            if dest["id"]!=dict(local=root["local"],projection=root["projection"]+prefix):return
            cover_rows([call,*pair,packs[0][2]],required,units,
                       "returned reborrow in the exact aggregate component")
            child=None
            for j,(pack,n,_) in enumerate(packs):
                read=packs[j+1][2] if j+1<len(packs) else pack
                key=(pack["index"],read["index"])
                products[key][n].append((child,proof,steps,*required[1:]))
                child=key

        def returned_borrow(r):
            # ReturnBorrow identifies the actual last &*tmp and the
            # complete chain of reference-producing assignments in
            # reverse. Rebuild it before linking the unnamed issues.
            f=r["fact"]
            route=r["route"]
            if f["kind"]!="Handoff" or len(route)<2 or r["delivery"]!=route[-1]:
                return
            d=f["delivery"]
            ret=d["parcel"].get("ReturnBorrow") if isinstance(d["parcel"],dict) else None
            dest=d["destination"].get("Binding") if isinstance(d["destination"],dict) else None
            borrow=d["origin"].get("Borrow") if isinstance(d["origin"],dict) else None
            slot=dict(local=0,projection=[])
            end=route[-1]
            if (not ret or ret["producer"] or list(reversed(ret["via"]))!=route[:-1]
                    or d["read"]!=end or not dest or dest["root"]!=slot
                    or dest["dest"]["id"]!=slot or not borrow or borrow["producer"]
                    or borrow["issue"]!=end or r["witness"]!=f"Point(At({end}))"):
                return
            source=borrow["source"]["id"]
            path=[]
            for i,at in enumerate(route):
                pair=loan_assignment(at,source)
                if (not pair or pair[0]["raw"]["k"]!="Borrow" or
                        i and not reaches(path[-1],pair[0])):
                    return
                if i==0 and not pair[0]["stated"]:
                    return
                if at==end:
                    kind=pair[0]["raw"]["kind"]
                    if (source!=d["input"] or pair[1]["raw"]["place"]!=slot or not
                            (kind==borrow["kind"]=="Shared" and dest["dest"]["ty"]=="SharedRef" or
                             kind.startswith("Mut ") and borrow["kind"]=="Mutable" and dest["dest"]["ty"]=="MutRef")):
                        return
                p=pair[1]["raw"]["place"]
                if p["projection"] or not vars_[p["local"]]["ref"]:
                    return
                path.extend(pair)
                source=dict(local=p["local"],projection=["deref"])
            cover_rows(path,[proof,path[0]["stated"][0]],units,
                       "stated borrow returned through the exact reborrow chain")

        def handoff_steps(r):
            # Carry one value forward. Its address inside a product
            # grows at a constructor and shrinks at a projection.
            # Only a matching component is transferred. Sibling
            # operands never inherit the credit for this chain.
            f=r["fact"]
            route=r["route"]
            if f["kind"]!="Handoff" or len(route)<2 or r["delivery"]!=route[-1]:
                return
            d=f["delivery"]
            if (d["extracted"] or d["selector"] is not None or d["parcel"]
                    or d["or_pattern"] or d["selection"] or d["reborrow"]
                    or r["witness"]!=f"Point(At({d['read'] if d['source_side'] else route[-1]}))"):
                return
            if d["read"] not in route or list(reversed(d["definitions"]))!=route[:route.index(d["read"])]:
                return
            origin=d["origin"]
            if not isinstance(origin,dict):
                return
            binding=origin.get("Binding")
            borrow=origin.get("Borrow")
            result=origin.get("Call")
            target=d["destination"]
            branch=target.get("Binding")
            formal=target.get("Argument")
            if d["binding_read"]:
                # ForLet is a check of the finished binding, distinct
                # from an operand constructing a component on an arm.
                if (not branch or not d["same_arm"] or
                        bodies[body]["sites"].get(d["binding_read"],{}).get("bound")!=branch["root"]):
                    return
                writer=by_at.get(route[-1])
                if not writer:
                    return
                pt=writer["raw"]["at"]
                seen=set()
                while loc(pt)!=d["binding_read"]:
                    if loc(pt) in seen:
                        return
                    seen.add(loc(pt))
                    bb,j=pt
                    targets=([ [bb,j+1] ] if blocks[bb]["end"]!=pt else
                             [x for x in blocks[bb]["targets"] if not blocks[x[0]]["cleanup"]])
                    if len(targets)!=1:
                        return
                    pt=targets[0]
                    if any(x["raw"]["place"]["local"]==branch["root"]["local"] for x in site[loc(pt)]):
                        return
            source=by_at.get(route[0])
            if not source:
                return
            start=source["raw"]
            via=[]
            path=[]
            if binding and start["op"]=="Use":
                read=exact_read(route[0],binding["place"]["id"],binding["mode"],"Use",0)
                if not read:
                    return
                path.extend([read,source])
            elif borrow and not borrow.get("producer") and borrow["issue"] in route:
                pair=loan_assignment(route[0],borrow["source"]["id"])
                if not pair or start["place"]!=pair[0]["raw"]["store"]:
                    return
                path.extend(pair)
            elif (result and receiver_call(source,result["callee"]) and result["producer"]==route[0]
                    and result["slot"]==start["place"] and result["normal"]==loc(start["successor"])):
                path.append(source)
            else:
                return
            projected=[]
            construction=[]
            pure=True
            seen_borrow=False
            for pt in route:
                writer=by_at.get(pt)
                if not writer:
                    return
                output=writer["raw"]
                final=pt==route[-1]
                if pt!=route[0]:
                    prev=source["raw"]["place"]
                    if output["op"]=="Ref" and borrow and not projected and not seen_borrow:
                        pair=loan_assignment(pt,dict(local=prev["local"],projection=["deref"]))
                        if not pair or not reaches(source,pair[0]):
                            return
                        path.extend(pair)
                    else:
                        if borrow and not seen_borrow:
                            return
                        if output["op"] not in ("Aggregate","Use","Call"):
                            return
                        if output["op"]=="Call" and not (final and formal):
                            return
                        candidates=[i for i in site[pt] if i["raw"]["k"] in ("Move","Copy") and
                                    i["raw"]["op"]==output["op"] and i["raw"]["place"]["local"]==prev["local"]]
                        if len(candidates)!=1 or not unpacked_step(source,candidates[0]):
                            return
                        move=candidates[0]
                        q=move["raw"]
                        if pt==d["read"]:
                            if (q["place"]!=d["input"] or d["operand"] is not None and q["ordinal"]!=d["operand"]
                                    or d["mode"] not in ("ByValue",q["k"])):
                                return
                        read=q["place"]["projection"]
                        if read!=projected[:len(read)]:
                            return
                        projected=projected[len(read):]
                        if read:
                            # A projection must consume a whole component.
                            while read and via and read[:len(via[0][0])]==via[0][0]:
                                read=read[len(via.pop(0)[0]):]
                            if read:
                                return
                        inner=bool(via)
                        if read:
                            pure=False
                        if output["op"]=="Aggregate":
                            shape=output.get("aggregate")
                            n=q["ordinal"]
                            if not shape or shape["kind"] not in ("tuple","enum","struct","array") or n>=shape["arity"]:
                                return
                            part=[{"field":n}]
                            if shape["kind"]=="enum":
                                part.insert(0,{"downcast":shape["variant"]})
                            elif shape["kind"]=="array":
                                part=[dict(constant_index=dict(offset=n,from_end=False,min_length=shape["arity"]))]
                            construction.append((writer,move,n))
                            via.insert(0,(part,output,n))
                            projected=part+projected
                            # Only a singleton product is completely
                            # explained by this individual delivery.
                            if shape["arity"]==1 and all(agg["aggregate"]["arity"]==1 for _,agg,_ in via):
                                path.append(writer)
                        elif output["op"]=="Use":
                            if inner:
                                pure=False
                            if q["ordinal"]!=0:
                                return
                            if not projected:
                                path.append(writer)
                        else:
                            name=formal["callee"]
                            if (q["ordinal"]!=formal["slot"]+1 or not output["successor"] or
                                    not (receiver_call(writer,name) or name=="the ? operator" and
                                        blocks[output["at"][0]].get("lang")=="TryBranch")):
                                return
                        if not inner or all(shape["aggregate"]["arity"]==1 for _,shape,_ in
                                (via[1:] if output["op"]=="Aggregate" else via)):
                            path.append(move)
                if borrow and pt==borrow["issue"]:
                    if output["op"]!="Ref" or not path or path[-2]["raw"]["k"]!="Borrow":
                        return
                    actual=path[-2]["raw"]["kind"]
                    if not (actual==borrow["kind"]=="Shared" or
                            borrow["kind"]=="Mutable" and actual.startswith("Mut ")):
                        return
                    seen_borrow=True
                source=writer
            if len(via)!=len(d["components"]):
                return
            for (_,out,index),piece in zip(via,d["components"]):
                entry=component(out,piece)
                if not entry or entry[0]!=index:
                    return
            if branch:
                root=source["raw"]["place"]
                if (root!=branch["root"] or branch["dest"]["id"]!=dict(local=root["local"],
                        projection=root["projection"]+projected)):
                    return
            elif not formal or source["raw"]["op"]!="Call":
                return
            prove(path,"exact delivery through component construction and selection")
            # A move of the complete inner product needs every leaf.
            # Prove each nested pack for exactly this same consumer.
            if pure and construction:
                child=None
                for j,(pack,take,n) in enumerate(construction):
                    consume=construction[j+1][1] if j+1<len(construction) else (move if formal else pack)
                    key=(pack["index"],consume["index"])
                    products[key][n].append((child,proof,[*path,take,pack,consume]))
                    child=key

        def direct_recipients(r):
            f=r["fact"]
            kind=f["kind"]
            if len(r["route"])!=2 or kind not in ("Borrow","Move","Copy"):
                return
            head,last=r["route"]
            if r["witness"]!=f"Point(At({head}))" or r["delivery"]!=last:
                return
            start=by_at.get(head)
            finish=by_at.get(last)
            if not start or not finish:
                return
            e=start["raw"]
            value=e["place"]
            output=finish["raw"]
            dest=f.get("to") or {}
            if not isinstance(dest,dict):
                return
            if kind=="Borrow":
                loan=f["loan"]
                pair=loan_assignment(head,loan["source"]["id"])
                if not pair or loan["issue"]!=head:
                    return
                q=pair[0]["raw"]
                if q["k"]!="Borrow" or q["loan"]!=loan["index"] or q["region"]!=loan["region"]:
                    return
                use=f.get("usage")
                if isinstance(use,dict) and "Loop" in use:
                    step=use["Loop"]
                    if (step["into"]!=last or step["passed"]!=value or output["op"]!="Call" or
                            blocks[output["at"][0]].get("lang")!="IntoIterator"):
                        return
                    transfer=input_at(last,1,value)
                    path=[*pair,transfer]
                elif ("Place" in dest and dest["Place"]["id"]==output["place"]
                        and output["op"]=="Use"):
                    transfer=exact_read(last,value,"Move","Use",0)
                    path=[*pair,transfer,finish]
                else:
                    return
                if transfer and reaches(start,transfer):
                    prove(path,"borrow assigned to its stated loop or binding")
                return
            if output["op"]!="Call":
                return
            if "Invocation" in dest:
                inv=dest["Invocation"]
                if (inv["at"]!=last or e["op"]!="Use" or
                        output.get("callable")!="FnOnce" or output["arity"]!=2):
                    return
                closure=vars_[value["local"]].get("closure")
                if inv["kind"]=="Closure":
                    if closure is None:
                        return
                elif (inv["kind"]!="FnOnce" or closure is not None or
                      kind!="Move" or f["operand"]!=0 or not scratch(value)):
                    return
                read=exact_read(head,f["source"]["id"],kind,"Use",0)
                transfer=input_at(last,1,value)
            elif "CapturedArgument" in dest:
                shape=e.get("aggregate") or {}
                arg=dest["CapturedArgument"]
                if (shape.get("kind")!="closure" or shape["arity"]!=1 or arg["field"]!=0
                        or arg["at"]!=last or not receiver_call(finish,arg["callee"])
                        or vars_[value["local"]].get("closure")!=shape["owner"]):
                    return
                read=exact_read(head,f["source"]["id"],kind,"Aggregate",0)
                transfer=input_at(last,arg["argument"],value)
            else:
                return
            if (read and read["raw"]["ordinal"]==f["operand"] and transfer
                    and transfer["raw"]["k"]=="Move" and reaches(start,transfer)):
                prove([read,start,transfer],"FnOnce receiver or sole captured argument")

        def indexed_store(r):
            f=r["fact"]
            if f["kind"]!="IndirectWrite" or not isinstance(f["via"],dict):
                return
            replaced=f["via"].get("ReplacedElement")
            if not replaced and not ("Indexed" in f["via"] and f["via"]["Indexed"] is None):
                return
            if len(r["route"])!=3+bool(replaced):
                return
            issue,call,*prior,end=r["route"]
            pair=loan_assignment(issue,f["anchor"]["id"])
            source=by_at.get(call)
            store=by_at.get(end)
            if (not pair or not pair[0]["raw"]["kind"].startswith("Mut ") or
                    not source or not store or store["raw"]["place"]!=f["slot"]
                    or r["witness"]!=f"Point(At({end}))"):
                return
            c=source["raw"]
            p=c["place"]
            key=p["local"]
            use=input_at(call,1,pair[1]["raw"]["place"])
            if (c["k"]!="CallResult" or c["arity"]!=2 or not scratch(p) or
                    c.get("callee") not in ("std::ops::IndexMut::index_mut","core::ops::index::IndexMut::index_mut")
                    or not use or not reaches(pair[1],use) or not c["successor"]
                    or f["slot"]!=dict(local=key,projection=["deref"])
                    or [x for x in defs[key] if not x["raw"]["place"]["projection"]]!=[source]):
                return
            branch=c["successor"][0]
            if pred[branch,0]!=[tuple(c["at"])]:
                return
            path=[use,source]
            if replaced:
                at=prior[0]
                if at!=replaced["drop"] or loc(blocks[branch]["end"])!=at:
                    return
                static=[x for x in site[at] if x["raw"]["k"]=="DropSite"
                        and x["raw"]["place"]==f["slot"] and x["raw"].get("replace")
                        and x["raw"]["glue"] and x["raw"]["normal"]==store["raw"]["at"]]
                runtime=[x for x in site[at] if x["raw"]["k"]=="RuntimeDrop"
                         and x["raw"]["glue"] and x["raw"]["place"]==f["slot"]
                         and x["raw"]["runtime"][0]==replaced["block"]]
                if len(static)!=1 or len(runtime)!=1 or pred[tuple(store["raw"]["at"])]!=[tuple(blocks[branch]["end"])]:
                    return
                path.extend([*static,*runtime])
                limit=blocks[branch]["end"][1]
            else:
                if store["raw"]["at"][0]!=branch:
                    return
                limit=store["raw"]["at"][1]
            if any(i["raw"]["place"]["local"]==key for j in range(limit) for i in site[loc([branch,j])]):
                return
            writes=[i for i in site[end] if i["raw"]["k"]=="ReferentWrite" and i["raw"]["place"]==f["slot"]]
            if len(writes)==1:
                prove([*path,store,*writes],"assignment through IndexMut including any proved old-value drop")

        def test_slot(r):
            f=r["fact"]
            if f["kind"]!="Copy" or f["to"]!="Unspecified" or f["operand"]!=0:
                return
            m=re.fullmatch(r"Point\(At\((bb[0-9]+\[[0-9]+\])\)\)",r["witness"])
            if not m:
                return
            first=m[1]
            writer=by_at.get(first)
            source=exact_read(first,f["source"]["id"],"Copy","Use",0)
            if not source or not writer or not source["raw"]["copy_type"]:
                return
            q=writer["raw"]
            p=q["place"]
            bb,j=q["at"]
            block=blocks[bb]
            if (q["op"]=="Use" and block.get("lang")=="IntoIterator" and
                    block["end"]==[bb,j+1] and "Desugaring(ForLoop)" in
                    bodies[body]["sites"][loc(block["end"])].get("lowering",())):
                receive=input_at(loc(block["end"]),1,p)
                if receive and receive["raw"]["copy_type"] and reaches(writer,receive):
                    prove([source,writer,receive],"stated Copy supplies the implicit loop receiver")
            if q["op"]=="Use" and scratch(p) and block["end"][1]>j+1:
                next_pt=loc((bb,j+1))
                lowered=by_at.get(next_pt)
                if lowered and lowered.get("detail")=="range literal lowering to an index or loop operand":
                    bound=[i for i in site[next_pt] if i["raw"]["k"]=="Move" and i["raw"]["op"]=="Aggregate"
                           and i["raw"]["place"]==p and i["raw"]["copy_type"]]
                    if len(bound)==1 and reaches(writer,bound[0]):
                        prove([source,writer,bound[0]],"copied bound of a compiler-generated subscript or loop range")
            if (q["op"]!="Use" or not scratch(p) or not block.get("switch")
                    or block["end"]!=[bb,j+1] or block.get("tested")!=p):
                return
            test=exact_read(loc(block["end"]),p,"Move","SwitchInt",0)
            # SwitchInt has no user-visible destination. This is the
            # complete staging of the copied operand for a branch.
            if test and test["raw"]["copy_type"] and reaches(writer,test):
                prove([source,writer,test],"immediate switch on the stated copy")

        def assertion_value(r):
            f=r["fact"]
            if (f["kind"]!="Drop" or f["decision"]!="Alongside" or not f["temporary"]
                    or f["flag"] or f.get("assertion") not in ("assert_eq","assert_ne")
                    or f["index"] not in (1,2)):
                return
            at=f["operation"]
            tuple_=by_at.get(at)
            temp=f["place"]["id"]
            if (not tuple_ or tuple_["raw"].get("aggregate")!={"kind":"tuple","arity":2,"constants":[]}
                    or not scratch(temp) or len(defs[temp["local"]])!=1):
                return
            producer=defs[temp["local"]][0]
            if not qualified_call(producer,"vec!"):
                return
            syntactic=bodies[body]["sites"]
            outer=syntactic[at]
            expr=syntactic[loc(producer["raw"]["at"])]["callsite"]
            if not (outer["callsite"][0]<expr[0]<expr[1]<outer["callsite"][1] and
                    any(name==f["assertion"] for _,name in outer["macros"])):
                return
            mirror=macro_chain(outer)
            steps=[producer]
            for side in (1,2):
                base=temp if side==f["index"] else f["other"]["id"]
                parts=[i for i in site[at] if i["raw"]["k"]=="Move" and i["raw"]["ordinal"]==side-1
                        and i["raw"]["op"]=="Aggregate" and scratch(i["raw"]["place"])]
                if len(parts)!=1:
                    return
                origins=defs[parts[0]["raw"]["place"]["local"]]
                if len(origins)!=1 or not reaches(origins[0],parts[0]):
                    return
                issue=loc(origins[0]["raw"]["at"])
                pair=loan_assignment(issue,base)
                if (not pair or pair[0]["raw"]["kind"]!="Shared" or
                        not mirror.intersection(macro_chain(syntactic[issue]))):
                    return
                if side==f["index"]:
                    if not reaches(producer,pair[0]):
                        return
                    steps.extend([*pair,parts[0]])
            # The assertion loan is internal. Its argument's drop is
            # independently due, on the actual normal completion.
            for i in group:
                e=i["raw"]
                if (e["k"]=="RuntimeDrop" and e["runtime"][0]==f["block"] and e["glue"]
                        and e["place"]==temp and proof in i["stated"] and
                        r["witness"]==f'Point(At({loc(e["at"])}))' and reaches(producer,i)):
                    prove([*steps,i],"anonymous macro result used as the stated assertion operand and dropped")

        def collection_staging(r):
            f=r["fact"]
            param=(f["site"].get("SliceInput") if isinstance(f.get("site"),dict) else None)
            if f["kind"]=="Activate" and (f["site"]=="Slice" or param) and len(r["route"])==2:
                start,end=r["route"]
                loan=f["loan"]
                reserve=loan_assignment(start,loan["source"]["id"])
                active=activated.get(loan["index"])
                slot=by_at.get(end)
                if not reserve or not active or not slot or not slot["raw"].get("unsize_slice"):
                    return
                q=reserve[0]["raw"]
                p=reserve[1]["raw"]["place"]
                take=exact_read(end,p,"Move","Cast",0)
                if (q["k"]=="Reservation" and q["loan"]==loan["index"] and q["region"]==loan["region"]
                        and loan["issue"]==start and slot["raw"]["at"]==active["raw"]["at"]
                        and active["raw"]["place"]==q["place"] and r["delivery"]==end
                        and r["witness"]==f"Point(At({end}))" and take and reaches(reserve[1],take)):
                    prove([active,take,slot],"array borrow activated for its stated slice conversion")
                    arg=supplied_temp(slot,param)
                    if arg:
                        prove([active,take,slot,arg],"converted slice reference passed to the named call")
                return
            if f["kind"]!="Store" or len(r["route"])!=4 or not isinstance(f["origin"],dict):
                return
            element=f["origin"].get("Element")
            if not element or not element["literal"] or not element["vector"] or element["operand"]!=0:
                return
            first,pack,via,end=r["route"]
            made=by_at.get(first)
            array=by_at.get(pack)
            cast=by_at.get(via)
            done=by_at.get(end)
            pieces=f["dest"].get("components",[])
            if (not made or not array or not cast or not qualified_call(done,"vec!") or
                    element["read"]!=first or element["aggregate"]!=made["raw"]["place"] or
                    r["witness"]!=f"Point(AfterNormal({end}))" or r["delivery"]!=end or
                    f["dest"]["id"]!=done["raw"]["place"] or len(pieces)!=2 or "Array" not in pieces[0]):
                return
            form=made["raw"].get("aggregate") or {}
            field=component(made["raw"],pieces[1])
            if (form.get("kind")!="struct" or form["arity"]!=1 or form.get("constants")!=[0]
                    or not field or field[0]!=0):
                return
            arr=pieces[0]["Array"]
            elem=exact_read(pack,element["aggregate"],"Move","Aggregate",arr["index"])
            box=array["raw"]["place"]
            target=cast["raw"]["place"]
            if (array["raw"].get("aggregate")!={"kind":"array","arity":arr["length"],"constants":[]} or
                    not 0<=arr["index"]<arr["length"] or not elem or not reaches(made,elem)
                    or box["projection"]!=["deref",{"field":1},{"field":0},{"field":0}]
                    or cast["raw"]["op"]!="Use"):
                return
            block=loc(done["raw"]["at"])
            data=bodies[body]["sites"]
            common=macro_chain(data[block]) & macro_chain(data[pack]) & macro_chain(data[via])
            allocation=[i for i in defs[box["local"]] if callee(i,"new_uninit")]
            if len(allocation)!=1 or len(defs[box["local"]])!=2 or not common.intersection(
                    macro_chain(data[loc(allocation[0]["raw"]["at"])])):
                return
            root=dict(local=box["local"],projection=[])
            take=exact_read(via,root,"Move","Use",0)
            passed=input_at(end,1,target)
            if not take or not passed or not reaches(cast,passed) or not scratch(root):
                return
            b,j=array["raw"]["at"]
            z,k=cast["raw"]["at"]
            if (b!=z or j>=k or allocation[0]["raw"]["successor"]!=[b,0] or
                    pred[b,0]!=[tuple(allocation[0]["raw"]["at"])] or
                    vars_[target["local"]]["ty"]!=vars_[box["local"]]["ty"]):
                return
            if any(t["raw"]["place"]["local"]==box["local"] and t is not array
                    for m in range(k) for t in site[loc((b,m))]):
                return
            # No sibling element, argument or destructor inherits
            # this field's proof. The allocation path identifies it.
            prove([made,elem],"single-field literal at exact vector index")

        def mutable_argument(r):
            f=r["fact"]
            frag=r["phrase"]
            if f["kind"]!="Borrow" or not isinstance(frag,dict) or "Input" not in frag:
                return
            pair=units[proof]
            if not pair or len(pair)!=2 or pair[0]!=proof:
                return
            end=audit["records"][pair[1]]
            loan=f["loan"]
            info=frag["Input"]
            start=loan["issue"]
            reserve=info["reserve"]
            at=info["activation"]
            call=by_at.get(at)
            if (not callee(call,info["callee"]) or call["raw"]["arity"]!=1 or
                    r["witness"]!=f"Point(At({start}))" or point_edge(call)!=end["witness"] or
                    loc(call["raw"]["successor"])!=info["after"] or end["fact"]["kind"]!="End" or
                    end["fact"]["loan"]!=loan or end["fact"]["returning"]!={"Named":info["callee"]} or
                    r["arm"]!=end["arm"] or r["cue"]!=end["cue"]):
                return
            first=loan_assignment(start,loan["source"]["id"])
            if (not first or first[0]["raw"]["k"]!="Borrow" or first[0]["raw"]["loan"]!=loan["index"]
                    or first[0]["raw"]["region"]!=loan["region"] or
                    first[0]["raw"]["kind"]!="Mut { kind: Default }"):
                return
            second=loan_assignment(reserve,dict(local=first[1]["raw"]["place"]["local"],projection=["deref"]))
            n=info["loan"]
            activation=activated.get(n)
            arg=exact_read(at,info["passed"],"Move","Call",1)
            if (not second or second[0]["raw"]["k"]!="Reservation" or second[0]["raw"]["loan"]!=n
                    or not activation or loc(activation["raw"]["at"])!=at or not arg or
                    second[1]["raw"]["place"]!=info["passed"] or not reaches(first[1],second[0])
                    or not reaches(second[1],arg)):
                return
            ends={i["raw"]["loan"]:i for i in site[at] if i["raw"]["k"]=="LoanEnd" and
                  i["raw"]["successor"]==call["raw"]["successor"]}
            if loan["index"] in ends and n in ends and pair[1] in ends[loan["index"]]["stated"]:
                # Only the passed argument is a new credit here.
                # Both loan intervals have to match independently.
                prove([*first,*second,activation,arg,ends[loan["index"]]],"mutable input reborrow through normal return")

        def reference_pass(r):
            f=r["fact"]
            if f["kind"]=="Result" and isinstance(f.get("via"),dict) and "Deref" in f["via"]:
                via=f["via"]["Deref"]
                if not via.get("receiver") or not via.get("borrow") or len(r["route"])<2:
                    return
                *inputs,end=r["route"]
                source=via["receiver"]["id"]
                # A receiver can pass through several implicit reborrows
                # before the trait call. Resolve the places through each
                # actual dereference, preserving all projection suffixes.
                prefix=[]
                current=None
                pair=None
                for pt in inputs:
                    step=loan_assignment(pt)
                    if not step or not scratch(step[1]["raw"]["place"]):
                        return
                    base=step[0]["raw"]["place"]
                    if pair:
                        previous=pair[1]["raw"]["place"]
                        if (base["local"]!=previous["local"] or base["projection"][:1]!=["deref"]
                                or not reaches(pair[1],step[0])):
                            return
                        current=dict(local=current["local"],
                                     projection=current["projection"]+base["projection"][1:])
                    else:
                        current=base
                    prefix.extend(step)
                    pair=step
                call=by_at.get(end)
                if (current!=source or inputs[-1]!=via["borrow"] or not call or point_edge(call)!=r["witness"]
                        or call["raw"]["place"]!=f["dest"]["id"] or r["delivery"]!=end):
                    return
                name=f["callee"]
                expected={"deref":"Deref","deref_mut":"DerefMut"}.get(name)
                path=call["raw"]["callee"]
                if (not expected or path not in (f"std::ops::{expected}::{name}",f"core::ops::{expected}::{name}")
                        or (name=="deref")!=(pair[0]["raw"]["kind"]=="Shared")):
                    return
                take=exact_read(end,pair[1]["raw"]["place"],"Move","Call",1)
                if take and reaches(pair[1],take):
                    prove([*prefix,take,call],"receiver and implicit loan of this exact dereference call")
                    origin=via.get("produced")
                    if origin:
                        prev=by_at.get(origin["producer"])
                        if (receiver_call(prev,origin["callee"]) and prev["raw"]["place"]==source
                                and reaches(prev,prefix[0])):
                            prove([prev,*prefix,take,call],"returned value explicitly named as dereference receiver")
            if f["kind"]!="Activate" or f["site"]!="Call" or f["method"]:
                return
            loan=f["loan"]
            pair=loan_assignment(loan["issue"],loan["source"]["id"])
            active=activated.get(loan["index"])
            if (not pair or not active or proof not in active["stated"] or pair[0]["raw"]["k"]!="Reservation"
                    or pair[0]["raw"]["loan"]!=loan["index"] or pair[0]["raw"]["region"]!=loan["region"]):
                return
            at=loc(active["raw"]["at"])
            call=by_at.get(at)
            if (not call or not call["raw"]["callee"] or r["witness"]!=point_edge(call)
                    or active["raw"]["place"]!=loan["source"]["id"]):
                return
            take=[i for i in site[at] if i["raw"]["k"]=="Move" and i["raw"]["op"]=="Call"
                  and i["raw"]["ordinal"]>0 and i["raw"]["place"]==pair[1]["raw"]["place"]]
            if len(take)==1 and reaches(pair[1],take[0]):
                prove([active,take[0]],"activation at the call consuming the reservation")


        def vector_input(r):
            route=r["route"]
            f=r["fact"]
            if (len(route)<4 or r["delivery"]!=route[-1] or f["kind"] not in ("Store","Handoff")
                    or r["witness"]!=f"Point(AfterNormal({route[-1]}))"):
                return
            *prior,build,hand,finish=route
            pack=by_at.get(build)
            slot=by_at.get(hand)
            call=by_at.get(finish)
            if not pack or not slot or not qualified_call(call,"vec!"):
                return
            a=pack["raw"]
            shape=a.get("aggregate") or {}
            root=dict(local=a["place"]["local"],projection=[])
            if (shape.get("kind")!="array" or a["place"]["projection"]!=["deref",{"field":1},{"field":0},{"field":0}]
                    or not scratch(root) or not scratch(slot["raw"]["place"])
                    or slot["raw"]["op"]!="Use" or not call["raw"]["successor"]):
                return
            through=exact_read(hand,root,"Move","Use",0)
            arg=input_at(finish,1,slot["raw"]["place"])
            defs_here=defs[root["local"]]
            if (not through or not arg or not reaches(slot,arg) or len(defs_here)!=2 or
                    not any(x["raw"]["k"]=="CallResult" and x["raw"]["place"]==root for x in defs_here)):
                return
            # Normal completion of every constituent definition must
            # dominate the consuming helper. In particular a sibling
            # expression can branch to a different array or drop path.
            pending=[tuple(through["raw"]["at"])]
            done=set()
            seen=False
            while pending:
                pt=pending.pop()
                if pt in done:continue
                done.add(pt)
                bb,n=pt
                parents=[(bb,n-1)] if n else pred[pt]
                if not parents or pt==(0,0):return
                for before in parents:
                    if before==tuple(a["at"]):
                        seen=True
                        continue
                    if any(x["raw"]["place"]["local"]==root["local"] and x["raw"]["k"]
                            in ("Move","DropSite","Assignment","CallResult","ScopeEnd") for x in site[loc(before)]):
                        return
                    pending.append(before)
            if not seen:return
            if f["kind"]=="Store":
                dest=f["dest"]
                element=(f.get("origin") or {})
                if not isinstance(element,dict) or not element.get("Element",{}).get("vector"):return
                saved=f.get("stored")
                if not saved or not isinstance(saved["source"],dict) or "Produced" not in saved["source"]:return
                src=saved["source"]["Produced"]
                first=by_at.get(src["at"])
                if (not receiver_call(first,src["callee"]) or not first["raw"]["successor"]
                        or loc(first["raw"]["successor"])!=src["normal"] or first["raw"]["place"]!=saved["input"]
                        or saved["mode"]!="Move" or saved["definitions"]!=[prior[0]] or prior[0]!=src["at"]):
                    return
                path=[first]
            else:
                d=f["delivery"]
                target=d["destination"].get("Binding")
                parcel=(d["parcel"] or {}).get("Vector")
                if (not target or not parcel or parcel["outer"] or parcel["pack"] or d["source_side"]
                        or d["selector"] or d["selection"] or d["reborrow"] or d["extracted"]
                        or d["components"]!=target["dest"].get("components") or target["root"]!=call["raw"]["place"]
                        or parcel["normal"]!=loc(call["raw"]["successor"]) or parcel["list"]!=dict(
                            build=build,array=a["place"],arity=shape["arity"],boxed=slot["raw"]["place"],**{"pass":hand})):
                    return
                dest=target["dest"]
                saved=d
                if (not isinstance(d["origin"],dict) or d["definitions"]!=[prior[0]]
                        or d["selector"] is not None or d["or_pattern"]):
                    return
                first=by_at.get(prior[0])
                if not first or first["raw"]["place"]!=d["input"]:
                    return
                binding=d["origin"].get("Binding")
                result=d["origin"].get("Call")
                borrow=d["origin"].get("Borrow")
                if binding:
                    op=exact_read(prior[0],binding["place"]["id"],binding["mode"],"Use",0)
                    if not op or first["raw"]["op"]!="Use":
                        return
                    path=[op,first]
                elif result:
                    if (not receiver_call(first,result["callee"]) or result["producer"]!=prior[0]
                            or result["slot"]!=d["input"] or not first["raw"]["successor"]
                            or loc(first["raw"]["successor"])!=result["normal"]):
                        return
                    path=[first]
                elif borrow and not borrow["producer"] and borrow["issue"]==prior[0]:
                    pair=loan_assignment(prior[0],borrow["source"]["id"])
                    if not pair or pair[0]["raw"]["k"]!="Borrow":
                        return
                    actual=pair[0]["raw"]["kind"]
                    if not (actual==borrow["kind"]=="Shared" or
                            borrow["kind"]=="Mutable" and actual.startswith("Mut ")):
                        return
                    path=list(pair)
                else:
                    return
            if dest["id"]!=call["raw"]["place"] or not dest.get("components"):return
            head,*rest=dest["components"]
            index=head.get("Array")
            if not index or index["length"]!=shape["arity"] or index["index"]>=shape["arity"]:return
            if f["kind"]=="Handoff" and parcel["index"]!=index["index"]:return
            if len(prior)!=1+len(rest) or saved["read"]!=(prior+[build])[1]:return
            child=None
            previous=first
            for n,(pt,piece) in enumerate(zip(prior[1:]+[build],list(reversed(rest))+[head])):
                writer=by_at.get(pt)
                if not writer:return
                entry=component(writer["raw"],piece) if pt!=build else [index["index"]]
                if not entry or not n and saved["operand"]!=entry[0]:return
                take=exact_read(pt,previous["raw"]["place"],"Move","Aggregate",entry[0])
                if not take or not reaches(previous,take):return
                if n==0:
                    if f["kind"]=="Handoff" and d["mode"]!=("ByValue" if take["raw"]["copy_type"] else "Move"):
                        return
                    path.append(take)
                else:
                    key=previous["index"],take["index"]
                    products[key][field].append((child,proof,path.copy()))
                    child=key
                field=entry[0]
                previous=writer
            prove(path,"exact value installed in the stated field of the indexed vec! element")


        def constant_component(r):
            f=r["fact"]
            if f["kind"]!="Handoff" or len(r["route"])<2:
                return
            d=f["delivery"]
            route=r["route"]
            target=d["destination"].get("Binding")
            if (not target or d["origin"]!="Constant" or d["mode"]!="Copy"
                    or d["input"] is not None or d["definitions"] or d["selection"] or d["parcel"]
                    or d["selector"] or d["reborrow"] or d["source_side"]
                    or route[0]!=d["read"] or route[-1]!=r["delivery"]
                    or r["witness"]!=f"Point(At({route[-1]}))" or len(d["components"])!=1):
                return
            first=by_at.get(route[0])
            if not first:return
            q=first["raw"]
            shape=q.get("aggregate") or {}
            component_id=component(q,d["components"][0])
            if (not component_id or shape.get("constants")!=[0] or shape["arity"]!=1
                    or d["operand"]!=0 or component_id[0]!=0 or not scratch(q["place"])):
                return
            suffix=component_id[1]["projection"]
            steps=[first]
            previous=first
            projection=[]
            # Only the selected value is paid for. A tuple packing
            # several independent assignments is due as a whole until
            # every one of its arms has its own complete route.
            outer=None
            for at in route[1:]:
                op=by_at.get(at)
                if not op or op["raw"]["op"] not in ("Use","Aggregate"):
                    return
                e=op["raw"]
                local=previous["raw"]["place"]["local"]
                inputs=[x for x in site[at] if x["raw"]["k"]=="Move" and
                        x["raw"]["place"]==dict(local=local,projection=projection) and
                        x["raw"]["op"]==e["op"]]
                if len(inputs)!=1 or not unpacked_step(previous,inputs[0]):
                    return
                arg=inputs[0]["raw"]["ordinal"]
                steps.append(inputs[0])
                if e["op"]=="Aggregate":
                    a=e.get("aggregate") or {}
                    if outer is not None or a.get("kind")!="tuple" or not 0<=arg<a["arity"]:
                        return
                    projection=[dict(field=arg)]
                    outer=op,arg
                else:
                    if arg!=0:return
                    projection=[]
                    steps.append(op)
                previous=op
            if (projection or previous["raw"]["place"]!=target["root"] or
                    target["dest"]["id"]!=dict(local=target["root"]["local"],
                        projection=target["root"]["projection"]+suffix)):
                return
            prove(steps,"sole constant field delivered to the identified place through assignment")
            if outer:
                pack,index=outer
                products[pack["index"],pack["index"]][index].append((None,proof,steps))


        def writes_at_pointer(r):
            f=r["fact"]
            if f["kind"] not in ("WriteThrough","IndirectWrite","ReferentWrite"):
                return
            p=f["slot"] if f["kind"]=="IndirectWrite" else f["dest"]["id"]
            base=vars_[p["local"]]
            # Raw pointer writes have no reference-loan row. A by-value
            # FnOnce receiver may itself hold a reference in an upvar.
            raw=(f["kind"]=="IndirectWrite" and f["via"]=="RawPointer" and
                 base["ty"].startswith("*mut ") and p["projection"]==["deref"] and
                 f["anchor"]["id"]==dict(local=p["local"],projection=[]))
            env=(f["kind"]=="WriteThrough" and base.get("closure")==r["body"] and
                 base["arg"] and p["local"]==1 and "deref" in p["projection"] and
                 any(isinstance(x,dict) and "field" in x for x in p["projection"]))
            direct=p["projection"][:1]==["deref"] and base["ref"]
            if not (direct or raw or env):return
            match=re.fullmatch(r"Point\(At\((bb[0-9]+\[[0-9]+\])\)\)|Edge\((bb[0-9]+\[[0-9]+\]), (bb[0-9]+\[[0-9]+\])\)",r["witness"])
            if not match:return
            at=match[1] or match[2]
            writer=by_at.get(at)
            if not writer:return
            e=writer["raw"]
            if e["place"]!=p:return
            if e["k"]=="CallResult":
                if r["witness"]!=point_edge(writer):return
            elif e["k"]!="Assignment" or (match[3] and match[3]!=loc([e["at"][0],e["at"][1]+1])):
                return
            effect=[i for i in site[at] if i["raw"]["k"]=="ReferentWrite"
                and i["raw"]["place"]==p and i["raw"]["successor"]==e["successor"]]
            if len(effect)==1 and direct:
                prove([writer,*effect],"assignment to the exact reference projection at this write")
            elif not effect and not direct and (raw or env) and e["k"]=="Assignment":
                prove([writer],"assignment through the exact pointer or captured field")


        selected=defaultdict(dict)
        def packed_versions(read,uses=False):
            # Reach backwards to the first definition on EVERY path.
            # An earlier move from a disjoint field is harmless. Raw,
            # indexed and dereferenced siblings do not qualify.
            place=read["raw"]["place"]
            l=place["local"]
            if not scratch(dict(local=l,projection=[])):
                return
            projection=place["projection"]
            member=None
            if projection:
                if len(projection)!=1 or not isinstance(projection[0],dict):
                    return
                member=projection[0].get("field")
                if member is None:
                    return
            versions=set()
            work=[tuple(read["raw"]["at"])]
            visited=set()
            while work:
                x=work.pop()
                if x in visited:continue
                visited.add(x)
                bb,i=x
                prior=[(bb,i-1)] if i else pred[x]
                if x==(0,0) or not prior:
                    return
                for y in prior:
                    producer=by_at.get(loc(y))
                    if producer and producer["raw"]["place"]["local"]==l:
                        a=producer["raw"]
                        agg=a.get("aggregate")
                        if uses:
                            if a["op"]!="Use" or a["place"]["projection"] or projection:
                                return
                            versions.add(producer["index"])
                            continue
                        if (not agg or a["place"]["projection"] or
                                (member is not None and (agg["kind"] not in ("tuple","struct") or member>=agg["arity"]))):
                            return
                        versions.add(producer["index"])
                        continue
                    for row in site[loc(y)]:
                        q=row["raw"]
                        if q["place"]["local"]!=l or q["k"] in ("Copy","LoanEnd","ReferenceLastUse"):
                            continue
                        p=q["place"]["projection"]
                        if (member is not None and q["k"]=="Move" and p and isinstance(p[0],dict)
                                and "field" in p[0] and p[0]["field"]!=member):
                            continue
                        return
                    work.append(y)
            return versions

        def selected_product(r):
            f=r["fact"]
            route=r["route"]
            if (f["kind"]!="Handoff" or len(route)!=3 or r["delivery"]!=route[2] or
                    r["witness"]!=f"Point(At({route[2]}))"):
                return
            d=f["delivery"]
            branch=d["destination"].get("Binding")
            if (not branch or d["source_side"] or d["parcel"] or d["or_pattern"] or d["reborrow"]
                    or d["binding_read"] or d["extracted"] or d["selector"]!=0
                    or d["read"] not in route[1:] or not isinstance(d["origin"],dict)
                    or list(reversed(d["definitions"]))!=route[:route.index(d["read"])]):
                return
            first,pack,last=map(by_at.get,route)
            if not first or not pack or not last:
                return
            a=pack["raw"]
            shape=a.get("aggregate") or {}
            out=last["raw"]
            if (out["op"]!="Use" or out["place"]!=branch["root"]
                    or shape.get("kind") not in ("struct","enum","tuple")):
                return
            val=first["raw"]
            src=d["origin"]
            binding=src.get("Binding")
            call=src.get("Call")
            borrow=src.get("Borrow")
            if binding and val["op"]=="Use":
                start=exact_read(route[0],binding["place"]["id"],binding["mode"],"Use",0)
                if not start:return
                path=[start,first]
            elif call and receiver_call(first,call["callee"]):
                if (val["place"]!=call["slot"] or not val["successor"] or
                        call["normal"]!=loc(val["successor"]) or call["producer"]!=route[0]):
                    return
                path=[first]
            elif borrow and not borrow["producer"] and borrow["issue"]==route[0]:
                pair=loan_assignment(route[0],borrow["source"]["id"])
                if not pair or pair[0]["raw"]["k"]!="Borrow":
                    return
                actual=pair[0]["raw"]["kind"]
                if not (actual==borrow["kind"]=="Shared" or
                        borrow["kind"]=="Mutable" and actual.startswith("Mut ")):
                    return
                path=list(pair)
            else:return
            taking=[row for row in site[route[1]] if row["raw"]["k"]=="Move" and
                    row["raw"]["op"]=="Aggregate" and row["raw"]["place"]==val["place"]]
            if len(taking)!=1 or not reaches(first,taking[0]):
                return
            take=taking[0]
            n=take["raw"]["ordinal"]
            dest=branch["dest"]
            if n>=shape["arity"] or d["components"]!=dest.get("components",[]):return
            local=a["place"]["local"]
            if d["components"]:
                if (shape["arity"]!=1 or len(d["components"])!=1 or
                        d["selection"]!=[route[1]] or d["read"]!=route[1]):
                    return
                part=component(a,d["components"][0])
                if not part or part[0]!=n or dest["id"]!=dict(local=out["place"]["local"],
                        projection=out["place"]["projection"]+part[1]["projection"]):
                    return
                input_=a["place"]
            else:
                if (shape["kind"]=="enum" or dest["id"]!=out["place"] or
                        d["selection"]!=list(reversed(route[:2])) or d["read"]!=route[2]):
                    return
                input_=dict(local=local,projection=[{"field":n}])
            final=exact_read(route[2],input_,"Move","Use",0)
            if not final:
                return
            row=take if d["read"]==route[1] else final
            if (row["raw"]["place"]!=d["input"] or d["mode"]!=("ByValue" if row["raw"]["copy_type"] else "Move")
                    or d["operand"] is not None and row["raw"]["ordinal"]!=d["operand"]):
                return
            versions=packed_versions(final)
            if not versions or pack["index"] not in versions:
                return
            path.append(take)
            prove(path,"component transferred on this incoming definition of the product")
            products[pack["index"],pack["index"]][n].append((None,proof,path+[pack]))
            selected[final["index"]][pack["index"]]=(versions,proof,path+[pack,final,last])

        arguments=defaultdict(list)
        inner_views=defaultdict(list)
        for item in group:
            e=item["raw"]
            if e["k"] in ("Move","Copy") and e["op"]=="Call" and not e["place"]["projection"]:
                arguments[e["place"]["local"]].append(item)
            if e["k"]=="Borrow" and e["place"]["projection"]==["deref"]:
                inner_views[e["place"]["local"]].append(item)

        def borrowed_operand(r):
            # The printed statement identifies a specific reborrow
            # *and* the returning call. Follow only rustc's implicit
            # receiver adjustments between those two endpoints.
            f=r["fact"]
            if f["kind"]!="End" or not isinstance(f.get("returning"),dict):
                return
            name=f["returning"].get("Named")
            loan=f.get("loan")
            if not name or not loan or loan.get("index") is not None or loan["kind"]!="Shared":
                return
            pt=loan["issue"]
            base=loan["source"]["id"]
            through=loan.get("reborrow_through")
            if (not through or base!=dict(local=through["id"]["local"],projection=["deref"])
                    or through["id"]["projection"] or not vars_[base["local"]]["immutable_ref"]):
                return
            pair=loan_assignment(pt,base)
            if not pair:
                return
            issue,src=pair
            q=issue["raw"]
            if (q["loan"] is not None or q["region"]!=loan["region"] or q["kind"]!="Shared"
                    or q["k"]!="Borrow"):
                return
            path=[]
            seen=set()
            while True:
                l=src["raw"]["place"]["local"]
                if l in seen or not vars_[l]["immutable_ref"] or len(arguments[l])!=1:
                    return
                seen.add(l)
                arg=arguments[l][0]
                op=arg["raw"]
                call=by_at.get(loc(op["at"]))
                if (not call or not point_edge(call) or op["k"]!="Move" or not op["copy_type"]
                        or op["place"]!=src["raw"]["place"] or not reaches(src,arg)):
                    return
                path.append(arg)
                if point_edge(call)==r["witness"]:
                    if not receiver_call(call,name) or not src["raw"].get("auto_ref"):
                        return
                    ends=[i for i in site[loc(op["at"])] if i["raw"]["k"]=="LoanEnd"
                           and i["raw"].get("issue")==q["at"] and i["raw"].get("region")==q["region"]
                           and i["raw"]["place"]==base and i["raw"]["successor"]==call["raw"]["successor"]]
                    if len(ends)==1:
                        prove(path,"implicit adjusted argument of the call named at the reborrow boundary")
                    return
                callee=call["raw"]
                result=callee["place"]["local"]
                if (callee.get("callee")!="std::ops::Deref::deref" or op["ordinal"]!=1 or
                        blocks[op["at"][0]].get("call_source")!="OverloadedOperator" or
                        len(inner_views[result])!=1 or not vars_[result]["immutable_ref"]):
                    return
                view=inner_views[result][0]
                if not reaches(call,view) or view["raw"]["kind"]!="Shared":return
                pair=loan_assignment(loc(view["raw"]["at"]),view["raw"]["place"])
                if not pair:return
                src=pair[1]

        def literal_field(r):
            # A literal component has no Move/Copy row of its own.
            # Include it only on the exact aggregate operand which
            # rustc identifies as constant. A parent is covered only
            # by the union of proofs of all components.
            f=r["fact"]
            route=r["route"]
            if f["kind"]!="Handoff" or not route or r["delivery"]!=route[-1]:
                return
            d=f["delivery"]
            target=d["destination"].get("Binding")
            if (not target or d["origin"]!="Constant" or d["mode"]!="Copy" or
                    d["source_side"] or d["input"] is not None or d["definitions"] or
                    d["selection"] or d["selector"] is not None or d["parcel"] or
                    d["or_pattern"] or d["reborrow"] or d["extracted"] or
                    d["read"]!=route[0] or len(route)!=len(d["components"]) or
                    target["dest"].get("components")!=d["components"] or
                    r["witness"]!=f"Point(At({route[-1]}))"):
                return
            prefix=[]
            packs=[]
            steps=[]
            for pt,part in zip(route,reversed(d["components"])):
                producer=by_at.get(pt)
                if not producer or producer["raw"]["op"]!="Aggregate":return
                q=producer["raw"]
                slot=component(q,part)
                if not slot:return
                field,place=slot
                prefix=place["projection"][len(q["place"]["projection"]):]+prefix
                take=None
                if not packs:
                    if field!=d["operand"] or field not in q["aggregate"].get("constants",()):
                        return
                else:
                    prev=packs[-1][0]
                    take=exact_read(pt,prev["raw"]["place"],"Move","Aggregate",field)
                    if not take or not reaches(prev,take):
                        return
                    steps.append(take)
                packs.append((producer,field,take))
                steps.append(producer)
            root=target["root"]
            if (q["place"]!=root or target["dest"]["id"]!=dict(local=root["local"],
                    projection=root["projection"]+prefix)):
                return
            child=None
            for j,(pack,n,_) in enumerate(packs):
                read=packs[j+1][2] if j+1<len(packs) else pack
                key=(pack["index"],read["index"])
                products[key][n].append((child,proof,steps))
                child=key

        def incoming_operand(r):
            f=r["fact"]
            route=r["route"]
            if f["kind"]!="Handoff" or len(route)!=2:
                return
            start,finish=route
            d=f["delivery"]
            if (not d["source_side"] or d["read"]!=start or d["definitions"] or d["selection"] or
                    d["selector"] is not None or d["or_pattern"] or d["parcel"] or d["extracted"] or
                    d["reborrow"] or d["binding_read"] or r["delivery"]!=finish or
                    r["witness"]!=f"Point(At({start}))" or not isinstance(d["origin"],dict)):
                return
            src=d["origin"].get("Binding")
            dst=d["destination"].get("Binding")
            first=by_at.get(start)
            last=by_at.get(finish)
            if (not src or not dst or not first or not last or
                    first["raw"]["op"]!="Use" or d["mode"]!=src["mode"] or d["operand"]!=0 or
                    d["input"]!=src["place"]["id"] or len(d["components"])!=1 or
                    dst["dest"].get("components")!=d["components"] or last["raw"]["place"]!=dst["root"]):
                return
            take=exact_read(start,d["input"],d["mode"],"Use",0)
            entry=component(last["raw"],d["components"][0])
            if (not take or not entry or entry[1]!=dst["dest"]["id"] or
                    last["raw"]["aggregate"]["arity"]!=1):
                return
            move=exact_read(finish,first["raw"]["place"],"Move","Aggregate",entry[0])
            if not move or move["raw"]["place"]["projection"]:
                return
            versions=packed_versions(move,uses=True)
            if not versions or first["index"] not in versions:
                return
            prove([take,first],"binding staged on this incoming definition of the component")
            selected[move["index"]][first["index"]]=(versions,proof,[take,first,move,last])

        def packed_move(r):
            # Start at a particular operand of Use. Follow the staged
            # value to precisely the field described at this source.
            # A move of an inner product is linked only by the complete
            # set of its leaf receipts, including constant siblings.
            f=r["fact"]
            route=r["route"]
            if (f["kind"] not in ("Move","Copy") or not isinstance(f["to"],dict)
                    or "Place" not in f["to"] or len(route)<2 or r["delivery"]!=route[-1]
                    or r["witness"]!=f"Point(At({route[0]}))"):
                return
            dest=f["to"]["Place"]
            parts=dest.get("components")
            start=by_at.get(route[0])
            if (not parts or len(route)!=len(parts)+1 or not start
                    or start["raw"]["op"]!="Use" or f["operand"]!=0):
                return
            read=exact_read(route[0],f["source"]["id"],f["kind"],"Use",0)
            if not read:return
            steps=[start,read]
            packs=[]
            prev=start
            prefix=[]
            for pt,part in zip(route[1:],reversed(parts)):
                pack=by_at.get(pt)
                if not pack or pack["raw"]["op"]!="Aggregate":return
                q=pack["raw"]
                slot=component(q,part)
                if not slot:return
                field,place=slot
                prefix=place["projection"][len(q["place"]["projection"]):]+prefix
                take=exact_read(pt,prev["raw"]["place"],"Move","Aggregate",field)
                if not take or not reaches(prev,take):return
                packs.append((pack,field,take))
                steps.extend([pack,take])
                prev=pack
            root=q["place"]
            if dest["id"]!=dict(local=root["local"],projection=root["projection"]+prefix):
                return
            prove([start,read,packs[0][2]],"source staged into the exact component of the recipient")
            child=None
            for j,(pack,n,_) in enumerate(packs):
                read=packs[j+1][2] if j+1<len(packs) else pack
                key=(pack["index"],read["index"])
                products[key][n].append((child,proof,steps))
                child=key

        projected_calls=defaultdict(dict)
        def selected_output(r):
            f=r["fact"]
            route=r["route"]
            if f["kind"]!="Handoff" or len(route) not in (3,4) or r["delivery"]!=route[-1]:return
            d=f["delivery"]
            src=d["origin"].get("Projection") if isinstance(d["origin"],dict) else None
            target=d["destination"].get("Binding")
            sent=d["source_side"] or d["parcel"]
            if sent:
                # Source-side success identifies the preparation alone,
                # never the eventual completion of the store.
                parcel=d["parcel"].get("Success") if isinstance(d["parcel"],dict) else None
                if (not d["source_side"] or not parcel or parcel["local"]!=d["input"]
                        or parcel["arrival"] or len(route)!=4 or r["role"]!="fn"):return
            if (not src or not target or d["extracted"] or d["selector"] is not None
                    or d["or_pattern"] or d["selection"] or d["reborrow"] or d["binding_read"]
                    or d["read"]!=route[2] or r["witness"]!=f"Point(At({route[2]}))"
                    or list(reversed(d["definitions"]))!=route[:2]):return
            call=by_at.get(route[0])
            if not call or src["producer"]!=route[0]:return
            q=call["raw"]
            if not q.get("successor") or src["normal"]!=loc(q["successor"]):return
            poll=blocks[q["at"][0]].get("lang")=="FuturePoll"
            split=loc(blocks[q["successor"][0]]["end"])
            selected=try_input(route[0],split,route[1],0,src["part"]["id"],[route[2]],poll=poll)
            if not selected:return
            chain,_,cur,new=selected
            read=chain[-1]["raw"]
            if (d["mode"]!=read["k"] or d["input"]!=read["place"] or read["op"]!="Use"
                    or read["k"]=="Copy" and not read["copy_type"]):return
            if len(route)==3:
                if d["components"] or target["root"]!=new or target["dest"]["id"]!=new or scratch(new):return
            else:
                packed=by_at.get(route[3])
                if not packed or len(d["components"])!=1:return
                field=d["components"][0].get("Variant")
                v=packed["raw"]
                tag=v.get("aggregate")
                if (not field or not tag or not isinstance(tag,dict) or field["arity"]!=1 or d["operand"]!=0
                        or field["index"]!=0 or v["place"]!=target["root"] or v["op"]!="Aggregate"
                        or target["dest"]["id"]!=dict(local=v["place"]["local"],projection=[{"downcast":field["variant"]},{"field":0}])):return
                if component(v,d["components"][0])!=(0,target["dest"]["id"]):return
                take=exact_read(route[3],new,"Move","Aggregate",0)
                if not take or not reaches(cur,take):return
                if sent:
                    if poll:return
                    prove(chain,"? success payload copied or moved for the identified return component")
                    return
                chain.extend([packed,take])
            prove([call,*chain],"successful ? or ready poll payload to binding through its exact selected arm")

        def projected_result(r):
            # Receipt of an individual product field from a returning
            # call. The source-side staging sentence alone does not
            # certify the store to the eventual binding.
            f=r["fact"]
            route=r["route"]
            if f["kind"]!="Handoff" or len(route)<2 or r["delivery"]!=route[-1]:
                return
            d=f["delivery"]
            if (d["source_side"] or d["extracted"] or d["selector"] is not None
                    or d["parcel"] or d["or_pattern"] or d["selection"] or d["reborrow"]
                    or d["components"] or d["binding_read"] or d["read"]!=route[-1]
                    or r["witness"]!=f"Point(At({route[-1]}))"
                    or list(reversed(d["definitions"]))!=route[:-1]):
                return
            origin=d["origin"]
            src=origin.get("Projection") if isinstance(origin,dict) else None
            target=d["destination"].get("Binding")
            prev=by_at.get(route[0])
            if not src or not target or not prev:return
            producer=prev
            q=prev["raw"]
            p=src["part"]["id"]
            if (q["k"]!="CallResult" or src["producer"]!=route[0] or not q["successor"]
                    or src["normal"]!=loc(q["successor"]) or not scratch(q["place"])
                    or p["local"]!=q["place"]["local"]):
                return
            if (blocks[q["at"][0]].get("lang")=="TryBranch" and len(route)>=4
                    and p["projection"]==[{"downcast":0},{"field":0}]):
                split=loc(blocks[q["successor"][0]]["end"])
                selected=try_input(route[0],split,route[1],0,p,[route[2]])
                if not selected:return
                path,_,prev,p=selected
                if prev["raw"]["op"]!="Use":return
                pack=None
                for pt in route[3:]:
                    writer=by_at.get(pt)
                    if not writer:return
                    val=writer["raw"]
                    if val["op"]=="Aggregate" and not pack:
                        shape=val.get("aggregate") or {}
                        if shape.get("kind")!="tuple":return
                        reads=[z for z in site[pt] if z["raw"]["k"]=="Move"
                               and z["raw"]["place"]==p and z["raw"]["op"]=="Aggregate"]
                        if len(reads)!=1 or not reaches(prev,reads[0]):return
                        field=reads[0]["raw"]["ordinal"]
                        if field>=shape["arity"] or not scratch(val["place"]):return
                        pack=writer
                        p=dict(local=val["place"]["local"],projection=[{"field":field}])
                        path.append(reads[0])
                    elif val["op"]=="Use":
                        take=exact_read(pt,p,"Move","Use",0)
                        if not take or not unpacked_step(prev,take):return
                        if pt==d["read"] and (d["input"]!=p or d["mode"]!="Move"):return
                        p=val["place"]
                        path.extend([take,writer])
                    else:return
                    prev=writer
                if p!=target["root"] or p!=target["dest"]["id"] or scratch(p):return
                prove(path,"success payload staged through its component into the receiving binding")
                if pack:
                    k=pack["index"]
                    products[k,k][field].append((None,proof,[pack,*path]))
                return
            if (len(p["projection"])!=1
                    or not isinstance(p["projection"][0],dict) or "field" not in p["projection"][0]):
                return
            field=p["projection"][0]["field"]
            count=vars_[p["local"]].get("product_fields")
            if count is not None and not 0<=field<count:return
            path=[]
            for j,pt in enumerate(route[1:]):
                writer=by_at.get(pt)
                if not writer or writer["raw"]["op"]!="Use":return
                take=exact_read(pt,p,d["mode"] if j==0 else "Move","Use",0)
                if not take:return
                if j==0:
                    if not reaches(prev,take,disjoint_field=field if count else None):return
                elif not unpacked_step(prev,take):
                    return
                if pt==d["read"] and (d["input"]!=p or d["mode"]!=take["raw"]["k"]):
                    return
                path.extend([take,writer])
                p=writer["raw"]["place"]
                prev=writer
            if p!=target["root"] or p!=target["dest"]["id"] or scratch(p):return
            prove(path,"projected call result through an exact series of stores")
            if count:
                projected_calls[producer["index"]][field]=(proof,path)

        def staged_pattern(r):
            # The compiler binds each selected field to a fresh hidden
            # lhs slot, then writes it via a second temporary so any
            # destructor of the old destination can run first. The
            # checked receipt only covers this suffix. Any read of a
            # named input or pack feeding it is a separate obligation.
            f=r["fact"]
            if f["kind"] not in ("Store","WriteThrough") or f["dest"].get("components"):return
            pt=r["witness"]
            if not (pt.startswith("Point(At(") and pt.endswith("))")):return
            pt=pt[9:-2]
            out=by_at.get(pt)
            if not out or out["raw"]["place"]!=f["dest"]["id"] or out["raw"]["op"]!="Use":return
            def operand(at):
                moves=[x for x in site[at] if x["raw"]["k"] in ("Copy","Move") and
                       x["raw"]["ordinal"]==0 and x["raw"]["op"]=="Use"]
                if len(moves)==1:return moves[0]
            last=operand(pt)
            if not last:return
            slot=last["raw"]["place"]
            if not scratch(slot) or len(defs[slot["local"]])!=1:return
            stage2=defs[slot["local"]][0]
            if stage2["raw"]["place"]!=slot or not reaches(stage2,last):return
            take=loc(stage2["raw"]["at"])
            if stage2["raw"]["op"]=="Ref":
                pair=loan_assignment(take)
                if not pair or pair[0]["raw"]["k"]!="Borrow":return
                step=pair[0]
                raw=step["raw"]
                if raw["place"]["projection"]!=["deref"] or raw["store"]!=slot:return
                if not ((raw["kind"]=="Shared" and f["dest"]["ty"]=="SharedRef")
                        or (raw["kind"]=="Mut { kind: Default }" and f["dest"]["ty"]=="MutRef")):return
                # This is the compiler-generated intermediate reborrow
                # only. The named source, its loan and its boundary
                # still require their own statements.
            elif stage2["raw"]["op"]=="Use":
                step=operand(take)
                if not step or step["raw"]["place"]["projection"]:return
            else:return
            l=step["raw"]["place"]["local"]
            v=vars_[l]
            if (not v.get("lhs") or not v["user"] or v.get("names") or v["arg"] or v.get("guard_ref")
                    or len(defs[l])!=1 or v["ty"]!=vars_[slot["local"]]["ty"]):return
            unpack=defs[l][0]
            if unpack["raw"]["place"]!=dict(local=l,projection=[]) or unpack["raw"]["op"]!="Use":return
            read=operand(loc(unpack["raw"]["at"]))
            if not read or not read["raw"]["place"]["projection"]:return
            if not all(isinstance(x,dict) and "field" in x for x in read["raw"]["place"]["projection"]):return
            # Reject any other operation observing or changing the slot
            # between extraction and use, on every predecessor.
            todo=[tuple(step["raw"]["at"])]
            seen=set()
            found=False
            while todo:
                current=todo.pop()
                if current in seen:continue
                seen.add(current)
                bb,k=current
                prior=[(bb,k-1)] if k else pred[current]
                if current==(0,0) or not prior:return
                for edge in prior:
                    if edge==tuple(unpack["raw"]["at"]):
                        found=True
                        continue
                    if any(x["raw"]["place"]["local"]==l for x in site[loc(edge)]):return
                    todo.append(edge)
            if not found:return
            path=[unpack,step,stage2,last,out]
            # Only the unnamed temporary side of the extraction.
            # A projection of a binding still needs the original read.
            if scratch(dict(local=read["raw"]["place"]["local"],projection=[])):
                path.insert(0,read)
            prove(path,"destructuring assignment: projected slot to exact receipt")

        def try_output(r):
            f=r["fact"]
            if f["kind"]!="Store" or not isinstance(f.get("origin"),dict):return
            receipt=f["origin"].get("ReturnedAdt")
            at=r["delivery"]
            made=by_at.get(at)
            if not receipt or not made or r["route"]!=[at] or r["witness"]!=f"Point(AfterNormal({at}))":return
            q=made["raw"]
            if (q["k"]!="CallResult" or q["place"]!=f["dest"]["id"] or not q["successor"] or
                    q["arity"]!=1 or receipt["normal"]!=loc(q["successor"]) or q["place"]["projection"]):return
            item=blocks[q["at"][0]].get("lang")
            if item not in ("FromOutput","ResidualIntoTryType","FromResidual"):return
            if not all(f["dest"]["name"] in t and receipt["type_name"] in t for t in (r["brief"],r["explain"])):return
            prove([made],"try output received in the named binding on this precise normal edge")

        def arithmetic_result(r):
            f=r["fact"]
            if f["kind"]!="Output" or f["mode"]!="Copy" or len(r["route"]) not in (3,4):
                return
            first,calc,take,*tail=r["route"]
            src=exact_read(first,f["source"]["id"],"Copy","Use",0)
            slot=by_at.get(first)
            agg=by_at.get(calc)
            result=by_at.get(take)
            if not src or not slot or not agg or not result or result["raw"]["op"]!="Use":
                return
            codes={"sum":"AddWithOverflow","difference":"SubWithOverflow","product":"MulWithOverflow"}
            op=agg["raw"]
            if not op.get("operator") or op["operator"]!=codes.get(f["operation"]):
                return
            operand=exact_read(calc,slot["raw"]["place"],"Copy","Operator",0)
            if not operand or not reaches(slot,operand):
                return
            bb,j=op["at"]
            check=blocks[bb]["end"]
            if check!=[bb,j+1] or pred[tuple(result["raw"]["at"])]!=[tuple(check)]:
                return
            pair=op["place"]
            if not scratch(pair) or defs[pair["local"]]!=[agg]:
                return
            field=lambda k:dict(local=pair["local"],projection=[{"field":k}])
            value=exact_read(take,field(0),"Move","Use",0)
            flag=exact_read(loc(check),field(1),"Move","ArithmeticCheck",0)
            dest=f["dest"]["id"]
            path=[src,slot,operand,agg,flag,value,result]
            if dest["local"] or r["witness"]!=f'Point(At({r["route"][-1]}))':
                return
            if tail:
                last=by_at.get(tail[0])
                parts=f["dest"].get("components")
                if not last or not parts or component(last["raw"],parts[-1])!=(f["slot"],dest):
                    return
                supply=exact_read(tail[0],result["raw"]["place"],"Move","Aggregate",f["slot"])
                if not supply or not reaches(result,supply):
                    return
                path.append(supply)
            elif dest!=result["raw"]["place"]:
                return
            prove(path,"checked operation through its value field into return")
        def supplier_steps(r):
            f=r["fact"]
            route=r["route"]
            role=f["kind"]
            if role in ("Move","Copy") and isinstance(f["to"],dict) and "Call" in f["to"]:
                # e.g. _3 = move s; show(move _3). Every intervening
                # step must be an identity assignment, never a coercion.
                target=f["to"]["Call"]
                dest=target["at"]
                if (len(route)<2 or route[-1]!=dest or r["delivery"]!=dest or
                        not receiver_call(by_at.get(dest),target["callee"])):
                    return
                at=route[0]
                source=f["source"]["id"]
                op=exact_read(at,source,role,"Use",f["operand"])
                write=by_at.get(at)
                if (not op or not write or write["raw"]["op"]!="Use"
                        or r["witness"]!=f"Point(At({at}))"):
                    return
                path=[op,write]
                for mid in route[1:-1]:
                    read=exact_read(mid,write["raw"]["place"],"Move","Use",0)
                    if not read or not reaches(write,read):
                        return
                    write=by_at.get(mid)
                    if not write or write["raw"]["op"]!="Use":
                        return
                    path.extend([read,write])
                receive=input_at(dest,target["argument"],write["raw"]["place"])
                if receive and reaches(write,receive):
                    prove(path+[receive],"staged argument from exact source and operand")
            elif role=="Result" and isinstance(f["via"],dict) and "WithInputs" in f["via"]:
                dst=by_at.get(r["delivery"])
                if (not receiver_call(dst,f["callee"]) or point_edge(dst)!=r["witness"]
                        or dst["raw"]["place"]!=f["dest"]["id"]):
                    return
                inputs=f["via"]["WithInputs"]
                for arg in filter(None,[inputs["first"],inputs.get("second")]):
                    source=by_at.get(arg["call"])
                    slot=arg["temporary"]
                    read=input_at(r["delivery"],arg["argument"],slot)
                    if (receiver_call(source,inputs["producer"]) and read
                            and source["raw"]["place"]==slot and loc(source["raw"]["successor"])==arg["normal"]
                            and ("ByValue" if read["raw"]["k"]=="Move" and read["raw"]["copy_type"]
                                 else read["raw"]["k"])==inputs["how"] and reaches(source,read)):
                        prove([source,read],"nested result in named argument")
            elif role=="Activate":
                # Reserve and activation are separate obligations. The
                # consuming operand on the activated edge is a third.
                loan=f["loan"]
                key=loan["index"]
                origin=loan["issue"]
                slot=by_at.get(origin)
                method=f.get("method")
                if isinstance(f["site"],dict) and (arg:=f["site"].get("SavedArgument")) and slot:
                    active=activated.get(key)
                    if not active or slot["raw"]["op"]!="Ref" or slot["raw"]["place"]["projection"]:return
                    pt=loc(active["raw"]["at"])
                    read=input_at(pt,arg["argument"],slot["raw"]["place"])
                    issue=[i for i in site[origin] if i["raw"]["k"]=="Reservation" and i["raw"]["loan"]==key
                        and i["raw"]["store"]==slot["raw"]["place"] and i["raw"]["region"]==loan["region"]
                        and i["raw"]["place"]==loan["source"]["id"]==active["raw"]["place"]]
                    if (len(issue)==1 and read and read["raw"]["k"]=="Move" and
                            r["witness"]==f"Point(At({pt}))" and r["route"]==[origin,pt] and
                            r["delivery"]==pt==arg["at"] and qualified_call(by_at.get(pt),arg["callee"]) and reaches(slot,read)):
                        prove([active,read],"activation of the reserved argument in its own slot")
                    return
                if (key is None or not method or not slot or slot["raw"]["op"]!="Ref"
                        or method["receiver"]!=slot["raw"]["place"]):
                    return
                issue=next((i for i in site[origin] if i["raw"]["k"]=="Reservation"
                    and i["raw"]["loan"]==key and i["raw"]["region"]==loan["region"]
                    and i["raw"]["store"]==slot["raw"]["place"] and
                    i["raw"]["place"]==loan["source"]["id"]),None)
                if not issue:
                    return
                active=activated.get(key)
                if not active or active["raw"]["place"]!=loan["source"]["id"]:
                    return
                pt=loc(active["raw"]["at"])
                call=by_at.get(pt)
                read=input_at(pt,1,method["receiver"])
                if (f["site"]=="Saved" and read and read["raw"]["k"]=="Move"
                        and active["raw"]["loan"]==key and slot["raw"]["place"]["projection"]==[]
                        and r["witness"]==f"Point(At({pt}))" and r["route"]==[origin,pt]
                        and r["delivery"]==pt and receiver_call(call,method["method"]) and reaches(slot,read)):
                    prove([active,read],"activation of the saved receiver at its exact consuming method call")
                activity=(f["site"]=="Call" and point_edge(call)==r["witness"] or
                    f["site"]=="Direct" and r["witness"]==f"Point(At({pt}))" and
                    r["route"]==[origin,pt] and r["delivery"]==pt and proof in active["stated"])
                if (read and receiver_call(call,method["method"]) and activity and reaches(slot,read)):
                    # The activation sentence accounts for use, not for
                    # acquiring the loan or any earlier argument.
                    prove([active,read],"activated reference supplied to method")
            elif role=="Borrow" and isinstance(f["to"],dict) and "Call" in f["to"]:
                usage=f.get("usage") or {}
                if not isinstance(usage,dict) or "Argument" not in usage:
                    return
                arg=usage["Argument"]
                call=f["to"]["Call"]
                issue=f["loan"]["issue"]
                if (len(route)!=3 or route[0]!=issue or route[-1]!=call["at"]
                        or r["witness"]!=f"Point(At({issue}))" or arg["second"] is not None
                        or not receiver_call(by_at.get(call["at"]),call["callee"])):
                    return
                start,mid,end=route
                q=f["loan"]
                first=by_at.get(start)
                if not first or first["raw"]["op"]!="Ref":
                    return
                slot=first["raw"]["place"]
                a=[i for i in site[start] if i["raw"]["k"]=="Borrow"
                    and i["raw"]["loan"]==q["index"] and i["raw"]["region"]==q["region"]
                    and i["raw"]["place"]==q["source"]["id"] and i["raw"]["store"]==slot]
                second=by_at.get(mid)
                via=dict(local=slot["local"],projection=["deref"])
                if (len(a)!=1 or not second or second["raw"]["op"]!="Ref" or arg["via"]!=via
                        or arg["passed"]!=second["raw"]["place"]):
                    return
                b=[i for i in site[mid] if i["raw"]["k"]=="Borrow" and i["raw"]["place"]==via
                    and i["raw"]["region"]==arg["region"] and i["raw"]["store"]==arg["passed"]]
                receive=input_at(end,call["argument"],arg["passed"])
                if len(b)==1 and receive and reaches(first,b[0]) and reaches(second,receive):
                    prove([a[0],first,b[0],second,receive],"argument through exact reborrow")
        activated={i["raw"]["loan"]:i for i in group if i["raw"]["k"]=="Activation"}
        for proof,r in printed[body]:
            interval_steps(r)
            supplier_steps(r)
            product_transfer(r)
            reborrow_chain(r)
            constructed_argument(r)
            store_delivery(proof,r)
            discarded_product(proof,r)
            empty_argument(r)
            macro_boundary(r)
            stored_input(r)
            activation_union(r)
            packed_reborrow(r)
            returned_borrow(r)
            handoff_steps(r)
            direct_recipients(r)
            indexed_store(r)
            test_slot(r)
            assertion_value(r)
            collection_staging(r)
            mutable_argument(r)
            reference_pass(r)
            vector_input(r)
            constant_component(r)
            writes_at_pointer(r)
            selected_product(r)
            borrowed_operand(r)
            literal_field(r)
            incoming_operand(r)
            packed_move(r)
            selected_output(r)
            projected_result(r)
            staged_pattern(r)
            try_output(r)
            arithmetic_result(r)
            f = r["fact"]
            role = f["kind"]
            if role in ("Constant","Store") and len(r["route"])==1:
                at=r["route"][0]
                dest=f["dest"]["id"]
                made=by_at.get(at)
                if (made and made["raw"]["k"]=="Assignment" and made["raw"]["op"]=="Use"
                        and made["raw"]["place"]==dest and len(dest["projection"])==1
                        and isinstance(dest["projection"][0],dict) and "field" in dest["projection"][0]
                        and r["witness"]==f"Point(At({at}))" and
                        all(f["dest"]["name"] in t for t in (r["brief"],r["explain"])) and
                        (role=="Constant" and f["operand"]==0 and made["raw"]["constant"]
                            or role=="Store" and r.get("refill") and r["refill"][1:3]==[at,dest])):
                    prove([made],"exact field receives a constant or replacement")
            if role=="TestRead" and len(r["route"])==1:
                at=r["route"][0]
                op=exact_read(at,f["source"]["id"],"Copy","SwitchInt",0)
                if (op and r["witness"]==f"Point(At({at}))" and op["raw"]["copy_type"]
                        and blocks[op["raw"]["at"][0]].get("tested")==op["raw"]["place"]):
                    stage(op,"switch copies its discriminant")
            elif role=="Store" and f.get("stored"):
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
                direct=f["mode"].get("Direct") if isinstance(f["mode"],dict) else None
                if direct and transfer and scratch(p) and receiver_call(by_at.get(target),f["receiver"]):
                    q=transfer["raw"]
                    passing="ByValue" if q["k"]=="Move" and q["copy_type"] else q["k"]
                    for origin in defs[p["local"]]:
                        x=origin["raw"]
                        if (receiver_call(origin,f["callee"]) and x["place"]==p and point_edge(origin)==r["witness"]
                                and r["route"]==[loc(x["at"]),target] and passing==direct
                                and reaches(origin,transfer)):
                            prove([origin,transfer],"normal result into stated argument with matching mode")
                    continue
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
                if not arg or not loan or not receiver_call(by_at.get(arg["at"]),arg["callee"]):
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

        for choices in selected.values():
            # Only charge the common read and write once every incoming
            # definition of the requested component has its own proof.
            if not all(branches==set(choices) for branches,_,_ in choices.values()):
                continue
            ids=sorted({j for _,n,_ in choices.values() for j in units[n]})
            events_=sorted({q["index"] for _,_,path in choices.values() for q in path})
            why="the assigned component is proved on every incoming definition"
            for row in next(iter(choices.values()))[2][-2:]:
                if row["rule"] or row["stated"]:continue
                row.setdefault("chains",[]).append(dict(proofs=ids,reason=why,events=events_))
                row.setdefault("steps",[]).extend([[j,why] for j in ids])

        # A product is fully covered iff its distinct field chains
        # partition its operands. Include every constituent proof in
        # the audit so deleting a sibling reopens the parent.
        available={i["index"]:i for i in group}
        for key,fields in projected_calls.items():
            producer=available[key]
            if producer["rule"] or producer["stated"]:continue
            call=producer["raw"]
            arity=vars_[call["place"]["local"]]["product_fields"]
            if not arity or set(fields)!=set(range(arity)):continue
            # All projections must execute on the same normal path.
            # Never assemble one apparent result from two exclusive arms.
            pending={tuple(i["raw"]["at"]) for _,path in fields.values() for i in path}
            pos=tuple(call["successor"])
            seen=set()
            while pending and pos not in seen:
                seen.add(pos)
                pending.discard(pos)
                bb,j=pos
                if list(pos)==blocks[bb]["end"]:
                    targets={tuple(pt) for pt in blocks[bb]["targets"] if not blocks[pt[0]]["cleanup"]}
                    if len(targets)!=1:break
                    pos=next(iter(targets))
                else:
                    pos=(bb,j+1)
            if pending:continue
            reason="all fields of the returned product received on the same normal path"
            ids=sorted({n for j,_ in fields.values() for n in units[j]})
            linked=sorted({key}|{i["index"] for _,path in fields.values() for i in path})
            producer.setdefault("chains",[]).append(dict(proofs=ids,reason=reason,events=linked))
            producer.setdefault("steps",[]).extend([[j,reason] for j in ids])

        complete={}
        waiting=set(products)
        while waiting:
            before=len(waiting)
            for key in sorted(waiting):
                pack,consume=map(available.get,key)
                slots=products[key]
                arity=pack["raw"]["aggregate"]["arity"]
                if set(slots)!=set(range(arity)):
                    continue
                ids=set()
                linked=set()
                for field in range(arity):
                    option=next((v for v in slots[field] if v[0] is None or v[0] in complete),None)
                    if not option:
                        break
                    child,n,steps,*additional=option
                    for required in (n,*additional):
                        ids.update(units[required])
                    linked.update(i["index"] for i in steps)
                    if child:
                        ids.update(complete[child][0])
                        linked.update(complete[child][1])
                else:
                    complete[key]=(ids,linked)
                    waiting.remove(key)
                    why="all fields supplied to the same exact recipient"
                    for step in ([pack] if pack is consume else [pack,consume]):
                        if step["rule"] or step["stated"]:
                            continue
                        step.setdefault("chains",[]).append(dict(proofs=sorted(ids),
                            reason=why,events=sorted(linked)))
                        for n in sorted(ids):
                            step.setdefault("steps",[]).append([n,why])
            if len(waiting)==before:
                break

        for n,receipt in deliveries:
            deliver_components(n,receipt)


def cover_rows(items,records,units,reason):
    ids=sorted({j for n in records for j in units[n]})
    if not ids:return
    for i in items:
        if i["rule"] or i["stated"]:continue
        i.setdefault("steps",[]).extend([[j,reason] for j in ids])
        i.setdefault("chains",[]).append(dict(reason=reason,proofs=ids,events=[x["index"] for x in items]))


def allocation_drop(body,parent,records,candidates,units):
    e=parent["raw"]
    root=e["place"]
    if (parent["lane"]!="normal" or e["replace"] or not e["tracked"] or not e["drop_live"]
            or not e["glue"] or root["projection"] or root not in e["initialized"] or root in e["absent"]):return
    hits=[b for b in body.get("runtime_graph",()) if b["at"]==e["at"] and b["op"]=="box"
          and not b["cleanup"] and runtime_place(body,b["box"])==root]
    if len(hits)!=1:return
    lower=hits[0]
    block=lower["bb"]
    info=lower["box"]
    if (info["borrow"][0]!=block or info["receiver"]<len(body["vars"]) or
            not info["method"].endswith("::Drop::drop") or not postdominates(body,e["at"],block)):return
    paths={}
    for n,f in candidates:
        if f["kind"]!="Drop" or f["decision"]!="BoxDestructor" or f["flag"] or f["block"]!=block:continue
        suffix=drop_proof_path(body,e,records[n])
        if suffix:paths[suffix]=n
    ids=every_exit(body,e,paths)
    if ids:cover_rows([parent],ids,units,"Box destructor on every normal lowering path; pointee counted independently")


def projected_destruction(body,parent,items,records,candidates,units):
    """Require the exact set of retained parts on each arrival.

    The guarded part may be known initialized or absent on a particular
    edge. A flag on one field never justifies guarding another one.
    """
    e=parent["raw"]
    p=e["place"]
    if (parent["lane"]!="normal" or p["projection"] or not e["tracked"] or not e["glue"]
            or e["replace"] or not e["drop_live"] or p not in e["initialized"] or p in e["absent"]):return
    actual={q["raw"]["runtime"][0]:q for q in items if q["raw"]["k"]=="RuntimeDrop"
            and not q["raw"]["cleanup"] and q["raw"]["glue"] and q["lane"]=="normal"}
    if not actual:return
    arrivals={tuple(a["via"]):a for a in e["arrivals"]}
    paths={}
    for n,f in candidates:
        r=records[n]
        parts=r.get("parts")
        if (not parts or f["kind"]!="Drop" or f["place"]["id"]!=p or f["temporary"]
                or f["block"] not in actual or f["flag"] or
                {q["block"] for q in parts}!=set(actual) or len(parts)!=len(actual)):continue
        via=drop_proof_path(body,e,r)
        if not via:continue
        for part in parts:
            block=part["block"]
            d=actual[block]["raw"]
            q=part["place"]
            if (q!=d["place"] or q["local"]!=p["local"] or not q["projection"]
                    or not all(isinstance(x,dict) and ("field" in x or "subslice" in x or
                        ("constant_index" in x and not x["constant_index"]["from_end"] and
                         0<=x["constant_index"]["offset"]<x["constant_index"]["min_length"]))
                        for x in q["projection"])
                    or any(part["name"] not in text for text in [r["explain"],r["brief"]])):break
            action=part["action"]
            if part["guard"] is None:
                if action!="Drop" or not postdominates(body,e["at"],block):break
            else:
                gate=d.get("guard")
                if (not gate or gate["switch"]!=part["guard"] or gate["on"]!=block or gate["off"]==block
                        or gate["flag"]<len(body["vars"]) or f["decision"]!="ConditionalFields"
                        or f["field_flag"]!=q or f["block"]!=block or not postdominates(body,e["at"],gate["switch"])):break
                if len(via)>1:
                    state=next((z for z in arrivals.get(via,{}).get("parts",()) if z["place"]==q),None)
                    if not state:break
                    init,absent=state["init"],state["absent"]
                else:
                    init,absent=q in e["initialized"],q in e["absent"]
                if not (init or absent):break
                expected="DropIfSet" if init and absent else "Drop" if init else "Skip"
                if action!=expected:break
        else:
            paths[via]=n
    ids=every_exit(body,e,paths)
    if not ids:return
    rows=list(actual.values())
    # Box deallocation is not a field Drop. Require a separate
    # statement even when all the other fields are covered.
    for op in body.get("runtime_graph",()):
        if op["at"]!=e["at"] or op["cleanup"] or op["op"]!="box":continue
        owner=runtime_place(body,op["box"])
        extra={}
        for j,f in candidates:
            if (f["kind"]!="Drop" or f["decision"]!="Runtime" or f["how"]!="Allocation" or
                    f["retained"]!=owner or f["place"]["id"]!=owner or f["block"]!=op["bb"]
                    or not postdominates(body,e["at"],op["bb"])):continue
            via=drop_proof_path(body,dict(e,place=owner),records[j])
            if via:extra[via]=j
        allocated=every_exit(body,e,extra)
        if not allocated:break
        ids.extend(allocated)
    else:rows.append(parent)
    cover_rows(rows,ids,units,"exact lowered field list with independent per-field state on every exit")


def panic_routes(body,at):
    """All explicit, reachable panic calls feeding this cleanup."""
    blocks=body["blocks"]
    work=[at[0]]
    pred=defaultdict(list)
    for k,b in enumerate(blocks):
        if b["real"]:
            for entry,_ in b["targets"]:
                pred[entry].append(k)
    found=set()
    visited=set()
    while work:
        end=work.pop()
        if end in visited:continue
        visited.add(end)
        for k in pred[end]:
            if blocks[k]["cleanup"]:work.append(k)
            elif blocks[k].get("panic"):found.add(k)
    return found


def cleanup_arrival(body,at,rec,target):
    f=rec["fact"]
    meta=f.get("cleanup")
    start=f.get("exit")
    blocks=body["blocks"]
    if not start or not meta or not blocks[start[0]].get("panic") or blocks[start[0]]["end"]!=start:return
    prev=blocks[start[0]]
    via=rec["route"]
    if (len(via)<2 or via[0]!=loc(start) or via[1]!=loc(meta["entry"]) or via[-1]!=loc(at)):return
    for step in via[1:]:
        nxt=[p for p in prev["targets"] if loc(p)==step]
        if len(nxt)!=1 or nxt[0][1]!=0:return
        prev=blocks[nxt[0][0]]
        if not prev["cleanup"] or not prev["real"]:return
    graph={b["bb"]:b for b in body.get("runtime_graph",())}
    call=graph.get(meta["runtime_call"])
    if not call or call["op"]!="call" or call["cleanup"]:return
    entries={x for x in call["targets"] if graph[x]["cleanup"]}
    must={target}
    while entries and not entries<=must:
        more={b["bb"] for b in graph.values() if b["cleanup"] and b["bb"] not in must
              and b["targets"] and set(b["targets"])<=must}
        if not more:return
        must.update(more)
    if entries:return start[0]


def checked_empty(body,parent,candidates,records,units):
    e=parent["raw"]
    p=e["place"]
    at=e["at"]
    if (not e["drop_live"] or not e["tracked"] or not e["glue"] or e["replace"] or p["projection"]
            or p not in e["initialized"] or any(d["at"]==at for d in body["runtime"])):return
    group=[x for x in body["runtime_graph"] if x["at"]==at]
    if any(x["op"] not in ("switch","goto") for x in group):return
    calls=panic_routes(body,at) if parent["lane"]=="cleanup" else set()
    seen={}
    for n,f in candidates:
        if (f["kind"]!="CheckedUse" or f["place"]["id"]!=p or
                sorted(f["blocks"])!=sorted(g["bb"] for g in group)):continue
        rec=records[n]
        texts=[rec["brief"],rec["explain"]]
        if not all(("no drop of" in t.lower() or "no destructor" in t.lower())
                   and f["place"]["name"] in t for t in texts):continue
        if e["drop_origins"] and not all("as a use" in x for x in texts):continue
        if not f.get("cleanup"):
            if parent["lane"]!="normal" or rec["route"]!=[loc(at)] or not f["moves"]:continue
            if not any(t["place"]["local"]==p["local"] and t["place"]["projection"] and t["k"]=="Move"
                       and body["blocks"][t["at"][0]]["real"] and
                       any(m.startswith(loc(t["at"])+" ") for m in f["moves"]) for t in body["events"]):continue
            cover_rows([parent],[n],units,"checked use after a partial move without a retained destructor")
            return
        start,entry,block=f["cleanup"]
        for call in calls:
            c=body["blocks"][call]
            if (loc(c["end"])!=start or not c.get("panic") or rec["route"][0]!=start or rec["route"][-1]!=loc(at)
                    or not all("panic unwinds" in t for t in texts) or e["drop_origins"]):continue
            hits=[g for g in body["runtime_graph"] if g["at"]==c["end"] and g["op"]=="call" and not g["cleanup"]]
            if len(hits)!=1 or hits[0]["bb"]!=block:continue
            lasts=[t for t in c["targets"] if loc(t)==entry and body["blocks"][t[0]]["cleanup"]]
            for step in rec["route"][1:]:
                if len(lasts)!=1:break
                prev=body["blocks"][lasts[0][0]]
                if not prev["real"] or not prev["cleanup"] or loc(prev["end"])!=step:break
                lasts=[t for t in prev["targets"] if body["blocks"][t[0]]["cleanup"]]
            else:
                if len(rec["route"])>1:seen[call]=n
    if calls and set(seen)==calls:
        cover_rows([parent],seen.values(),units,"empty cleanup on every explicit panic route")


def panic_destructor(body,parent,items,records,candidates,units):
    e=parent["raw"]
    if parent["lane"]!="cleanup" or not e["tracked"] or e["replace"] or not e["glue"] or not e["drop_live"]:return
    p=e["place"]
    if p not in e["initialized"]:return
    active=[q for q in items if q["raw"]["k"]=="RuntimeDrop" and q["raw"]["glue"] and q["raw"]["cleanup"]]
    if len(active)!=1:return
    d=active[0]["raw"]
    # A by-value closure receiver can be opened. In this case
    # every other resource-bearing capture must already be gone.
    field=None
    if d["place"]!=p:
        v=body["vars"][p["local"]]
        projection=d["place"]["projection"]
        if (body["kind"]!="Closure" or v.get("closure")!=body["body"] or p!=dict(local=1,projection=[])
                or e["drop_origins"] or d["place"]["local"]!=1 or len(projection)!=1
                or not isinstance(projection[0],dict) or (field:=projection[0].get("field")) not in v["drop_fields"]
                or d["place"] not in e["initialized"] or d["place"] not in e["absent"]
                or any(x["at"]==e["at"] and x["op"] in ("box","call") for x in body["runtime_graph"])):return
        for k in v["drop_fields"]:
            if k==field:continue
            other=dict(local=1,projection=[dict(field=k)])
            if other not in e["absent"] or any(x["projection"][:1]==other["projection"] for x in e["initialized"]):return
        p=d["place"]
    block=d["runtime"][0]
    exits=panic_routes(body,e["at"])
    if not exits:return
    seen={}
    for n,f in candidates:
        if (f["kind"]!="Drop" or f["place"]["id"]!=p or f["block"]!=block or not f.get("cleanup")
                or n not in active[0]["stated"]):continue
        if field is not None:
            cap=records[n].get("capture")
            if (not cap or cap["field"]!=field or cap["source"]["id"]!=p or cap["via_ref"]
                    or f["decision"]!="Runtime" or f["how"]!="Flag"):continue
        if f["decision"]=="Unwind":
            if d.get("guard") or f["flag"] or p in e["absent"]:continue
            target=block
        elif f["decision"]=="Runtime" and f["how"]=="Flag":
            g=d.get("guard")
            if (not g or not f["flag"] or f["tests"]!=[g["switch"]] or f["retained"]!=p
                    or g["flag"]<len(body["vars"]) or g["on"]!=block or g["off"]==block):continue
            target=g["switch"]
        else:continue
        if not postdominates(body,e["at"],target,True):continue
        call=cleanup_arrival(body,e["at"],records[n],target)
        if call in exits:seen[call]=n
    if set(seen)==exits:
        cover_rows([parent,*active],seen.values(),units,"same cleanup and place from every explicit panic, including its exact flag test")



def gated_variant(body,parent,rows,records,candidates,units):
    e=parent["raw"]
    p=e["place"]
    if (parent["lane"]!="normal" or not e["tracked"] or not e["glue"] or not e["drop_live"]
            or p["projection"] or p not in e["initialized"] or p in e["absent"]):return
    kept=[q for q in rows if q["raw"]["k"]=="RuntimeDrop" and q["raw"]["glue"] and not q["raw"]["cleanup"]]
    if len(kept)!=1:return
    d=kept[0]["raw"]
    gate=d.get("guard")
    b=d["runtime"][0]
    if (not gate or gate["on"]!=b or gate["off"]==b or gate["flag"]<len(body["vars"])
            or d["place"]["local"]!=p["local"]):return
    graph={x["bb"]:x for x in body["runtime_graph"] if x["at"]==e["at"] and not x["cleanup"]}
    seen={}
    for n,f in candidates:
        rec=records[n]
        if (f["kind"]!="Drop" or f["decision"]!="Variant" or f["flag"] or "variant_gate" not in rec
                or f["place"]["id"]!=p or f["temporary"]):continue
        proof=f["variant"]
        split,test=proof["split"],proof["test"]
        if (f["block"]!=split or proof["field"]!=d["place"] or proof["drop"]!=b or test!=gate["switch"]
                or not postdominates(body,e["at"],split) or {split,test,b}!=set(graph)
                or graph[split]["op"]!="switch" or graph[test]["op"]!="switch" or graph[b]["op"]!="drop"
                or set(graph[test]["targets"])!={gate["on"],gate["off"]}
                or test not in graph[split]["targets"] or b in graph[split]["targets"]):continue
        path=drop_proof_path(body,e,rec)
        if not path:continue
        if rec.get("empty_tag"):
            test_at,number,tag=rec["empty_tag"]
            if tag==proof["variant"] or not f["exit"] or f.get("leg"):continue
            entry=f["exit"][0]
            chain=set()
            switch=None
            while entry not in chain:
                chain.add(entry)
                preds=[q for q in body["blocks"] if q["real"] and [entry,0] in q["targets"]]
                if len(preds)!=1:break
                if loc(preds[0]["end"])==test_at:
                    switch=preds[0]
                    break
                entry=preds[0]["end"][0]
            if not switch or any(q["at"][0] in chain and q["place"]["local"]==p["local"] and
                    q["k"] in ("Assignment","CallResult","Borrow","Reservation","Move","DropSite") for q in body["events"]):continue
            if dict(switch.get("switch",())).get(number,switch.get("otherwise"))!=entry:continue
            bb,j=switch["end"]
            if not any(q["k"]=="Assignment" and q["op"]=="Discriminant" and q["place"]==switch["tested"]
                       and q.get("input")==p and q["at"]==[bb,j-1] for q in body["events"]):continue
            if not all(tag in t and "no payload to drop" in t for t in (rec["explain"],rec["brief"])):continue
            seen[path]=[n]
        elif rec["variant_gate"]:
            if not all(proof["variant"] in s and "only if its flag is set" in s
                       for s in (rec["explain"],rec["brief"])):continue
            seen[path]=[n]
        else:
            for j,field in candidates:
                if (field["kind"]=="Drop" and field["decision"]=="Variant" and field["flag"]
                        and field["variant"]==proof and field["place"]["id"]==proof["field"] and field["block"]==b
                        and field.get("exit")==f.get("exit") and field.get("leg")==f.get("leg")
                        and records[j]["node"]==rec["node"]
                        and drop_proof_path(body,dict(e,place=d["place"]),records[j])==path):
                    seen[path]=[n,j]
    paths=every_exit(body,e,seen)
    if paths:cover_rows([parent,*kept],[n for chain in paths for n in chain],units,
                        "tag and per-payload flag verified on every incoming exit")



def forced_input_variant(body,stop,root,tags):
    """Replay one immutable input discriminant over the actual CFG.
    An unrecognised test keeps every possibility."""
    l=root["local"]
    if not body["vars"][l]["arg"] or any(e["place"]["local"]==l and e["k"] in ("Assignment","CallResult","Reservation")
        for e in body["events"]):return
    tests={}
    for q in body["events"]:
        if q["k"]!="Assignment" or q["op"]!="Discriminant" or q["input"]!=root:continue
        j,i=q["at"]
        bb=body["blocks"][j]
        if bb.get("tested")==q["place"] and bb["end"]==[j,i+1]:tests[j]=bb
    allowed=[]
    for tag in tags:
        seen=set()
        work=[0]
        while work:
            j=work.pop()
            if j==stop:
                allowed.append(tag.get("name"))
                break
            if j in seen:continue
            seen.add(j)
            if j in tests:
                t=tests[j]
                target=dict(t.get("switch",())).get(tag["tag"],t.get("otherwise"))
                if target is None:return
                work.append(target)
            else:work.extend(k for k,_ in body["blocks"][j]["targets"])
    if len(allowed)==1:return allowed[0]


def projected_tag(body,parent,items,records,candidates,units):
    e=parent["raw"]
    root=e["place"]
    if not e["tracked"] or root["projection"] or e["replace"]:return
    cleaning=parent["lane"]=="cleanup"
    active=[q for q in items if q["raw"]["k"]=="RuntimeDrop" and q["raw"]["cleanup"]==cleaning and q["raw"]["glue"]]
    dispatched=[q for q in active if q["raw"].get("variant_gate")]
    if len(dispatched)!=1:return
    d=dispatched[0]["raw"]
    gate=d["variant_gate"]
    test=gate["switch"]
    if (gate["flag"]<len(body["vars"]) or gate["subject"]["local"]!=root["local"] or
            not postdominates(body,e["at"],test,cleaning)):return
    targets=[x for x in gate["tags"] if x["target"]==d["runtime"][0]]
    if len(targets)!=1 or not targets[0].get("name"):return
    starts=panic_routes(body,e["at"]) if cleaning else {e["at"][0]}
    possible={forced_input_variant(body,start,gate["subject"],gate["tags"]) for start in starts}
    actual=next(iter(possible)) if len(possible)==1 else None
    receipts={}
    for n,f in candidates:
        rec=records[n]
        g=rec.get("dispatch")
        if (not g or f["place"]["id"]!=root or f["kind"]!="Drop" or g["drop"]!=d["runtime"][0]
                or g["root"]["id"]!=gate["subject"] or g["part"]["id"]!=d["place"] or g["switch"]!=test
                or targets[0]["name"]!=g["selected"] or (g["known"] and
                    forced_input_variant(body,f["exit"][0] if cleaning else e["at"][0],gate["subject"],gate["tags"])!=g["known"])
                or not all(g["selected"] in t and g["root"]["name"] in t for t in (rec["brief"],rec["explain"]))):continue
        path=(cleanup_arrival(body,e["at"],rec,test) if cleaning else drop_proof_path(body,e,rec))
        if path is not None:receipts[path]=n
    if not receipts:return
    if cleaning:
        if set(receipts)!=panic_routes(body,e["at"]):return
        ids=list(receipts.values())
    else:ids=every_exit(body,e,receipts)
    if not ids:return
    connected=[dispatched[0]]
    if actual and actual==targets[0]["name"] and all(records[i]["dispatch"]["known"]==actual for i in ids):
        # No sibling in an impossible variant runs. Require that even
        # the test for its flag is bypassed by the selected tag.
        for q in active:
            r=q["raw"]
            guard=r.get("guard")
            if (guard and len(r["place"]["projection"])==2 and r["place"]["local"]==root["local"]
                    and r["place"]["projection"][0] in [dict(downcast=t["variant"]) for t in gate["tags"]
                        if t["target"]==guard["switch"] and t["name"]!=actual]
                    and all(b["bb"]==test for b in body["runtime_graph"] if guard["switch"] in b["targets"])
                    and all(b["bb"]==guard["switch"] for b in body["runtime_graph"] if r["runtime"][0] in b["targets"])):
                connected.append(q)
    cover_rows(connected,ids,units,"retained enum field selected or bypassed by its own discriminant")
    others=[]
    for q in active:
        if q in connected:continue
        # A single receipt may cover just one of the returns.
        # Require a proved partition for every other field.
        if cleaning or not (partition:=partition_ids(q)):return
        others.extend(partition)
    cover_rows([parent],ids+others,units,"tag dispatch plus every remaining field")


def partition_ids(q):
    parts=q.get("arrivals")
    if parts and all("proof" in a or a.get("rule")=="C7" for a in parts):
        return [a["proof"] for a in parts if "proof" in a]


def complete_destruction(body,parent,items,records,candidates,units):
    """Reconcile an open Drop with the complete set of its retained
    destructors. Require every entry to each field, including flag-off
    and other-variant routes. No borrowing significance may be lost."""
    site=parent["raw"]
    root=site["place"]
    if (parent["lane"]!="normal" or site["replace"] or root["projection"] or not site["tracked"]
            or site["drop_origins"] or not site["glue"] or not site["drop_live"]
            or root not in site["initialized"]):return
    at=site["at"]
    ops=[q for q in items if q["raw"]["k"]=="RuntimeDrop" and not q["raw"]["cleanup"] and q["raw"]["glue"]]
    graph={x["bb"]:x for x in body["runtime_graph"] if x["at"]==at and not x["cleanup"]}
    if not ops or any(x["op"] not in ("drop","goto","switch") for x in graph.values()):return
    if {q["raw"]["runtime"][0] for q in ops}!={k for k,x in graph.items() if x["op"]=="drop"}:return
    ids=[]
    for q in ops:
        e=q["raw"]
        p=e["place"]
        if q["lane"]!="normal" or p["local"]!=root["local"] or e["at"]!=at:return
        if (chosen:=partition_ids(q)):
            ids.extend(chosen)
            continue
        block=e["runtime"][0]
        guard=e.get("guard")
        tag=e.get("variant_gate")
        if guard:
            g=guard["switch"]
            if (g not in graph or guard["flag"]<len(body["vars"]) or guard["on"]!=block or
                    guard["off"]==block or set(graph[g]["targets"])!={block,guard["off"]} or
                    any(x["bb"]!=g for x in body["runtime_graph"] if block in x["targets"])):return
        if tag:
            if (tag["flag"]<len(body["vars"]) or tag["subject"]!=root or guard or
                    not postdominates(body,at,tag["switch"]) or
                    not any(t["target"]==block for t in tag["tags"])):return
        paths={}
        for n,f in candidates:
            if (f["kind"]!="Drop" or f["block"]!=block or f["decision"]!="Runtime"
                    or f["cleanup"] or f["flag"]!=bool(guard) or f["retained"]!=p):continue
            subject=f["place"]["id"]
            how=f["how"]
            if how=="Whole":
                if subject!=p or guard or tag or not postdominates(body,at,block):continue
            elif how=="Flag":
                if subject!=p or not guard:continue
            elif how=="ConditionalParts":
                if (not (tag or guard) or subject["local"]!=p["local"] or subject==p
                        or p["projection"][:len(subject["projection"])]!=subject["projection"]):continue
            else:continue
            path=drop_proof_path(body,dict(site,place=subject),records[n])
            if path:paths[path]=n
        chosen=every_exit(body,site,paths)
        if not chosen:return
        ids.extend(chosen)
    cover_rows([parent,*ops],ids,units,"all retained operations of the same open drop, on every arrival")



def drop_proof_path(body, site, record):
    """The actual MIR path specified by a drop sentence.

    A departure is an instruction, not necessarily a terminator. Require
    its whole normal suffix to reach this drop without any other branch.
    A selected leg identifies the first edge if the exit is a switch.
    """
    fact=record["fact"]
    target=site["at"]
    if (record["witness"]!="Point(At("+loc(target)+"))" or
            fact["kind"]!="Drop" or fact["place"]["id"]!=site["place"]):
        return
    first=fact.get("exit")
    leg=fact.get("leg")
    if first is None:
        if leg is None:
            return (target[0],)
        return
    pt=first
    path=[pt[0]]
    seen=set()
    steps=[]
    blocks=body["blocks"]
    while True:
        bb,n=pt
        block=blocks[bb]
        if (not block["real"] or block["cleanup"] or n>block["end"][1]
                or tuple(pt) in seen):
            return
        seen.add(tuple(pt))
        steps.append(loc(pt))
        if pt==target:
            break
        if pt!=block["end"]:
            if pt==first and leg:
                return
            pt=[bb,n+1]
            continue
        edges=[x for x in block["targets"] if not blocks[x[0]]["cleanup"]]
        if pt==first and leg:
            if leg not in edges:
                return
            pt=leg
        elif len(edges)==1:
            pt=edges[0]
        else:
            return
        path.append(pt[0])
    if "drop_suffix" in record and record["drop_suffix"]!=steps:
        return
    if record["route"] and record["route"]!=steps and not (
            record.get("drop_suffix")==steps and record["route"]==[steps[-1]]):
        return
    return tuple(path)


def drop_partition(body, parent, runtime, candidates, records, units):
    """Cover a shared drop by the disjoint incoming execution edges.

    Do not count an exit-specific proof at a join until every other
    executable arrival has a proof or C7. Re-open nested joins when
    the successor is uncertain and only earlier exits have statements.
    """
    site=parent["raw"]
    lower=runtime["raw"]
    root=site["place"]
    projected=lower["place"]!=root
    if projected:
        # A statement on an outgoing edge about p.a covers neither
        # p.b nor the static use of p. Project the compiler's state
        # to that exact move path, and credit only that runtime field.
        child=lower["place"]
        if (root["local"]!=child["local"] or root["projection"] or
                not child["projection"] or any(not isinstance(i,dict) or
                "field" not in i for i in child["projection"])):
            return
        def within(p):
            return p["local"]==child["local"] and p["projection"][:len(child["projection"])]==child["projection"]
        arrivals=[]
        for a in site.get("arrivals",()):
            fields=[p for p in a.get("parts",()) if within(p["place"])]
            exact=next((p for p in fields if p["place"]==child),None)
            if not exact:
                return
            arrivals.append(dict(via=a["via"],whole=all(p["init"] and not p["absent"] for p in fields),
                                 root=exact["init"],absent=exact["absent"],any=any(p["init"] for p in fields)))
        site=dict(site,place=child,arrivals=arrivals,initialized=list(filter(within,site["initialized"])),
                  absent=list(filter(within,site["absent"])))
        root=child
    if (not site["tracked"] or not site["glue"] or not lower["glue"]
            or "arrivals" not in site or lower["place"]!=root or lower["cleanup"]
            or site["at"]!=lower["at"] or parent["lane"]!="normal"
            or runtime["lane"]!="normal"):
        return
    gate=lower.get("guard")
    guarded=bool(gate and gate["on"]==lower["runtime"][0] and gate["off"]!=gate["on"]
                 and gate["flag"]>=len(body["vars"]))
    if root in site["absent"] and not guarded:
        return
    arrivals={tuple(r["via"]):r for r in site["arrivals"]}
    end=(site["at"][0],)
    arrivals[end]=dict(whole=not site["absent"] and root in site["initialized"],
        root=root in site["initialized"],absent=root in site["absent"],any=bool(site["initialized"]))
    choices=defaultdict(list)
    for n,f in candidates:
        if (f["kind"]!="Drop" or f["decision"]!="Direct" or f["block"]!=lower["runtime"][0]
                or guarded!=f["flag"]):
            continue
        record=records[n]
        path=drop_proof_path(body,site,record)
        if path not in arrivals:
            continue
        state=arrivals[path]
        definite=not f["flag"] or record.get("definite_drop") is not None
        if (not state["root"] or definite!=state["whole"]
                or not definite and not state["absent"]):
            continue
        choices[path].append(n)
    if not choices:
        return
    splits=defaultdict(set)
    for path in arrivals:
        if len(path)>1:
            splits[path[1:]].add(path)
    def cover(path):
        if path in choices:
            return [dict(via=list(path),proof=choices[path][0])]
        state=arrivals[path]
        if (guarded and not state["any"] and state["absent"]
                and site.get("drop_origins")==[]):
            # No initialized part can set the boolean on this visit.
            # No destructor or region use on this specific edge.
            return [dict(via=list(path),rule="C7")]
        if path[0]==0 or not splits[path]:
            return
        result=[]
        for prev in sorted(splits[path]):
            linked=cover(prev)
            if not linked:
                return
            result.extend(linked)
        return result
    covered=cover(end)
    if not covered:
        return
    ids=sorted({j for part in covered if "proof" in part for j in units[part["proof"]]})
    if not ids:
        return
    why="destruction proved on all incoming edges"
    for item in ((runtime,) if projected else (parent,runtime)):
        item["arrivals"]=covered
        if item["rule"] or item["stated"]:
            continue
        item.setdefault("chains",[]).append(dict(events=[parent["index"],runtime["index"]],
                        proofs=ids,reason=why))
        item.setdefault("steps",[]).extend([[j,why] for j in ids])


def separate_fields(body,parent,runtime,candidates,records,units):
    """Link a field-drop statement to the sole retained child.

    Require the path to start on the same static drop or all
    incoming suffixes. Earlier sibling moves are disjoint. An untracked
    child inherits the parent move bit, never a sibling's bit.
    """
    e=runtime["raw"]
    site=parent["raw"]
    root=site["place"]
    field=e["place"]
    projection=field["projection"]
    if (root["projection"] or field["local"]!=root["local"] or len(projection)!=1 or
            not isinstance(projection[0],dict) or "field" not in projection[0] or
            not site["tracked"] or root not in site["initialized"] or
            any(not p["projection"] or p["projection"][:1]==projection for p in site["absent"])
            or e["cleanup"] or e.get("guard") or e.get("variant_gate")
            or [d for d in body["runtime"] if d["at"]==e["at"] and not d["cleanup"] and d["glue"]]
                    !=[{k:v for k,v in e.items() if k!="k"}]):
        return
    arrivals={tuple(a["via"]) for a in site["arrivals"]}
    end=(site["at"][0],)
    arrivals.add(end)
    choices={}
    for n,f in candidates:
        if (f["kind"]!="Drop" or f["decision"]!="Fields" or f["block"]!=e["runtime"][0] or
                f["retained"]!=field or f["place"]["id"]!=root or f["flag"]):
            continue
        path=drop_proof_path(body,site,records[n])
        if path in arrivals:
            choices.setdefault(path,n)
    # More than one departure may enter a common cleanup suffix.
    # Require every real predecessor recursively, never just the last
    # edge or the first sentence about that destructor.
    if not choices:
        return
    proofs=set()
    todo=[end]
    while todo:
        path=todo.pop()
        if path in choices:
            proofs.update(units[choices[path]])
            continue
        prev={(bb,)+path for bb,block in enumerate(body["blocks"])
              if block["real"] and not block["cleanup"] and [path[0],0] in block["targets"]}
        if not path[0] or not prev or not prev.issubset(arrivals):
            return
        todo.extend(sorted(prev))
    if not proofs:
        return
    reason="the only retained field at this open drop on all incoming suffixes"
    for row in (runtime,parent):
        if not row["rule"] and not row["stated"]:
            row.setdefault("steps",[]).extend([[j,reason] for j in sorted(proofs)])
            row.setdefault("chains",[]).append(dict(reason=reason,proofs=sorted(proofs),
                events=[runtime["index"],parent["index"]]))

def destruction_steps(body,site,parent,row,record):
    """Additional paths that need more than an initialized root."""
    e=row["raw"]
    s=parent["raw"]
    f=record["fact"]
    observed=runtime_place(body,e)
    base=s["place"]
    decision=f["decision"]
    if (not observed or not e["glue"] or not s["glue"] or e["cleanup"]
            or row["lane"]!="normal" or parent["lane"]!="normal"):
        return
    if (decision=="Pointee" and f["place"]["id"]==observed and s["tracked"] and
            observed["local"]==base["local"] and not base["projection"] and
            observed["projection"][:1]==["deref"] and observed in s["initialized"] and
            f["flag"]==(observed in s["absent"]) and e.get("pointer") and
            e["place"]["local"]==f["box_pointer"] and
            any(step["op"]=="Box" for step in e["pointer"]["path"])):
        return "destruction of the specific Box contents through its lowered pointer"
    if f["place"]["id"]!=base:
        return
    if decision=="Replacement" and observed==base and s.get("replace") and not f["flag"]:
        # A projection reached through &mut has no own MovePath.
        # The proof is the retained Drop and the next exact store,
        # never an inferred initialization of the referenced object.
        pt=loc(s["normal"])
        before=body["blocks"][s["at"][0]]
        after=[i for i in site[pt] if i["raw"]["k"]=="Assignment"
               and i["lane"]=="normal" and i["raw"]["place"]==base]
        if (not s["tracked"] and base["projection"][:1]==["deref"]
                and body["vars"][base["local"]]["ref"] and f["replacement"]==pt and len(after)==1
                and s["normal"] in before["targets"] and s["normal"][1]==0):
            return "retained drop directly preceding replacement through a reference"
    if decision=="Partial" and s["tracked"] and not f["flag"] and base in s["initialized"]:
        parts=f["parts"]
        skip=parts["skipped"]["id"]
        if (parts["moved"] and parts["retained"]["id"]==observed and skip in s["absent"]
                and skip not in s["initialized"] and observed not in s["absent"] and
                observed["local"]==skip["local"]==base["local"] and
                observed["projection"][:-1]==skip["projection"][:-1]==base["projection"] and
                skip["projection"] and observed["projection"] and observed!=skip):
            return "retained field of a partially moved value"
    if (decision=="Direct" and observed==base and e["place"]!=base and
            s["tracked"] and base in s["initialized"] and f["flag"]==(base in s["absent"])):
        return "destructor through the elaborated pointer of this Box"


def compare(bodies, audit, withheld=()):
    units=sentence_units(audit)
    withheld=set(withheld)
    withheld.update(n for n,r in enumerate(audit["records"]) if
        not r.get("explain") or not r.get("brief") or not r.get("mark")
        or "#extra-" in r["mark"] or ":fn:result" in r["mark"])
    withheld.update(n for n,ids in units.items() if not ids or not withheld.isdisjoint(ids))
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
        if role=="Transport":
            # An incoming arm or one component alone cannot account
            # for the common assignment. Keep each matched contract
            # row, but require an independent statement of the whole
            # store, or a partition proof in movement_components.
            fact=rec["fact"]
            d=fact.get("delivery")
            target=fact.get("to") or {}
            if isinstance(target,dict) and (target.get("Place") or {}).get("components"):
                continue
            if isinstance(d,dict) and (d.get("selection") or d.get("extracted")
                    or d.get("selector") is not None or d.get("components")):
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
    # A wildcard in the closure's explicit argument list is not the
    # compiler-generated environment. Re-read the HIR slot and the
    # normal-return liveness inventory, including every separate exit.
    for n,r in enumerate(audit["records"]):
        if (n in withheld or r["fact"]["kind"]!="Caption" or r["role"]!="closure_frame"
                or r["witness"]!="Point(Before(bb0[0]))"):continue
        label=r["fact"]["label"].get("ClosureInput")
        if not label:continue
        b=indexed[r["body"]]
        p=label["source"]
        l=p["local"]
        v=b["vars"][l]
        if (b["kind"]!="Closure" or not v["arg"] or p["projection"] or l<2
                or v.get("closure_unit" if label.get("unit") else "closure_wild")!=l-1 or label["slot"]!=l-1
                or label["category"]!=("Value" if not v["ref"] else ("SharedRef" if v["immutable_ref"] else "MutRef"))
                or not all((f"receives () as argument {l-1}." if label.get("unit") else f"as argument {l-1}. The _ pattern binds no name.") in t for t in (r["brief"],r["explain"]))):continue
        unused=(label["unused"] and v["ref"] and all("never uses this reference" in t for t in (r["brief"],r["explain"])))
        for items in sites[r["body"]].values():
            for i in items:
                e=i["raw"]
                if e["place"]!=p or i["rule"] or i["stated"]:continue
                if e["k"]=="Parameter" or (unused and e["k"]=="CallerBoundary" and e.get("unused_entry")):
                    i["stated"].append(n)
                if (e["k"]=="DropSite" and e["at"][0]==0 and i["lane"]=="normal" and e["tracked"]
                        and e["drop_live"] and e["glue"] and not e["replace"] and p in e["initialized"]
                        and p not in e["absent"] and (bb:=label.get("released")) is not None
                        and all("Rust drops the argument as the closure exits." in t for t in (r["brief"],r["explain"]))
                        and postdominates(b,e["at"],bb)):
                    matches=[q for q in items if q["raw"]["k"]=="RuntimeDrop" and q["raw"]["place"]==p
                             and q["raw"]["at"]==e["at"] and q["raw"]["runtime"][0]==bb
                             and not q["raw"].get("guard") and q["raw"]["glue"] and not q["raw"]["cleanup"]]
                    if len(matches)==1:
                        cover_rows([i,*matches],[n],units,"closure drops its unbound argument at return")
    # A destructured ABI input isn't the local bound by its
    # pattern. Require an explicit argument receipt and match the
    # independent projected operand and assignment at the same point.
    for n,r in enumerate(audit["records"]):
        if n in withheld:continue
        f=r["fact"]
        if f["kind"]!="Parameter":continue
        if not (part:=f.get("part")):
            p=f["dest"]["id"]
            y=indexed[r["body"]]
            v=y["vars"][p["local"]]
            name=f"parameter {p['local']}"
            if (p["projection"] or not v["arg"] or v.get("names") or y["kind"]=="Closure"
                    or f["dest"]["name"]!=name or r["witness"]!="Point(Before(bb0[0]))"
                    or f"as {name}." not in r["explain"] or name+" receives " not in r["brief"].lower()):continue
            for i in sites[r["body"]]["bb0[0]"]:
                if i["raw"]["k"]=="Parameter" and i["raw"]["place"]==p and not i["rule"] and not i["stated"]:i["stated"].append(n)
            continue
        y=indexed[r["body"]]
        site=sites[r["body"]]
        p=part["source"]
        l=p["local"]
        v=y["vars"][l]
        if ("copied" not in part or y["kind"]=="Closure" or not v["arg"] or v.get("names")
                or not p["projection"] or part["arg"]!=l):continue
        slots=[i for i in site["bb0[0]"] if i["raw"]["k"]=="Parameter" and i["raw"]["place"]==dict(local=l,projection=[])]
        if len(slots)!=1:continue
        reads=[e for e in y["events"] if e["at"] and e["at"][0]==0 and
               r["witness"]==f"Point(At({loc(e['at'])}))" and e["place"]==p and e["k"] in ("Borrow","Move","Copy")]
        if len(reads)!=1:continue
        e=reads[0]
        k=e["k"]
        at=e["at"]
        if any(x["k"]=="Assignment" and x["place"]["local"]==l and x["at"]<at for x in y["events"]):continue
        if k=="Borrow":
            if (not part["borrowed"] or part["copied"] or e["store"]!=f["dest"]["id"]
                    or e["kind"] not in ("Shared","Mut")):continue
        elif (part["borrowed"] or part["copied"]!=(k=="Copy") or e["op"]!="Use"
                or e["copy_type"]!=(k=="Copy") or e["ordinal"]!=0):continue
        items=site[loc(at)]
        if sum(i["raw"]["k"]=="Assignment" and i["raw"]["place"]==f["dest"]["id"] and
                i["raw"]["op"]==("Ref" if k=="Borrow" else "Use") for i in items)!=1:continue
        texts=(r["explain"],r["brief"])
        if k=="Borrow":
            adj="immutable" if e["kind"]=="Shared" else "mutable"
            if all(f" {adj} reference to " in t for t in texts):
                for i in items:
                    if i["raw"]==e and not i["rule"] and not i["stated"]:i["stated"].append(n)
        if k in ("Move","Copy") and all(k+" " in t and f"into {f['dest']['name']}." in t for t in texts):
            for i in items:
                if i["raw"]==e and not i["rule"] and not i["stated"]:i["stated"].append(n)
        c="Value" if not v["ref"] else ("SharedRef" if v["immutable_ref"] else "MutRef")
        if part.get("arrival")==c and all(("The caller passes " in t and f"as argument {l}." in t)
                or f"Argument {l} comes from the caller." in t for t in texts):
            if not slots[0]["rule"] and not slots[0]["stated"]:slots[0]["stated"].append(n)
        if part.get("last_input") and v["ref"] and all("last direct use of the incoming reference" in t.lower() for t in texts):
            for i in items:
                q=i["raw"]
                if (q["k"]=="CallerBoundary" and q["place"]==slots[0]["raw"]["place"]
                        and not q["imaginary"] and q["successor"]==[0,at[1]+1]
                        and not i["rule"] and not i["stated"]):i["stated"].append(n)
    for n,r in enumerate(audit["records"]):
        if n in withheld or not r.get("input_end"):continue
        start,at,to,src,dest,vid,name=r["input_end"]
        f=r["fact"]
        if f["kind"]=="LastUse":
            holder=f["holder"]
            if r["witness"]!=f"Point(At({at}))" or f["definition"]!=start:continue
        elif f["kind"]=="End":
            holder=f["loan"].get("reborrow_through") or f["loan"]["source"]
            if r["witness"]!=f"Edge({at}, {to})":continue
        else:continue
        if (holder["id"]!=dest or holder["name"]!=name or dest["projection"] or not src["projection"]
                or not indexed[r["body"]]["vars"][src["local"]]["arg"]
                or any(f"The immutable borrow created for {name} ends here." not in t
                    for t in (r["explain"],r["brief"]))):continue
        site=sites[r["body"]]
        if sum(e["k"]=="Borrow" and e["kind"]=="Shared" and e["loan"] is None and e["place"]==src
                and e["store"]==dest and e["region"]==vid for e in (i["raw"] for i in site[start]))!=1:continue
        for i in site[at]:
            e=i["raw"]
            if (e["k"]=="LoanEnd" and e["place"]==src and e["loan"] is None and loc(e["issue"])==start
                    and e["region"]==vid and not e["imaginary"] and loc(e["successor"])==to
                    and not i["stated"] and not i["rule"]):i["stated"].append(n)
    # This raw row is the loss of direct liveness of an argument
    # slot. It does not assert that an incoming loan has ended. In
    # particular a parameter can be reassigned before this point.
    # The independent incoming-origin contract remains separate.
    # A last use of the incoming reference is also a last use of
    # the slot if the argument was never replaced. Bind the source,
    # the edge and the ABI loan index independently of debug names.
    for n,r in enumerate(audit["records"]):
        f=r["fact"]
        if n in withheld or f["kind"]!="CallerBoundary" or f["boundary"] not in ("Direct","Leg"):continue
        b=indexed[r["body"]]
        p=f["holder"]["id"]
        l=p["local"]
        args=[j for j,v in enumerate(b["vars"]) if v["arg"] and v["ref"]]
        if (b["kind"]=="Closure" or p["projection"] or l not in args or
                f["slot"]!=len(b["loans"])+args.index(l) or
                not any(t["name"]==f["holder"]["name"] and t["place"]==p for t in b["vars"][l].get("names",[]))
                or any(t["k"] in ("Assignment","CallResult") and t["place"]==p for t in b["events"])):continue
        for pt,items in sites[r["body"]].items():
            for caller in items:
                e=caller["raw"]
                if (e["k"]!="CallerBoundary" or e["place"]!=p or not e.get("successor") or e.get("imaginary")
                        or caller["lane"]!="normal" or r["witness"]!=f"Edge({pt}, {loc(e['successor'])})"):continue
                for peer in items:
                    q=peer["raw"]
                    if q["place"]!=p or q["at"]!=e["at"] or peer["lane"]!="normal":continue
                    if f["boundary"]=="Leg":
                        if (q["k"]!="ReferenceBranch" or q.get("imaginary") or q["successor"]!=e["successor"]
                                or n not in caller["stated"]):continue
                    elif q["k"]!="ReferenceLastUse" or q["also_defines"] or not any(
                        i["raw"]["place"]==p and i["raw"]["k"] in ("Copy","Move") for i in items):continue
                    for row in (caller,peer):
                        if not row["rule"] and n not in row["stated"]:row["stated"].append(n)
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
    # The sweep repeats the entry-dead incoming slot at each Return.
    # Only an exact entry boundary for the incoming reference applies.
    # Subsequent uses of the same binding may concern a replacement.
    for i in events:
        e=i["raw"]
        if e["k"]!="CallerBoundary" or not e.get("unused_entry") or i["rule"] or i["stated"]:continue
        key=i["body"]
        b=indexed[key]
        p=e["place"]
        l=p["local"]
        if p["projection"] or not b["vars"][l]["arg"] or not b["vars"][l]["ref"]:continue
        for n,r in enumerate(audit["records"]):
            if n in withheld or r["body"]!=key:continue
            f=r["fact"]
            if (f["kind"]=="CallerBoundary" and f["holder"]["id"]==p and
                    f["boundary"]==dict(Demand=dict(before=True,during=False,branch=False)) and
                    r["witness"]=="Edge(bb0[0], bb0[1])" and b["blocks"][0]["end"][1]>=1 and
                    "originally passed" in r["explain"] and "incoming reference" in r["brief"]):
                cover_rows([i],[n],units,"incoming reference dead at entry before any use of the replacement")
    # Compare the precise region transition independently from the
    # destructor that retained the borrow during the panic.
    for n,r in enumerate(audit["records"]):
        if n in withheld or not r.get("cleanup_end"):continue
        loan,pt,end=r["cleanup_end"]
        key=r["body"]
        f=r["fact"]
        b=indexed[key]
        if (f["kind"]!="Drop" or f["decision"]!="Unwind" or r["route"]!=[loc(f["exit"]),pt]
                or not all("ends after that drop" in t and loan["source"]["name"] in t
                   for t in [r["brief"],r["explain"]])):continue
        d=[q for q in sites[key][pt] if q["raw"]["k"]=="DropSite" and q["lane"]=="cleanup"
            and q["raw"]["place"]==f["place"]["id"] and loc(q["raw"]["normal"])==end]
        if len(d)!=1 or cleanup_arrival(b,d[0]["raw"]["at"],r,f["block"])!=f["exit"][0]:continue
        for i in sites[key][pt]:
            e=i["raw"]
            if (e["k"]=="LoanEnd" and loan["index"]==e["loan"] and not e["imaginary"]
                    and loc(e["successor"])==end and e["place"]==loan["source"]["id"]
                    and loc(b["loans"][e["loan"]]["at"])==loan["issue"]):
                cover_rows([i],[n],units,"loan ends on successor of the retained cleanup drop")
    # Replay runtime drop decisions independently. A static use at a
    # Drop terminator does not prove that a destructor executes. A drop
    # flag or a variant test is part of the statement, never an excuse
    # to treat a conditional destructor as unconditional.
    # An explicit replacement receipt must name the exact incoming
    # Drop and the only normal predecessor of this particular assignment.
    # Recheck the separately elaborated destructor inventory.
    for n,r in enumerate(audit["records"]):
        if n in withheld or not r.get("refill"):continue
        at,pt,p,group,name=r["refill"]
        b=indexed[r["body"]]
        fact=r["fact"]
        dest=fact.get("dest")
        if fact["kind"]=="Handoff":
            d=fact["delivery"]
            if d["source_side"] or r["delivery"]!=pt:continue
            dest=d["destination"].get("Binding",{}).get("dest")
        elif fact["kind"] not in ("Store","WriteThrough"):continue
        if (not dest or dest["id"]!=p or dest["name"]!=name or dest.get("components")
                or r["witness"]!=f"Point(At({pt}))" or not isinstance(group,list)
                or f"This write runs no destructor for {name}." not in r["explain"]
                or f"No destructor for {name}." not in r["brief"]
                or any(x["at"] is None and not x["cleanup"] for x in b["runtime"])):
            continue
        here=sites[r["body"]]
        stores=[i for i in here[pt] if i["raw"]["k"]=="Assignment" and i["raw"]["place"]==p and i["lane"]=="normal"]
        drops=[i for i in here[at] if i["raw"]["k"]=="DropSite" and i["raw"]["place"]==p and i["lane"]=="normal"]
        if len(stores)!=1 or len(drops)!=1:continue
        old=drops[0]
        e=old["raw"]
        if (not e.get("replace") or not e["glue"] or e.get("drop_origins")!=[]
                or e["normal"]!=stores[0]["raw"]["at"] or e["normal"][1]!=0
                or any(d["at"]==e["at"] and not d["cleanup"] for d in b["runtime"])):
            continue
        if [bb["end"] for bb in b["blocks"] if bb["real"] and not bb["cleanup"]
                and e["normal"] in bb["targets"]]!=[e["at"]]:continue
        if not old["rule"] and not old["stated"]:
            old["stated"].append(n)
    # A projected parameter has no whole binding. Re-check the
    # visible scope dot against the initial pattern operand and
    # independently count all normal lowered destructors there.
    for n,r in enumerate(audit["records"]):
        if n in withheld or not r.get("input_drop"):continue
        f=r["fact"]
        if f["kind"] not in ("CheckedUse","Drop"):continue
        binding,start,what=r["input_drop"]
        b=indexed[r["body"]]
        site=sites[r["body"]]
        root=f["place"]["id"]
        l=root["local"]
        if (not b["vars"][l]["arg"] or root["projection"] or b["kind"]=="Closure"
                or f["place"]["name"]!=f"argument {l}" or r["role"]!="dot" or "go_out_of_scope" not in r["mark"]
                or not any(r["mark"].split("@",1)[0]==label["name"] for label in b["vars"][binding["local"]].get("names",()))):continue
        if not any(i["raw"]["k"]=="Assignment" and i["raw"]["place"]==binding for i in site[start]):continue
        if not any(i["raw"]["k"] in ("Copy","Move","Borrow") and i["raw"]["place"]["local"]==l
                and i["raw"]["place"]["projection"] for i in site[start]):continue
        if len(r["route"])!=1 or r["witness"]!=f"Point(At({r['route'][0]}))":continue
        items=site[r["route"][0]]
        static=[i for i in items if i["raw"]["k"]=="DropSite" and i["raw"]["place"]==root and i["lane"]=="normal"]
        if len(static)!=1:continue
        i=static[0]
        q=i["raw"]
        if not q["glue"] or not q["tracked"] or not q["drop_live"] or q["replace"] or root not in q["initialized"]:continue
        rt=[x for x in b["runtime"] if x["at"]==q["at"] and not x["cleanup"]]
        texts=(r["explain"],r["brief"])
        if f["kind"]=="CheckedUse":
            if rt or what or not f["moves"] or not all("no destructor" in t.lower() or "no drop of" in t.lower() for t in texts):continue
            if q["drop_origins"]!=[] and not all("as a use" in t for t in texts):continue
        elif (len(rt)!=1 or not rt[0]["glue"] or f["decision"]!="Runtime"
                or f["how"] not in ("Whole","Parts") or f["flag"] or f["tests"] or f["cleanup"]
                or f["retained"]!=rt[0]["place"] or f["block"]!=rt[0]["runtime"][0]
                or not what or not all(f"Rust drops {what}." in t for t in texts)):continue
        if not i["rule"] and not i["stated"]:i["stated"].append(n)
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
        # The runtime Drop is retained only for other discriminants.
        # Recheck every target of rustc's own enum dispatch against
        # the exact fixed-variant certificate. Never treat a lack of
        # reachable tag information as evidence of absence.
        gate=e.get("variant_gate")
        if (same and gate and gate["subject"]==base and not e["cleanup"] and not e.get("guard")
                and gate["flag"]>=len(b["vars"]) and postdominates(b,e["at"],gate["switch"])):
            for n,f in candidates:
                if (f["kind"]!="NoPayload" or not f.get("checked") or f.get("boxed") or not f.get("known")
                        or f["subject"]!=base or f["place"]["id"]!=base or f["variant"]
                        or gate["switch"] not in f["blocks"] or block in f["blocks"]):continue
                paths=[x for x in gate["tags"] if x.get("name")==f["known"]]
                if (len(paths)==1 and paths[0]["target"]!=block and
                        any(x["target"]==block for x in gate["tags"]) and
                        not any(x["at"]==e["at"] and x["bb"]==paths[0]["target"] for x in b["runtime_graph"])):
                    cover_rows([parent,i],[n],units,"proved tag bypasses the retained alternative destructor")
        if (not same and not base["projection"] and not e["cleanup"] and e["place"]["local"]==base["local"]
                and e["place"]["projection"] and isinstance(e["place"]["projection"][-1],dict)
                and "subslice" in e["place"]["projection"][-1] and not e["guard"] and
                postdominates(b,e["at"],block)):
            part=e["place"]["projection"][-1]["subslice"]
            paths={}
            for n,f in candidates:
                rec=audit["records"][n]
                proof=rec.get("retained_slice")
                if (not proof or proof["place"]!=e["place"] or proof["guard"] or proof["action"]!="Drop"
                        or proof["block"]!=block or f["kind"]!="Drop" or f["place"]["id"]!=base
                        or part["from_end"] or part["to"]<=part["from"]
                        or not all("Rust drops "+proof["name"]+"." in t for t in (rec["explain"],rec["brief"]))):continue
                path=drop_proof_path(b,parent["raw"],rec)
                if path:paths[path]=n
            ids=every_exit(b,parent["raw"],paths)
            if ids:cover_rows([i],ids,units,"unconditional retained subarray on every exit")
        members={}
        drop_partition(b,parent,i,candidates,audit["records"],units)
        separate_fields(b,parent,i,candidates,audit["records"],units)
        for n,f in candidates:
            if f["kind"]!="Drop" or f["block"]!=block:
                continue
            op=f["decision"]
            # Never let a single exit pay for the runtime drop
            # shared by several exits.
            if op=="Direct" and f.get("exit") and not e["cleanup"]:
                continue
            reason=destruction_steps(b,sites[i["body"]],parent,i,audit["records"][n])
            if reason:
                # A Pointee witness alone cannot cover destruction
                # of the Box allocation itself.
                for row in ((i,) if op=="Pointee" else (parent,i)):
                    if not row["rule"] and not row["stated"]:
                        row.setdefault("steps",[]).append([n,reason])
                        row.setdefault("chains",[]).append(dict(events=[parent["index"],i["index"]],
                            proofs=list(units[n]),reason=reason))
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
            # A lexical destruction at this exact Drop also witnesses
            # the static use of the same initialized place. Never use
            # a destructor for a child, a cleanup edge, or a possible
            # payload to explain a different static root.
            static=parent["raw"]
            if (same and not e["cleanup"] and op in ("Direct","Replacement","Guard","Alongside")
                    and static["tracked"] and static["drop_live"] and base in static["initialized"]
                    and base not in static["absent"] and not parent["rule"] and not parent["stated"]):
                parent.setdefault("steps",[]).append([n,"static use of the exact destructed place"])
                parent.setdefault("chains",[]).append(dict(proofs=list(units[n]),
                    events=[parent["index"],i["index"]],reason="lexical drop at the static use"))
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
    for i in events:
        if i["raw"]["k"]=="DropSite" and not (i["stated"] or i.get("steps") or i["rule"]):
            candidates=destruction[i["body"],loc(i["raw"]["at"])]
            allocation_drop(indexed[i["body"]],i,audit["records"],candidates,units)
    for i in events:
        if i["raw"]["k"]=="DropSite":
            pt=loc(i["raw"]["at"])
            key=i["body"]
            choices=destruction[key,pt]
            if any(audit["records"][j].get("parts") for j,_ in choices):
                projected_destruction(indexed[key],i,sites[key][pt],audit["records"],choices,units)
            if i["lane"]=="cleanup":
                panic_destructor(indexed[key],i,sites[key][pt],audit["records"],choices,units)
            if any("variant_gate" in audit["records"][j] for j,_ in choices):
                gated_variant(indexed[key],i,sites[key][pt],audit["records"],choices,units)
            if any("dispatch" in audit["records"][j] for j,_ in choices):
                projected_tag(indexed[key],i,sites[key][pt],audit["records"],choices,units)
            if choices and not (i["stated"] or i.get("steps") or i["rule"]):
                complete_destruction(indexed[key],i,sites[key][pt],audit["records"],choices,units)
                if any(f["kind"]=="CheckedUse" for _,f in choices):
                    checked_empty(indexed[key],i,choices,audit["records"],units)
    movement_components(indexed,events,audit,withheld,units)
    for i in events:
        if not (i["stated"] or i.get("steps") or i["rule"]):
            bd = i["body"]
            if unnamed_value(indexed[bd],i,sites[bd][loc(i["raw"]["at"])]):
                i["rule"] = "C9"
                i["detail"] = "unnamed ends, no drop glue, reference, pointer or unresolved type"
            elif i.get("extension"):
                i["rule"], i["detail"] = i["extension"]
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
                    if i.get("steps") and not (i["stated"] or i["rule"]):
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
    keys = "all absent C1 C2 C3 C4 C5 C6 C7 C8 new stated carved missing cleanup-uncovered C1-total C2-total C3-total C4-total C5-total C6-total C7-total C8-total C9 C9-total C10 C10-total verified-step unlinked".split()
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
