"""Read a temporary receipt and the method borrowing exactly that result."""
from rv3_arguments import sole, targets
from rv3_borrows import edge_matches, issue_store, macro_call
from rv3_calls import call, logo
from rv3_contact import on_site, qualifier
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
    name=maker.target()
    lasts=quote("It lasts for the next call.")
    prep="[Rr]ust prepares a mutable borrow of the "+quote(name+" iterator.")
    compact="[Mm]utable borrow prepared for the "+quote(name+" iterator.")
    for t in b.lines[outer.written[8]]:
        if not logo(outer,t.m) or not on_site(b,maker.result,t.m) or not on_site(b,use.result,t.m):
            continue
        for label,_,_ in targets(b,outer,1,use.result):
            hit=t.match([prep,lasts,quote(action+label+".")],
                        [compact,lasts,quote(brief+label+".")],context=qualifier(b,use.result))
            if hit:
                b.record([*indices,use.result,moved],[hit],"iterator receiver of next until return",
                         via=[outer.result],unbound="fn")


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


def receivers(b):
    reserved={b.events[n]["place"]["local"] for n in b.kind["Reservation"]}
    for i in b.kind["CallResult"]:
        l = b.events[i]["place"]["local"]
        if (not b.overlays[1,l] and l not in reserved) or b.v[l]["ref"]:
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
            full = ["Rust prepares to borrow it mutably.",
                    f"The borrow starts with {method} and ends when {method} returns."]
            short = ["Rust prepares a mutable borrow.",f"It lasts for the {method} call."]
        elif loan["k"]=="Borrow" and loan["kind"]=="Shared" and not record.get("activate") and not phases:
            full = [f"{method} borrows this temporary immutably until the call returns."]
            short = [f"{method} borrows it immutably for the call."]
        else:
            continue
        indices = [i,n,store,*phases,arg,end]
        if phases:
            iterator_chain(b,maker,use,indices)
        for t in b.overlays[1,l]:
            m = t.m
            if (m.role!="arrow" or m.end!=m.line or not origin(b,maker,m)
                    or m.endpoints[1] not in b.d.temp_bindings or not on_site(b,i,m)
                    or not on_site(b,n,m) or not on_site(b,arg,m)):
                continue
            for fn in result_names(b,maker):
                if m.symbols[0] not in maker.names():
                    continue
                brief = "[Tt]his temporary holds "+quote(fn+"’s result.")
                explain = brief if phases else "[Tt]his temporary receives the value returned by "+quote(fn+".")
                hit = t.match([explain,*map(quote,full)],[brief,*map(quote,short)],context=qualifier(b,i))
                if hit:
                    b.record(indices,[hit],
                             "method borrows the temporary until return",via=[use.result])
                    break


def inspect(d):
    # Trigger on either style. A changed name, path or call limit
    # must invalidate the entire conclusion, including its placement.
    needles = (" borrows this temporary immutably until", " borrows it immutably for the call.",
               "Rust prepares to borrow it mutably.", "Rust prepares a mutable borrow.",
               " iterator. It lasts for the ", " receives a mutable reference to this temporary.",
               " receives an immutable reference to this temporary.", " borrows it mutably for the call.",
               " borrows it mutably until assert_", " borrows it immutably until assert_")
    claims = {i for i,m in enumerate(d.marks)
              if any(key in s for s in m.words for key in needles)}
    if not claims:
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        b = Body(d,raw,targets)
        receivers(b)
        for _, links, _ in b.conclusions:
            for i,*_ in links:
                if i in claims:
                    d.stats["verified temporary receivers"]+=1
                    claims.remove(i)
    for i in sorted(claims):
        m=d.marks[i]
        d.stats["!receiver"]+=1
        d.issues.append(dict(file=d.name,issue="receiver",line=m.line,column=m.id,words=m.words))
