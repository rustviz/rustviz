"""Distinguish ends of several loans of one binding at one pointer.

Read each issue, argument path and region exit independently. Compare
the complete messages in both styles. Never pair rows in display order.
"""
from collections import defaultdict
import re
from rv3_arguments import sole
from rv3_borrows import edge_matches, issued, issue_store
from rv3_calls import call
from rv3_contact import anchors, on_site, qualifier
from rv3_indexing import indexed
from rv3_lending import end_phrases, receiver_chain
from rv3_observe import Body, only, pointer_targets, quote
from rv3_inventory import loc
from rv3_paths import check_path, cycle, direct_outcome, joint, length_test, loop_result, outcomes, spelling, written_row
from rv3_results import parameter
from rv3_receipts import inputs
from rv3_words import clauses


def purpose(b,i,n):
    e=b.events[i]
    a=issue_store(b,i)
    if (a is None or e["kind"]!="Shared" or e["loan"] is None or issued(b,a)!=i
            or e["place"]["projection"] or not edge_matches(b,i,n)):
        return
    chain=receiver_chain(b,i,a)
    if chain:
        c,slot,route,_=chain
        if (slot==1 and c.written and c.written[-1]=="method" and c.block["method"]
                and c.function==c.target() and b.events[route[-1]]["op"]=="Call"):
            yield " for the call to "+c.function,[*route,c.result]
    send=sole(b,a)
    if send is None:
        return
    steps=[i,a]
    reborrow=b.events[send]["k"]=="Borrow"
    if reborrow:
        q=b.events[send]
        tmp=issue_store(b,send)
        if (tmp is None or issued(b,tmp)!=send or q["kind"]!="Shared"
                or q["region"]==e["region"] or q["place"]!=dict(e["store"],projection=["deref"])
                or b.site(send)["span"]!=b.site(i)["span"]):
            return
        steps.extend((send,tmp))
        send=sole(b,tmp)
    if send is None:
        return
    move=b.events[send]
    if (move["k"]!="Move" or move.get("op") not in ("Call","Aggregate") or not move["copy_type"]
            or not move["move_out"] or b.definition(send)!=steps[-1]):
        return
    slot=move["ordinal"]
    if move["op"]=="Aggregate":
        # “of x for arr[0]” can mean a borrow *stored* in arr,
        # quite different from borrowing arr itself for indexing.
        owner=only(b.peers(move["at"],"Assignment"))
        if owner is None or (inputs(b,owner) or {}).get(slot)!=send:
            return
        event=b.events[owner]
        local=event["place"]["local"]
        if (event["aggregate"]["kind"]!="array" or event["place"]["projection"]
                or not b.root(local) or not b.site(owner)["span"][0]<=b.site(i)["span"][0]
                <b.site(i)["span"][1]<=b.site(owner)["span"][1]):
            return
        yield " for "+b.root(local)+"["+str(slot)+"]",[*steps,send,owner]
        return
    c=call(b,send)
    if not c or not slot or c.args.get(slot)!=send:
        return
    steps.extend((send,c.result))
    if not reborrow:
        ix=indexed(b,c.result)
        if ix and ix[1:3]==(a,i):
            op=ix[3]
            yield " for "+b.d.source[op[0]:op[1]].decode(),steps
        return
    if c.block.get("call_source")=="OverloadedOperator":
        line=written_row(b,i)
        label=only(x for x,y in b.d.physical.items() if y==line)
        if (slot==1 and c.block["callee"]=="std::ops::Deref::deref" and c.site["span"]==b.site(i)["span"]
                and not b.site(i)["macros"] and label and line<written_row(b,n)):
            yield " from L"+str(label),steps
        return
    arg=c.argument(slot-1)
    if (not arg or list(arg[:2])!=b.site(i)["span"]
            or c.block["arguments"][slot-1]["span"]!=list(arg[:2])):
        return
    name=parameter(c,slot)
    if name:
        for fn in c.names():
            yield " for "+name+" in "+fn,steps


