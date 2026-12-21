"""Read a temporary receipt and the method borrowing exactly that result."""
from rv3_arguments import sole, targets
from rv3_borrows import edge_matches, issue_store, macro_call
from rv3_calls import call, logo
from rv3_contact import column, on_site, qualifier, ref_kind
from rv3_observe import Body, LEND, only, pointer_targets, quote
from rv3_results import result_names


def origin(b,c,m):
    if not c.written:
        return False
    target = m.endpoints[0]
    if target is None:
        return any(t.m.endpoints==m.endpoints and t.m.symbols==m.symbols and t.m.lane==m.lane
                   and logo(c,t.m) for t in b.lines[m.line])
    # A boxed FnOnce can supply the result. In this case the code
    # panel links to the local, and MIR moves it into the receiver.
    source = b.binding(m,target)
    if (not source or b.events[c.result].get("callable")!="FnOnce" or 1 not in c.args
            or c.written[6:8] not in b.d.tokens[target] or c.target()!=source.name
            or b.events[c.args[1]]["k"]!="Move"):
        return False
    slot = b.definition(c.args[1])
    if slot is None or b.events[slot]["op"]!="Use" or sole(b,slot)!=c.args[1]:
        return False
    moved = only(b.peers(b.events[slot]["at"],"Move",dict(local=source.local,projection=[])))
    use = only(u for u in b.d.hir["use"] if u[4]==b.owner and u[:2]==c.written[6:8])
    return (moved is not None and b.events[moved]["move_out"] and use
            and use[5:7]==(source.start,source.stop) and source.body==b.body)


def method_result(b,maker,use,indices):
    """The arrow receives a method result, its input has no column."""
    if (not maker.written or maker.target() not in maker.names()
            or maker.block.get("call_source")!="Normal"
            or b.events[use.result]["place"]["projection"]):
        return
    l=b.events[use.result]["place"]["local"]
    if b.v[l]["ref"]:
        return
    method=use.target()
    for t in b.overlays[1,l]:
        m=t.m
        if (m.role!="arrow" or m.line!=m.end or m.endpoints[1] not in b.d.temp_bindings
                or not origin(b,use,m) or m.symbols[0]!=method or not on_site(b,use.result,m)
                or not all(on_site(b,i,m) for i in indices)):
            continue
        loan=quote(f"{method} borrows {maker.target()}’s result immutably for the call.")
        hit=t.match([loan,quote(f"This temporary receives the value returned by {method}.")],
                    [loan,quote(f"This temporary holds {method}’s result.")],context=qualifier(b,use.result))
        if hit:
            b.record([*indices,use.result],[hit],"method borrows a preceding result until return")


def iterator_loan(b,maker,method="next"):
    """Name the ADT in rustc's type, even if a method returns a different name."""
    v=b.events[maker.result]
    ty=v["type"].partition("<")[0].split("::")[-1]
    local=b.v[v["place"]["local"]]
    if ty!=local["ty"].partition("<")[0].split("::")[-1]:
        return
    label="the "+ty if ty.isidentifier() else maker.target()+"’s"
    return quote(method+" borrows "+label+" iterator mutably until it returns.")


def iterator_receipt(b,maker,use,indices,outer,moved):
    """The iterator loan ends before the named binding is initialized."""
    from rv3_results import nested
    method=use.function
    pos=only(x for x in nested(b,outer) if x[:4]==(1,use.result,moved,method))
    if (pos is None or outer.target()!=outer.function or not outer.block.get("method")
            or outer.block.get("call_source")!="Normal" or outer.written[2]!=outer.written[3]
            or b.events[outer.result]["place"]["projection"]):
        return
    verb,act=("passed to","pass") if pos[4] else ("moved into","move")
    l=b.events[outer.result]["place"]["local"]
    kind=ref_kind(b.v[l])
    what=kind+" reference" if kind else "return value"
    fn=outer.target()
    ids=[*indices,use.result,moved,outer.result]
    for t in b.overlays[1,l]:
        m=t.m
        label=column(b,l,m,1)
        if (m.role!="arrow" or m.line!=m.end or not label or m.symbols[0]!=fn or m.symbols[1].split("@")[0]!=label
                or not origin(b,outer,m) or not all(on_site(b,i,m) for i in ids)):
            continue
        loan=iterator_loan(b,maker,method)
        if not loan:
            return
        hit=t.match([loan,
                     quote(f"{label} receives {fn}’s {what}, with {method}’s result {verb} {fn}.")],
                    [loan,
                     quote(f"{label} gets {fn}’s result ({act} {method}’s result to {fn}).")],
                    context=qualifier(b,outer.result))
        if hit:
            yield ids,hit


