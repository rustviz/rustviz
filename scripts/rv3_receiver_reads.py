"""Check receiver explanations against MIR and the visible call chain.

The reader gets only rustc's inputs, the HIR spans and actual pointer
targets. A method on a temporary needs an unbroken chain of definitions.
"""
import re
from rv3_arguments import sole
from rv3_calls import call
from rv3_borrows import erased, issued
from rv3_contact import column, on_site, qualifier, ref_kind, resolved_use
from rv3_inventory import region_points
from rv3_link_issuance import reference
from rv3_link_phases import reservation, input_call
from rv3_observe import Body, only, pointer_targets, quote
from rv3_receivers import origin
from rv3_results import nested
from rv3_transfers import noncopy


def compact_iterator(b):
    """A mutable iterator borrow ending on return from next, before
    another method moves its result and hands out a mutable reference."""
    for i in b.kind["Reservation"]:
        loan=b.events[i]
        source=loan["place"]
        if source["projection"] or loan["kind"]!="Mut { kind: TwoPhaseBorrow }":
            continue
        phase=reservation(b,i)
        if not phase or not phase.method() or phase.end is None:
            continue
        use=phase.invoke
        maker=b.definition(i)
        if (maker is None or b.events[maker]["k"]!="CallResult" or not use.argument(0)
                or use.function!="next" or use.block.get("lang")!="IteratorNext"
                or b.events[maker]["place"]!=source or b.site(maker)["macros"]
                or b.site(i)["span"]!=b.site(maker)["span"]
                or list(use.argument(0)[:2])!=b.site(i)["span"]):
            continue
        def typename(s):
            return s.partition("<")[0].split("::")[-1]
        ty=typename(b.v[source["local"]]["ty"])
        if not ty.isidentifier() or ty!=typename(b.events[maker]["type"]):
            continue
        moved=sole(b,use.result,{"Move"})
        if moved is None or not noncopy(b.events[moved]) or b.definition(moved)!=use.result:
            continue
        outer=call(b,moved)
        if (not outer or not outer.written or outer.written[-1]!="method"
                or not outer.block.get("method") or outer.block.get("call_source")!="Normal"
                or outer.target()!=outer.function or not outer.argument(0)
                or outer.args.get(1)!=moved or outer.site["macros"]
                or list(outer.argument(0)[:2])!=use.site["span"]
                or outer.block["arguments"][0]["span"]!=use.site["span"]
                or not any(q[:5]==(1,use.result,moved,"next",False) for q in nested(b,outer))):
            continue
        dest=b.events[outer.result]["place"]
        l=dest["local"]
        if (dest["projection"] or ref_kind(b.v[l])!="mutable" or b.v[l]["copy_type"]
                or not all(re.match(r"&(?:'[^ ]+ )?mut ",ty) for ty in
                           (b.v[l]["ty"],b.events[outer.result]["type"]))):
            continue
        ids=[maker,*phase.cuts(),phase.end,use.result,moved,outer.result]
        for target in b.overlays[1,l]:
            m=target.m
            label=column(b,l,m,1)
            if (not label or not m.hit or m.role!="arrow" or m.line!=m.end
                    or m.symbols[0]!=outer.function or m.symbols[1].split("@")[0]!=label
                    or not origin(b,outer,m) or not all(on_site(b,j,m) for j in ids)):
                continue
            pair=[quote(f"next borrows {ty} mutably until returning."),
                  quote(f"Move next’s result into {outer.function} for {label}’s mutable reference.")]
            proof=target.match(pair,pair,context=qualifier(b,outer.result,distinguish=True))
            if proof:
                yield target.target,b.body,ids


def reference_source(b, assignment):
    """Walk *definitions* of an unchanged mutable reference back to
    its named owner. A reference from outside this function proves
    a change of slot, but does not give the referent a source name."""
    via=[]
    while assignment not in via:
        item=b.events[assignment]
        if item["k"]!="Assignment" or item["place"]["projection"]:
            return
        slot=item["place"]["local"]
        if (ref_kind(b.v[slot])!="mutable" or b.v[slot]["copy_type"]
                or erased(item["type"])!=b.v[slot]["ty"]):
            return
        via.append(assignment)
        if item["op"]=="Use":
            moved=only(b.peers(item["at"],{"Move","Copy"}))
            if moved is None:
                return
            op=b.events[moved]
            if (not noncopy(op) or op["op"]!="Use" or op["ordinal"]!=0
                    or op["place"]["projection"] or erased(op["type"])!=b.v[slot]["ty"]):
                return
            via.append(moved)
            root=op["place"]["local"]
            if b.v[root]["arg"] and ref_kind(b.v[root])=="mutable":
                if (b.defs[root] or not resolved_use(b,root,b.site(moved)["span"],True)
                        or erased(op["type"])!=b.v[root]["ty"]):
                    return
                return None,via
            assignment=b.definition(moved)
            if assignment is None:
                return
            continue
        issue=issued(b,assignment)
        if issue is None or b.events[issue]["kind"]!="Mut { kind: Default }":
            return
        via.append(issue)
        p=b.events[issue]["place"]
        local=p["local"]
        if not p["projection"]:
            owner=b.root(local)
            if (not owner or b.v[local]["ref"] or b.v[slot]["ty"]!="&mut "+b.v[local]["ty"]
                    or not resolved_use(b,local,b.site(issue)["span"],False)):
                return
            return (local,owner),via
        if (p["projection"]!=["deref"] or ref_kind(b.v[local])!="mutable"
                or b.v[slot]["ty"]!=b.v[local]["ty"]):
            return
        if b.v[local]["arg"] and not b.defs[local] and resolved_use(b,local,b.site(issue)["span"],True):
            return None,via
        if not b.scratch(local):
            return
        assignment=only(w for w in b.defs[local] if b.reaches(w,issue))
        if assignment is None:
            return