def switch(b,n):
    e=b.events[n]
    block=b.blocks[e["at"][0]]
    return (block.get("switch") and block["end"]==e["at"]
            and e["successor"] in block["targets"]
            and not b.blocks[e["successor"][0]]["cleanup"])


def exhaustion(b,n):
    e=b.events[n]
    head=e["at"][0]
    block=b.blocks[head]
    if (not b.site(n)["lowering"] or block["end"]!=e["at"]
            or block["targets"]!=[e["successor"]] or b.blocks[e["successor"][0]]["cleanup"]):
        return
    case=only(q for q in outcomes(b,head) if q[1]=="None" and q[3]==head and loop_result(b,q) is not None)
    if not case:
        return
    # Check the lowering of Iterator::next, the discriminant and the
    # generated exit against the same HIR loop.
    return only(loop for loop in b.d.hir["cycle"] if loop[4]==b.owner and
                all("Desugaring(ForLoop)" in b.site(i)["lowering"]
                    and loop[0]<=b.site(i)["span"][0]<b.site(i)["span"][1]<=loop[1]
                    for i in (n,case[4],loop_result(b,case)))
                and tuple(b.site(n)["span"])==loop[:2])


def chain_binding(b,n):
    """Match the success read of Some. Failure may share its target
    block with other tests, so decode that edge at the switch."""
    e=b.events[n]
    at=e["at"]
    a=at[0]
    if switch(b,n):
        case=direct_outcome(b,a,e["successor"][0])
        if not case or case[:2]!=("variant","None"):
            return
    else:
        case=only(c for c in outcomes(b,a) if c[:2]==("variant","Some")
                  and any(t[4]==b.owner and tuple(b.site(c[4])["span"])==t[10:12] and
                          t[6]<=b.site(n)["span"][0]<b.site(n)["span"][1]<=t[7]
                          for t in b.d.hir["test"]))
        if not case:
            return
    _,choice,split,_,j=case
    test=only(t for t in b.d.hir["test"] if t[4]==b.owner and
              tuple(b.site(j)["span"])==t[10:12] and
              tuple(b.sites[loc(b.blocks[split]["end"])]["span"])==t[6:8])
    src=b.events[j]["input"]
    if (not test or not src or src["projection"]
            or not b.v[src["local"]]["ty"].startswith("std::option::Option<")):
        return
    fields=dict(src,projection=[dict(downcast=1),dict(field=0)])
    for i in b.users[src["local"]]:
        q=b.events[i]
        x,y=b.site(i)["span"]
        if (q["k"] not in ("Move","Copy") or q["place"]!=fields
                or not test[6]<=x<y<=test[7] or b.site(i)["macros"]
                or not any(c[:3]==("variant","Some",split) for c in outcomes(b,q["at"][0]))):
            continue
        assignment=only(b.peers(q["at"],"Assignment"))
        if assignment is None:
            continue
        dest=b.events[assignment]["place"]
        if (dest["projection"] or not b.root(dest["local"]) or
                (choice=="Some" and q["at"]!=at)):
            continue
        return test,case,dest["local"]


def tested_lane(b,n,m):
    proof=chain_binding(b,n)
    if not proof:
        return
    test,case,binding=proof
    segs=m.lane.split("/")
    owner,_,leg=segs[-1].partition(".")
    if leg!=("0" if case[1]=="Some" else "1"):
        return
    branch=b.d.legs.get((b.owner,owner+".0"))
    if (not branch or branch[-1]!="if" or not branch[8]<=test[0]<test[1]<=branch[9]
            or not all((outer:=b.d.legs.get((b.owner,x))) and
                       outer[0]<=branch[4]<branch[5]<=outer[1] for x in segs[:-1])):
        return
    return "Some binding" if leg=="0" else "None exit"