def iterator_chain(b,maker,use,indices):
    """The outer function glyph can carry the whole iterator chain."""
    if (use.block.get("lang")!="IteratorNext" or use.function!="next"
            or not maker.written or maker.target() not in maker.names()):
        return
    moved=sole(b,use.result,{"Move","Copy"})
    if moved is None or b.definition(moved)!=use.result:
        return
    outer=call(b,moved)
    if (not outer or not outer.written or outer.written[-1]!="method"
            or outer.args.get(1)!=moved or not outer.argument(0)
            or outer.block["arguments"][0]["span"]!=use.site["span"]
            or list(outer.argument(0)[:2])!=use.site["span"]):
        return
    from rv3_transfers import noncopy
    item=b.events[moved]
    if noncopy(item):
        action,brief = "The result of next moves to ","Move from next’s result to "
    elif item["copy_type"] and item["k"]=="Move":
        action,brief = "The result of next goes to ","next’s result goes to "
    else:
        return
    for ids,hit in iterator_receipt(b,maker,use,indices,outer,moved):
        b.record(ids,[hit],"iterator borrowed by next before named receipt")
    loan=iterator_loan(b,maker)
    if not loan:
        return
    for t in b.lines[outer.written[8]]:
        if not logo(outer,t.m) or not on_site(b,maker.result,t.m) or not on_site(b,use.result,t.m):
            continue
        for label,_,_ in targets(b,outer,1,use.result):
            hit=t.match([loan,quote(action+label+".")],
                        [loan,quote(brief+label+".")],context=qualifier(b,use.result))
            if hit:
                via=[outer.result]
                # A reborrow of unwrap's returned reference may feed
                # the named destination of this glyph. Check that
                # exact relationship without crediting the reborrow.
                dest=b.binding(t.m,t.m.endpoints[1])
                if dest and dest.body==b.body and dest.local!=b.events[outer.result]["place"]["local"]:
                    ref=sole(b,outer.result,{"Borrow"})
                    if ref is None:
                        continue
                    issue=b.events[ref]
                    store=issue_store(b,ref)
                    if (store is None or issue["store"]!={"local":dest.local,"projection":[]}
                            or issue["place"]["projection"]!=["deref"]
                            or issue["kind"]!="Shared" or not b.v[dest.local]["immutable_ref"]
                            or not b.v[issue["place"]["local"]]["immutable_ref"]
                            or b.site(ref)["span"]!=outer.site["span"]
                            or not on_site(b,ref,t.m)):
                        continue
                    via.extend([ref,store])
                b.record([*indices,use.result,moved],[hit],"iterator receiver of next until return",
                         via=via,unbound="fn")