def changed_holder(b,i):
    """Two uses of *q, separated by an assignment to q. Prove that
    the outer invocation still moves the saved temporary, and that
    the nested invocation supplies the second input of that call."""
    q=b.events[i]
    l=q["place"]["local"]
    if (q["k"]!="Reservation" or q["place"]["projection"]!=["deref"]
            or not b.root(l) or ref_kind(b.v[l])!="mutable"
            or q["kind"]!="Mut { kind: TwoPhaseBorrow }"):
        return
    phase=reservation(b,i)
    if not phase or not phase.method() or phase.end is not None:
        return
    outer=phase.invoke
    if (set(outer.args)!={1,2} or outer.args[1]!=phase.move or not outer.argument(1)
            or not resolved_use(b,l,b.site(i)["span"],True)):
        return
    operand=outer.args[2]
    arg=b.events[operand]
    result=b.definition(operand)
    if (result is None or arg["k"]!="Move" or arg["ordinal"]!=2 or arg["op"]!="Call"
            or not arg["move_out"] or b.events[result]["k"]!="CallResult"
            or arg["type"]!=b.events[result]["type"]):
        return
    sub=call(b,result)
    if not sub or set(sub.args)!={1}:
        return
    moved=sub.args[1]
    assignment=b.definition(moved)
    read=issued(b,assignment) if assignment is not None else None
    if (read is None or b.events[read]["place"]!=q["place"]
            or not resolved_use(b,l,b.site(read)["span"],True)
            or b.events[read]["kind"]!="Shared" or reference(b,read)!=assignment
            or not b.events[assignment]["auto_ref"] or b.events[moved]["k"]!="Move"
            or not b.events[moved]["copy_type"] or not b.events[moved]["move_out"]
            or not input_call(b,assignment,moved) or not sub.block.get("method")
            or sub.target()!=sub.function or sub.written[-1]!="method"):
        return
    block,start=q["at"]
    _,mid=b.events[read]["at"]
    stop=b.events[phase.activate]["at"]
    after=b.events[result]["successor"]
    if (b.events[read]["at"][0]!=block or b.events[result]["at"]!=b.blocks[block]["end"]
            or not after or after!=[stop[0],0]
            or b.pred.get(tuple(after))!={tuple(b.events[result]["at"])}
            or not start<mid<b.blocks[block]["end"][1]):
        return
    where=only(j for j in b.defs[l] if b.reaches(j,read))
    prior=only(j for j in b.defs[l] if b.reaches(j,i))
    if prior is None or where is None or prior==where:
        return
    store=b.events[where]
    k,w=store["at"]
    a,z=outer.argument(1)[:2]
    lo,hi=b.site(where)["span"]
    x,y=sub.site["span"]
    if (k!=block or not start<w<mid or not a<=lo<hi<=x<y<=z
            or b.site(where)["macros"] or not resolved_use(b,l,[lo,hi],False)):
        return
    old=reference_source(b,prior)
    new=reference_source(b,where)
    if not old or not new:
        return
    end=only(n for n in b.peers(store["at"],"LoanEnd",q["place"])
             if b.events[n]["loan"]==q["loan"])
    if (end is None or b.events[end]["imaginary"] or b.events[end]["successor"]!=[block,w+1]
            or [[block,w+1],q["loan"]] in b.raw["region_exits"]):
        return
    # The kill is at the write. The inferred region, as opposed to
    # the loan tracked through the holder, still reaches activation.
    path={(block,n) for n in range(start,b.blocks[block]["end"][1]+1)}
    path.update((stop[0],n) for n in range(stop[1]+1))
    points=region_points(b.raw["indexed"].get(str(q["region"]),""))
    if not path.issubset(points) or any(tuple(pt) in path and num==q["loan"]
                                         for pt,num in b.raw["region_exits"]):
        return
    ids=[*phase.cuts(),end]
    evidence=[*old[1],*new[1],read,assignment,moved,result,operand]
    last=[]
    for n in (i,read):
        pos=only(b.peers(b.events[n]["at"],"ReferenceLastUse",dict(local=l,projection=[])))
        if pos is not None and b.events[pos]["also_defines"]:
            return
        last.append(pos)
    return l,outer.function,sub.function,old[0],new[0],ids,last,evidence