def entry(b,n,m):
    """A dot at the opening of a drawn branch. The decision may
    precede it by the entire preceding arm. Decode the precise edge
    and require entry to this particular HIR expression."""
    if m.role!="dot" or not m.lane or m.line!=m.end or b.site(n)["macros"]:
        return
    e=b.events[n]
    src=e["at"][0]
    to=e["successor"][0]
    span=tuple(b.site(n)["span"])
    segs=m.lane.split("/")
    arm=segs[-1]
    inner=b.d.legs.get((b.owner,arm))
    if not inner:
        if not switch(b,n) or len(segs)!=1:
            return
        case=direct_outcome(b,src,to)
        if not case or case[:2]!=("variant","None"):
            return
        # let ... else has no ordinary if or match arm.
        target=b.sites[loc(e["successor"])]
        lo,hi=target["span"]
        if not target["macros"] and only(f for f in b.d.hir["failure"] if
                f[4]==b.owner and f"{f[5]}.0"==arm and f[10:12]==span and
                m.line==f[2] and f[0]<=lo<hi<=f[1]):
            return "let-else failure entry"
        return
    if m.line!=inner[2] or not all(
            (outer:=b.d.legs.get((b.owner,x))) and outer[0]<=inner[4]<inner[5]<=outer[1]
            for x in segs[:-1]):
        return
    if switch(b,n) and inner[-1]=="else":
        case=direct_outcome(b,src,to)
        if case and case[:2]==("bool",False) and inner[8:10]==span:
            return "else entry on false"
        if case and case[:2]==("variant","None") and tested_lane(b,n,m)=="None exit":
            return "else entry on None"
    if (inner[-1]=="match" and inner[8:10]==span and m.line==written_row(b,n)
            and empty_slice(b,n)):
        return "empty slice arm"


def empty_slice(b,n):
    """One false-edge terminator, after the slice length test,
    entering the HIR body for the empty pattern."""
    e=b.events[n]
    src=e["at"][0]
    block=b.blocks[src]
    if (e.get("imaginary") is not False or e["at"]!=block["end"] or
            block["targets"]!=[e["successor"]] or b.site(n)["macros"]
            or b.source(n).strip()!="[]"):
        return False
    for kind,value,k,to,_ in outcomes(b,src):
        if (kind=="bool" and to==src and b.sites[loc(b.blocks[k]["end"])]["span"]==b.site(n)["span"]
                and length_test(b,b.blocks[k]["tested"],value,f"the L{b.site(n)['line']} slice is empty")):
            return True
    return False


def placement(b,n,m):
    if m.role=="arrow":
        # A binding from Some cannot have been assigned on None.
        key=b.binding(m,m.endpoints[0])
        if not key:
            return
        proof=chain_binding(b,n)
        if proof and (proof[1][1]!="Some" or key.local!=proof[2]):
            return
    if on_site(b,n,m):
        return "instruction"
    if m.role=="call" and m.end==m.line and not m.lane and m.binding:
        # The viewer also exposes a dot's whole statement at the
        # call icon. Require both full hovers and the same binding.
        dot=only(t.m for t in b.participants[m.binding.local] if
                 t.m.role=="dot" and t.m.handle==m.handle and t.m.binding==m.binding and
                 t.m.line==m.line and t.m.words==m.words)
        if dot and entry(b,n,dot):
            return "same borrow at branch entry dot"
    if m.role!="dot" or m.end!=m.line:
        return
    if reason:=entry(b,n,m):
        return reason
    if m.lane and written_row(b,n)==m.line and (leg:=tested_lane(b,n,m)):
        return leg
    e=b.events[n]
    if not switch(b,n):
        loop=exhaustion(b,n)
        if loop and not m.lane and m.line==loop[3]:
            return "for loop exhaustion"
        return
    a=e["at"][0]
    z=e["successor"][0]
    which=only(case[1] for case in outcomes(b,z) if case[0]=="bool" and case[2:4]==(a,z))
    span=tuple(b.site(n)["span"])
    if which is None or b.site(n)["macros"]:
        return
    if m.lane:
        # A test lives outside its own arm. The edge entering the
        # arm must select the displayed leg, including every parent.
        segs=m.lane.split("/")
        inner=b.d.legs.get((b.owner,segs[-1]))
        if (inner and inner[-1]==("if" if which else "else") and inner[8:10]==span
                and m.line==written_row(b,n)
                and all((outer:=b.d.legs.get((b.owner,x))) and
                        outer[0]<=inner[4]<inner[5]<=outer[1] for x in segs[:-1])):
            return "selected branch entry"
        if not which and cycle(b,a) and not cycle(b,z):
            for loop in b.d.hir["cycle"]:
                lo,hi,start,stop,owner,node=loop[:6]
                if (owner==b.owner and start<stop==m.line and
                        all((part:=b.d.legs.get((owner,x))) and part[0]<=lo<hi<=part[1] for x in segs)
                        and any(who==owner and leg[4:8]==loop[:4] and leg[8:10]==span
                                and leg[-1]=="if" for (who,_),leg in b.d.legs.items())
                        and any(s.role=="branch_line" and s.lane==m.lane and
                                s.binding==m.binding and s.handle==m.handle and
                                (s.line,s.end)==(start,stop) for s,_ in b.d.strokes)):
                    return "loop exit within an arm"
    elif not which and cycle(b,a) and not cycle(b,z):
        # On a folded loop the exit drawn at the join can precede
        # the closing brace. Both legs of this exact HIR loop must
        # end on this column and at this point.
        for loop in b.d.hir["cycle"]:
            lo,hi,start,stop,owner,node=loop[:6]
            if (owner!=b.owner or not start<m.line<=stop
                    or not any(who==owner and leg[4:8]==loop[:4] and leg[8:10]==span
                               and leg[-1]=="if" for (who,_),leg in b.d.legs.items())):
                continue
            legs={(s.lane,s.line) for s,_ in b.d.strokes if s.handle==m.handle and
                  s.role=="branch_line" and s.binding==m.binding and s.end==m.line}
            if ((f"{node}.1",start) in legs and
                    any(leg==f"{node}.0" and start<=line<=m.line for leg,line in legs)):
                return "loop test exit at drawn join"