def reference_argument(b,i,n,store):
    """A written & or &mut followed by a borrow of the referent."""
    from rv3_assertions import condition
    loan=b.events[n]
    parent=b.site(n)["span"]
    start,stop=b.site(i)["span"]
    if (loan["k"]!="Borrow" or not parent[0]<start<stop<=parent[1]
            or not only(a for a in b.d.hir["address"] if a[4]==b.owner and list(a[:2])==parent)):
        return
    r=sole(b,store,LEND)
    if r is None or b.site(r)["span"]!=parent:
        return
    second=b.events[r]
    local=loan["store"]["local"]
    if second["place"]!=dict(local=local,projection=["deref"]):
        return
    value=issue_store(b,r)
    if value is None:
        return
    moved=sole(b,value,{"Move"})
    if moved is None or b.definition(moved)!=value:
        return
    maker,callee=call(b,i),call(b,moved)
    if (not maker or not callee or not callee.written or callee.written[-1]!="call"
            or callee.block.get("call_source")!="Normal" or callee.args!={1:moved}
            or len(callee.block["arguments"])!=1 or callee.block["arguments"][0]["span"]!=parent
            or not callee.argument(0) or list(callee.argument(0)[:2])!=parent
            or maker.site["macros"] or callee.site["macros"]):
        return
    first_end=only(j for j in b.kind["LoanEnd"] if edge_matches(b,n,j))
    last_end=only(j for j in b.kind["LoanEnd"] if edge_matches(b,r,j))
    if first_end is None or last_end is None:
        return
    end=b.events[first_end]
    if any(b.events[last_end][k]!=end[k] for k in ("at","successor")):
        return
    name=callee.function
    if name not in callee.names():
        return
    result=b.events[callee.result]
    if end["at"]==result["at"] and end["successor"]==result["successor"]:
        until,duration=f"{name} returns.","for the call."
    else:
        mac=macro_call(b,first_end)
        x,z=callee.site["span"]
        if (not mac or mac[1] not in ("assert_eq","assert_ne") or not mac[2][0]<=x<z<=mac[2][1]
                or not b.reaches(callee.result,first_end)
                or any(condition(b,k,mac)!="both" for k in (first_end,last_end))):
            return
        until,duration=f"{mac[1]}! succeeds.",f"until {mac[1]}! succeeds."
    phases=[]
    if (loan["kind"]=="Shared" and second["k"]=="Borrow"
            and second["kind"]=="Shared" and second["loan"] is None):
        reference,how="an immutable","immutably"
    elif (loan["kind"]=="Mut { kind: Default }" and second["k"]=="Reservation"
          and second["kind"]=="Mut { kind: TwoPhaseBorrow }" and second["loan"] is not None):
        phases=[j for j in b.kind["Activation"] if b.events[j]["loan"]==second["loan"]]
        if (len(phases)!=1 or b.events[phases[0]]["place"]!=second["place"]
                or b.events[phases[0]]["at"]!=result["at"]
                or b.raw["loans"][second["loan"]].get("activate")!=result["at"]):
            return
        reference,how="a mutable","mutably"
    else:
        return
    for t in b.overlays[1,loan["place"]["local"]]:
        m=t.m
        if (m.role!="arrow" or m.end!=m.line or m.endpoints[1] not in b.d.temp_bindings
                or not origin(b,maker,m) or not all(on_site(b,x,m) for x in (i,n,r,moved,first_end))):
            continue
        for source in result_names(b,maker):
            full="[Tt]his temporary receives the value returned by "+quote(source+".")
            brief="[Tt]his temporary holds "+quote(source+"’s result.")
            hit=t.match([full,quote(f"{name} receives {reference} reference to this temporary."),
                         quote("This borrow ends when "+until)],
                        [brief,quote(f"{name} borrows it {how} {duration}")],context=qualifier(b,i))
            if hit:
                # The compiler's adjustment of the unnamed reference
                # is a premise. The displayed effect is the written &.
                b.record([i,n,store,first_end],[hit],"explicit borrow of temporary argument",
                         via=[r,value,*phases,moved,callee.result,last_end])
                break


def assertion_message(b, maker, use):
    """The receiver is inside a student-written assertion message.
    Follow the false edge through both calls to the same diverging
    assertion reporter. A call on the successful path doesn't count.
    """
    from rv3_inventory import loc
    from rv3_panic_paths import reporter
    from rv3_paths import outcomes

    start = b.events[maker.result]["at"][0]
    end = b.events[use.result]["at"][0]
    if not maker.written or not use.written or start == end:
        return False
    matches = []
    for kind, value, test, leg, _ in outcomes(b, start):
        if kind != "bool" or value or len(b.blocks[test]["targets"]) != 2:
            continue
        site = b.sites[loc(b.blocks[test]["end"])]
        if site["macros"]:
            continue
        chain = []
        k = leg
        while k not in chain:
            block = b.blocks[k]
            if not block["real"] or block["cleanup"] or block.get("switch"):
                break
            chain.append(k)
            if block.get("failure_macro") == "assert_macro":
                span = reporter(b.raw, block)
                if not span or start not in chain or end not in chain or chain.index(start) >= chain.index(end):
                    break
                a, z = span
                lo, hi = site["span"]
                x, y = maker.written[:2]
                left, right = use.written[:2]
                if (a < lo < hi <= x == left < y < right <= z
                        and any(q[4] == b.owner and q[:2] == q[7:9] == q[11:13] == span
                                and q[-1] == "if" for q in b.d.hir["leg"])):
                    matches.append((test, leg, k))
                break
            targets = [(s, j) for s, j in block["targets"] if not b.blocks[s]["cleanup"]]
            if len(targets) != 1 or targets[0][1] != 0:
                break
            k = targets[0][0]
    return len(matches) == 1