def saved_reading(b, proof, target):
    l,method,inner,first,second,ids,last,evidence=proof
    m=target.m
    name=b.root(l)
    if (m.role not in ("dot","call") or not m.hit or m.line!=m.end or m.lane
            or m.endpoints!=(m.handle,None) or column(b,l,m)!=name
            or not all(on_site(b,n,m) for n in [*ids,*last] if n is not None)):
        return
    expr=f"{name}.{inner}()"
    if first and second and first[0]!=second[0] and first[1]!=second[1]:
        a,c=first[1],second[1]
        reserve=([f"Rust reborrows {a} mutably for {method} before {name} changes.",
                  f"{expr} then borrows {c} immutably through {name}."],
                 [f"{method} uses a mutable reborrow of {a}.",
                  f"After {name} changes, {expr} borrows {c} immutably."])
    else:
        after=f"{expr} borrows immutably through the new {name}."
        reserve=([f"Rust reborrows through {name} mutably for {method} before {name} changes.",after],
                 [f"Mutable reborrow for {method} before {name} changes.",after])
    items=[reserve,
           ([f"Reassigning {name} ends tracking of this loan through the old reference.",
             "The reborrow’s lifetime continues."],
            [f"Tracking through the old {name} ends.","The reborrow’s lifetime continues."]),
           ([f"{method} uses the mutable reference prepared earlier from *{name}."],
            [f"{method} uses the earlier mutable reference from *{name}."])]
    if last[0] is not None:
        items.append(([f"The reborrow for {method} is the last direct use of the old reference in {name}."],
                      [f"Last direct use of the old reference in {name} for {method}."]))
    if last[1] is not None:
        items.append(([f"{expr} is the last direct use of the new reference in {name}."],
                      [f"Last direct use of the new reference in {name} by {expr}."]))
    receipts=[]
    for pair in items:
        for seq,part in zip(target.words,pair,strict=True):
            if any(seq.count(("",s))!=1 for s in part):
                return
        cite=target.match(*([quote(s) for s in part] for part in pair),
                          context=lambda m,seq,i,k:all(not p for p,s in seq[i:i+k]))
        if not cite:
            return
        receipts.append(cite)
    # Do not accept an extra, contradicted version on the same pointer.
    for seq,style in zip(target.words,(0,1),strict=True):
        seen={p for _,*spans in receipts for i,w in [spans[style]] for p in range(i,i+w)}
        if any(k not in seen and (saved_form.search(s) or " can read *"+name+" because " in s)
               for k,(_,s) in enumerate(seq)):
            return
    return receipts


saved_form=re.compile(r"\bfor \w+ before \w+ changes\.|\bAfter \w+ changes, \w+\.\w+\("
                      r"|\bborrows immutably through the new \w+\."
                      r"|\blast direct use of the (?:old|new) reference in \w+\b",re.I)


def saved_limits(b, observed=None):
    for i in b.kind["Reservation"]:
        proof=changed_holder(b,i)
        if not proof:
            continue
        l,_,_,_,_,ids,last,evidence=proof
        for t in b.participants[l]:
            cites=saved_reading(b,proof,t)
            if cites and t.m.role=="dot":
                # LoanEnd has a separate reader. The kill is a premise
                # here, so a new proof cannot mask that end's own test.
                *steps,kill=ids
                b.record([*steps,*last],cites,"reassigned receiver",via=[*evidence,kill])
            if observed is not None:
                if (t.m.role in ("dot","call") and on_site(b,i,t.m)
                        and any(" can read *"+b.root(l)+" because " in w for w in t.m.words)):
                    b.d.flag(t.m,"reassigned receiver","nested read attributed to old receiver")
                if cites:
                    observed.setdefault(t.target,[]).append((b.body,ids))


def inspect_saved(d):
    pending={i for i,m in enumerate(d.marks) if any(saved_form.search(w) for w in m.words)}
    if not pending and not any(" can read *" in w for m in d.marks for w in m.words):
        return
    targets=list(pointer_targets(d))
    found={}
    for raw in d.bodies.values():
        saved_limits(Body(d,raw,targets),found)
    for i in sorted(pending):
        if only(found.get(i,())) is None:
            d.flag(d.marks[i],"reassigned receiver","unconfirmed holder change or last use")
        else:
            d.stats["reassigned receiver"]+=1


def inspect(d):
    inspect_saved(d)
    from rv3_receiver_order import inspect as inspect_order
    inspect_order(d)
    pending={i for i,m in enumerate(d.marks)
             if any(" mutably until returning." in s or
                    "Move next’s result into " in s and "’s mutable reference." in s
                    for s in m.words)}
    if not pending:
        return
    targets=list(pointer_targets(d))
    found={}
    for raw in d.bodies.values():
        for i,body,ids in compact_iterator(Body(d,raw,targets)):
            found.setdefault(i,[]).append((body,ids))
    for i in sorted(pending):
        if only(found.get(i,())) is None:
            d.flag(d.marks[i],"iterator result","unconfirmed receiver or transfer")
        else:
            d.stats["recipient after iterator return"]+=1