def endings(b,n):
    yield from end_phrases(b,n)
    if switch(b,n) or exhaustion(b,n) or empty_slice(b,n):
        yield "here",""


def guard_occurrence(b,i,n,m):
    # An or-pattern can lower one guard twice. Its statements are
    # inside the guard expression, before the arm body's HIR span.
    if (m.role!="dot" or not m.lane or "/" in m.lane or written_row(b,n)!=m.line):
        return
    branch=b.d.legs.get((b.owner,m.lane))
    g=only(g for g in b.d.hir["guard"] if g[4]==b.owner and f"{g[5]}.{g[6]}"==m.lane)
    if (not g or not branch or branch[-1]!="match" or g[7:11]!=branch[8:12]
            or not g[2]<=m.line<=g[3]):
        return
    a,z=b.site(i)["span"]
    x,y=b.site(n)["span"]
    if g[0]<=a<z<=x<y<=g[1]:
        return a,z,x,y


def chain_terms(label):
    if label=="When matching Some then None, ":
        return ["matching Some","matching None"]
    words=re.fullmatch(r"When (.+), ",label)
    return words[1].split(" and ") if words else []


def repeated_let(b,n,m,label):
    """A bare None can describe the first test, not a later one.

    A single else lane can receive several failures on the same
    lender. Require the earlier successful tests on that condition
    before considering the later failure, independent of word order
    on the dot. Resolve the switches from Rust's HIR test spans.
    """
    if not m.lane or tested_lane(b,n,m)!="None exit":
        return True
    test,case,_=chain_binding(b,n)
    arm=m.lane.split("/")[-1].partition(".")[0]+".0"
    branch=b.d.legs[b.owner,arm]
    earlier=[t for t in b.d.hir["test"] if t[4]==b.owner
             and branch[8]<=t[0]<t[1]<=test[0]]
    _,_,a,z,_=case
    steps=outcomes(b,a)
    expected=[c for c in steps if c[:2]==("variant","Some") and
              branch[8]<=b.site(c[4])["span"][0]<b.site(c[4])["span"][1]<=test[0]]
    previous=[]
    for t in earlier:
        match=only(c for c in steps if c[0]=="variant" and
                   tuple(b.site(c[4])["span"])==t[10:12] and
                   tuple(b.sites[loc(b.blocks[c[2]]["end"])]["span"])==t[6:8])
        if not match:
            return False
        if match[1]=="Some":
            previous.append(match)
    if len(previous)!=len(expected) or set(previous)!=set(expected):
        return False
    if not previous:
        return True
    terms=chain_terms(label)
    # Demand an ordered joint proof. A bare, shared or shortened
    # heading cannot be used twice for distinct region exits.
    return (terms.count("matching Some")==len(previous)
            and terms[-1]=="matching None"
            and joint(b,[*previous,*[c for c in steps if c[0]!="variant"],case],
                      terms,edge=(a,z)))