def written_temporary(b,maker):
    """Identify one result when multiple unnamed values die on the
    same line. A token-linked call produces this one. Every competing
    slot has to be a different, independently identified value.
    """
    from rv3_surfaces import written_result
    d=b.d
    place=b.events[maker.result]["place"]
    l=place["local"]
    if place["projection"] or not b.scratch(l) or not maker.written or maker.site["macros"]:
        return
    for t in b.lines[maker.written[2]]:
        m=t.m
        if (m.role!="arrow" or not m.hit or m.lane or m.endpoints[0] or not m.endpoints[1]
                or m.line!=m.end or m.symbols[0]!=maker.target()):
            continue
        h=m.endpoints[1]
        choices=d.temp_options[h]
        if (h in d.temp_bindings or len(choices)<2 or (b.body,l) not in choices
                or not written_result(d,m,b.body,l) or d.columns[h]!=m.symbols[1]
                or only(v for v in d.marks if v.role=="arrow" and v.endpoints[1]==h)!=m):
            continue
        # The competing assignment must store an already existing
        # distinct operand. A second possible call result is unresolved.
        def earlier(body,other):
            if b.body!=body or not b.scratch(other):
                return False
            j=only(b.defs[other])
            if j is None or b.events[j]["k"]!="Assignment" or b.events[j]["op"]!="Use":
                return False
            moved=only(b.peers(b.events[j]["at"],"Move"))
            return (moved is not None and b.events[moved]["move_out"]
                    and b.v[b.events[moved]["place"]["local"]]["arg"]
                    and not b.events[moved]["place"]["projection"]
                    and b.site(j)["span"][1]<=maker.site["span"][0])
        if not all(earlier(*key) for key in choices if key!=(b.body,l)):
            continue
        dot=only(x for x in d.marks if x.handle==h and x.role=="dot" and x.hit)
        if (dot and not dot.lane and dot.line==dot.end==m.line and dot.endpoints==(h,None)
                and dot.symbols[0]==m.symbols[1]):
            yield t