def at_edge(b,n):
    end=b.events[n]
    if switch(b,n) or exhaustion(b,n):
        def exiting(m,seq,k,length):
            if length!=1:
                return False
            # The first path heading can be shared. Reprove the
            # same heading for this particular successor.
            label=seq[k][0]
            if not label and k and not any(prefix for prefix,_ in seq[1:k]):
                label=seq[0][0]
            if not switch(b,n):
                from rv3_paths import exhaustion_prefix
                block=end["at"][0]
                case=only(c for c in outcomes(b,block) if c[1]=="None"
                          and c[3]==block and loop_result(b,c) is not None)
                return bool(case and label==exhaustion_prefix(b,case) and check_path(b,n,m,label))
            a,z=end["at"][0],end["successor"][0]
            if not repeated_let(b,n,m,label):
                return False
            if named:=re.fullmatch(r"When [(](.+)[)] on L([0-9]+) is (true|false), ",label):
                case=direct_outcome(b,a,z)
                row=only(x for x,y in b.d.physical.items() if y==written_row(b,n))
                return bool(case and case[:2]==("bool",named[3]=="true") and
                            not b.site(n)["macros"] and spelling(b,a)==named[1] and
                            row==int(named[2]))
            if label and check_path(b,n,m,label,edge=z):
                return True
            if not (p:=chain_binding(b,n)) or p[1][1]!="None":
                return False
            if label=="On this path, ":
                return True
            terms=chain_terms(label)
            return bool(terms and joint(b,[*outcomes(b,a),p[1]],terms,edge=(a,z)))
        return exiting
    return qualifier(b,n)



def result_label(b,n,desc,steps):
    method=re.fullmatch(r" for the call to (\w+)",desc)
    if not method:
        return
    leg=chain_binding(b,n)
    if not leg:
        return
    test,case,_=leg
    _,which,split,_,inspected=case
    result=steps[-1]
    q=b.events[result]
    if (q["k"]!="CallResult" or q["op"]!="Call" or q["place"]!=b.events[inspected]["input"] or
            q["successor"]!=[split,0] or only(b.defs[q["place"]["local"]])!=result or
            tuple(b.site(result)["span"])!=test[10:12] or not b.reaches(result,inspected)):
        return
    return f"When {method[1]} returns {which}, "


def contexts(b,n,desc,steps):
    yield desc,at_edge(b,n)
    if label:=result_label(b,n,desc,steps):
        yield "",lambda m,seq,j,w:w==1 and seq[j][0]==label



def pair_guard(b,i):
    """One binding of a tuple-of-options pattern. A match arm with
    an or-pattern may have two loans with the same reference slot."""
    from rv3_transfers import tuple_fields
    q=b.events[i]
    slot=q["store"]
    local=slot["local"]
    name=b.root(local)
    v=b.v[local]
    a,z=b.site(i)["span"]
    if (slot["projection"] or not v["guard_ref"] or not v["immutable_ref"] or not name
            or q["kind"]!="Shared" or q["loan"] is None or b.site(i)["macros"]
            or not only(t for t in b.d.hir["binding"] if t[:2]==(a,z) and t[4]==name)):
        return
    guard=only(g for g in b.d.hir["guard"] if g[4]==b.owner and g[7]<=a<z<=g[8])
    assignment=issue_store(b,i)
    view=only(b.peers(q["at"],"GuardView",slot))
    if not guard or assignment is None or issued(b,assignment)!=i or view is None:
        return
    owner=q["place"]["local"]
    pair=tuple_fields(b.v[owner]["ty"])
    proj=q["place"]["projection"]
    if (not b.root(owner) or not pair or len(proj)!=3 or not isinstance(proj[0],dict)
            or proj[0].get("field") not in (0,1) or proj[1:]!=[dict(downcast=1),dict(field=0)]):
        return
    pos=proj[0]["field"]
    ty=pair[pos]
    option="std::option::Option<"
    if not ty.startswith(option) or not ty.endswith(">") or v["ty"]!="&"+ty[len(option):-1]:
        return
    selected=only(c for c in outcomes(b,q["at"][0]) if c[:2]==("variant","Some") and
                  b.events[c[4]]["input"]==dict(local=owner,projection=proj[:1]))
    if not selected:
        return
    label="the String in " if v["ty"]=="&std::string::String" else "the Some part of "
    return guard,owner,pos,label,name,[i,assignment,view]


def both_exits(b,i,guard):
    q=b.events[i]
    ends=[n for n in b.kind["LoanEnd"] if b.rows[n]["lane"]=="normal" and edge_matches(b,i,n)]
    if len(ends)!=2 or not all(guard[0]<=b.site(n)["span"][0]<b.site(n)["span"][1]<=guard[1]
                                    for n in ends):
        return
    test=only(n for n in ends if switch(b,n))
    if test is None:
        return
    other=next(n for n in ends if n!=test)
    exit=b.events[test]
    block=b.blocks[exit["at"][0]]
    cut=b.events[other]
    leg,j=cut["at"]
    ref=only(n for n in b.peers(exit["at"],"ReferenceBranch",q["store"])
             if b.events[n]["successor"]==exit["successor"])
    if (ref is None or exit["successor"]==[leg,0] or
            sorted(block["targets"])!=sorted([exit["successor"],[leg,0]]) or
            b.pred[leg,0]!={tuple(exit["at"])} or cut["successor"]!=[leg,j+1]
            or any(n for n in b.kind["Borrow"] if n!=i and b.events[n]["loan"]==q["loan"])):
        return
    return ends


def guard_ends(b):
    from rv3_contact import column
    for i in b.kind["Borrow"]:
        q=b.events[i]
        if not b.v[q["store"]["local"]].get("guard_ref"):
            continue
        result=pair_guard(b,i)
        if not result:
            continue
        g,local,pos,label,name,start=result
        ends=both_exits(b,i,g)
        if not ends:
            continue
        for t in b.participants[local]:
            m=t.m
            if (m.role not in ("dot","call") or m.line!=m.end or
                    column(b,local,m,field=True)!=f"{b.root(local)}.{pos}" or
                    not all(written_row(b,j)==m.line for j in [*start,*ends])):
                continue
            if m.role=="dot":
                if m.lane!=f"{g[5]}.{g[6]}":
                    continue
            elif m.lane:
                continue
            part=label+f"{b.root(local)}.{pos}"
            full="the guard’s immutable borrow of "+part+" for "+name
            brief=f"the guard borrows {part} immutably for {name}, preventing reassignment."
            context=qualifier(b,i)
            first=t.match(quote(full+" prevents reassignment."),quote(brief),context=context)
            last=t.match(quote("T"+full[1:]+" ends here on both paths."),
                         quote("T"+full[1:]+" ends on both paths."),
                         context=lambda m,seq,k,w:k>0 and not seq[k][0])
            if first and last and all(first[s][0]+1==last[s][0] for s in (1,2)):
                b.record([*start,*ends],[first,last],"guard reference on both outcomes",
                         rows={m.line:"guard and binding in the same pattern"})