def receivers(b, assertion_hits=None, unresolved=None):
    previous=any("’s result immutably for the call." in s for t in b.target for s in t.m.words)
    reserved={b.events[n]["place"]["local"] for n in b.kind["Reservation"]}
    for i in b.kind["CallResult"]:
        l = b.events[i]["place"]["local"]
        extra=[]
        if unresolved is not None and not b.overlays[1,l] and (source:=call(b,i)):
            extra=list(written_temporary(b,source))
        if (not b.overlays[1,l] and l not in reserved and not previous and not extra) or b.v[l]["ref"]:
            continue
        n = sole(b,i,LEND)
        if n is None or b.definition(n)!=i:
            continue
        loan = b.events[n]
        store = issue_store(b,n)
        if store is None or loan["loan"] is None:
            continue
        if b.site(i)["span"]!=b.site(n)["span"]:
            reference_argument(b,i,n,store)
            continue
        arg = sole(b,store,{"Move"})
        if arg is None or b.definition(arg)!=store:
            continue
        maker, use = call(b,i), call(b,arg)
        if (not maker or not use or not use.written or use.written[-1]!="method"
                or not use.block.get("method") or use.block.get("call_source")!="Normal"
                or use.args.get(1)!=arg or use.target()!=use.function
                or not use.argument(0) or list(use.argument(0)[:2])!=maker.site["span"]
                or use.block["arguments"][0]["span"]!=maker.site["span"]
                or use.written[2]!=use.written[3] or maker.site["macros"] or use.site["macros"]):
            continue
        exit = b.events[use.result]
        end = only(j for j in b.peers(exit["at"],"LoanEnd",loan["place"])
                   if b.events[j]["successor"]==exit["successor"] and edge_matches(b,n,j))
        if end is None:
            continue
        method = use.function
        record = b.raw["loans"][loan["loan"]]
        phases = [j for j in b.kind["Activation"] if b.events[j]["loan"]==loan["loan"]]
        if (loan["k"]=="Reservation" and loan["kind"]=="Mut { kind: TwoPhaseBorrow }"
                and record.get("activate")==exit["at"] and len(phases)==1
                and b.events[phases[0]]["at"]==exit["at"] and b.events[phases[0]]["place"]==loan["place"]):
            full = [f"{method} borrows this temporary mutably until the call returns."]
            short = [f"{method} borrows it mutably for the call."]
        elif loan["k"]=="Borrow" and loan["kind"]=="Shared" and not record.get("activate") and not phases:
            full = [f"{method} borrows this temporary immutably until the call returns."]
            short = [f"{method} borrows it immutably for the call."]
        else:
            continue
        indices = [i,n,store,*phases,arg,end]
        if phases:
            iterator_chain(b,maker,use,indices)
        elif previous:
            method_result(b,maker,use,indices)
        for t in [*b.overlays[1,l],*extra]:
            m = t.m
            if (m.role!="arrow" or m.end!=m.line or not origin(b,maker,m)
                    or (m.endpoints[1] not in b.d.temp_bindings and t not in extra) or not on_site(b,i,m)
                    or not on_site(b,n,m) or not on_site(b,arg,m)):
                continue
            for fn in result_names(b,maker):
                if m.symbols[0] not in maker.names():
                    continue
                brief = "[Tt]his temporary holds "+quote(fn+"’s result.")
                explain = brief if phases else "[Tt]his temporary receives the value returned by "+quote(fn+".")
                hit = t.match([explain,*map(quote,full)],[brief,*map(quote,short)],context=qualifier(b,i))
                if t in extra:
                    if hit and not phases and all(len(seq)==2 for seq in t.words):
                        unresolved.setdefault(t.target,[]).append((b.body,indices,use.result))
                        break
                    continue
                if hit:
                    b.record(indices,[hit],
                             "method borrows the temporary until return",via=[use.result])
                    break
                if assertion_hits is None or phases or not b.d.on_branch(m):
                    continue
                # This check is only for the truth screen. It establishes
                # neither additional operation links nor a loan duration
                # beyond the return edge proved above.
                def message(_, seq, start, width):
                    return (start == 0 and len(seq) == width == 2
                            and seq[0][0] == "If this assert! fails, " and not seq[1][0])
                if (t.match([explain,*map(quote,full)],[brief,*map(quote,short)],context=message)
                        and assertion_message(b, maker, use)):
                    assertion_hits.setdefault(t.target, []).append((b.body, i, n, end, use.result))
                    break


def inspect(d):
    # Trigger on either style. A changed name, path or call limit
    # must invalidate the entire conclusion, including its placement.
    needles = (" borrows this temporary immutably until", " borrows it immutably for the call.",
               " borrows this temporary mutably until", " iterator mutably until it returns.",
               "’s result immutably for the call.", " receives a mutable reference to this temporary.",
               " receives an immutable reference to this temporary.", " borrows it mutably for the call.",
               " borrows it mutably until assert_", " borrows it immutably until assert_")
    claims = {i for i,m in enumerate(d.marks)
              if any(key in s for s in m.words for key in needles)}
    if not claims:
        return
    targets = list(pointer_targets(d))
    checked = {}
    assertion_hits = {}
    unresolved = {}
    for raw in d.bodies.values():
        b = Body(d,raw,targets)
        receivers(b, assertion_hits, unresolved)
        from rv3_receiver_reads import iterator_results
        for i, evidence in iterator_results(b):
            checked.setdefault(i, []).append((b.body, evidence))
        # Unnamed input loans can be on a drop mark or the call's
        # result, not just a receipt arrow. Rerun the independent
        # issuer, return edge and final placement checks on this SVG.
        from rv3_link_o_temporary_cuts import run as temporary_cuts
        temporary_cuts(b)
        for _, links, _ in b.conclusions:
            for i,*_ in links:
                if i in claims:
                    d.stats["verified temporary receivers"]+=1
                    claims.remove(i)
    for i in sorted(claims):
        if only(unresolved.get(i, ())):
            d.stats["verified token-linked temporary receiver"] += 1
            continue
        if only(assertion_hits.get(i, ())):
            d.stats["verified assertion message receiver"] += 1
            continue
        if only(checked.get(i, ())):
            d.stats["verified iterator receiver and result"] += 1
            continue
        m=d.marks[i]
        d.stats["!receiver"]+=1
        d.issues.append(dict(file=d.name,issue="receiver",line=m.line,column=m.id,words=m.words))