def distinguish(b):
    if b.kind["Reservation"]:
        from rv3_receiver_reads import saved_limits
        saved_limits(b)
        from rv3_receiver_order import nested
        nested(b)
    if any("guard’s" in w and " ends" in w for i in b.kind["Borrow"]
           if b.v[b.events[i]["store"]["local"]].get("guard_ref")
           for t in b.participants[b.events[i]["place"]["local"]] for w in t.m.words):
        guard_ends(b)
        from rv3_guard_positions import paired_projected
        paired_projected(b)
    ends=defaultdict(list)
    for n in b.kind["LoanEnd"]:
        end=b.events[n]
        if end["loan"] is not None and not end["place"]["projection"]:
            ends[end["loan"]].append(n)
    seen=defaultdict(list)
    guarded=defaultdict(set)
    for i in b.kind["Borrow"]:
        q=b.events[i]
        l=q["place"]["local"]
        if q["loan"] not in ends or not b.root(l):
            continue
        for t,name in anchors(b,l,("dot","call"),(1,)):
            if not candidate(t.m):
                continue
            for n in ends[q["loan"]]:
                guard=guard_occurrence(b,i,n,t.m)
                reason=placement(b,n,t.m)
                if not guard and not reason:
                    continue
                for purpose_name,steps in purpose(b,i,n):
                    for desc,context in contexts(b,n,purpose_name,steps):
                        for long,brief in endings(b,n):
                            stem="[Tt]he immutable borrow of "+quote(name+desc+" ends")
                            patterns=(stem+quote(" "+long+"."),stem+quote(brief+"."))
                            hit=t.match(*patterns,context=context)
                            if not hit:
                                continue
                            if guard:
                                guarded[t.target,guard,patterns].add((i,n))
                            else:
                                seen[hit[0]].append((hit,n,steps,reason))
    for entries in seen.values():
        # Two ends cannot both depend on the very same occurrence.
        for hit,n,steps,reason in entries:
            if all(sum(1 for cite,*_ in entries if hit[j]==cite[j])==1 for j in (1,2)):
                b.record([n],[hit],"loan end by origin",via=steps,
                         rows={b.by_target[hit[0]].m.line:reason})
    # Check both copies of a repeated source expression, requiring
    # distinct issues and exits. Until the alternatives are identified
    # in the text they receive no credit on the operation ledger.
    verified=set()
    for (target,_,patterns),pairs in guarded.items():
        t=b.by_target[target]
        candidates=[]
        for seq,rx in zip(t.words,patterns,strict=True):
            candidates.append([k for k,(_,s) in enumerate(seq) if re.fullmatch(rx,s)
                               and all(at_edge(b,n)(t.m,seq,k,1) for _,n in pairs)])
        if (all(len(slots)==len(pairs) for slots in candidates)
                and len({i for i,_ in pairs})==len({n for _,n in pairs})==len(pairs)):
            for j,slots in enumerate(candidates):
                verified.update((target,j,k) for k in slots)
    return verified


def candidate(m):
    return any(w.count("immutable borrow of ")>=2 or outcome.search(w) or paired.search(w) or
               (m.role=="arrow" and (re.search(r"immutable borrow of \w+ from L\d+ ends(?: here)?[.]",w)
                                      or re.search(r"immutable borrow of \w+ for (?:\w+ in |the call to )[\w:]+ ends",w)))
               for w in m.words)


paired=re.compile(r"guard’s (?:im)?mutable borrow of [^.]+(?:\.\w+)* for \w+ ends")
outcome=re.compile(r"When \w+ returns (?:Some|None), the immutable borrow of \w+ ends")
origin=re.compile(r"immutable borrow of \w+ (?:for (?:(?:\w+ in |the call to )[\w:]+|\w+\[[^]]+\])|from L\d+) ends")


def inspect(d):
    pending={(i,style,k)for i,m in enumerate(d.marks) if candidate(m)
             for style,words in enumerate(m.words) if origin.search(words) or outcome.search(words) or paired.search(words)
             for k,part in enumerate(clauses(words)) if origin.search(part) or outcome.search(part) or paired.search(part)}
    if not pending:
        return
    targets=list(pointer_targets(d))
    before=len(pending)
    for raw in d.bodies.values():
        b=Body(d,raw,targets)
        pending.difference_update(distinguish(b))
        for _,links,_ in b.conclusions:
            for i,*parts in links:
                for style,(a,_) in enumerate(parts):
                    pending.discard((i,style,a))
    d.stats["verified loan end by origin"]+=before-len(pending)
    for i,style,k in sorted(pending):
        m=d.marks[i]
        d.flag(m,"loan end by origin",[k,clauses(m.words[style])[k]],style)
