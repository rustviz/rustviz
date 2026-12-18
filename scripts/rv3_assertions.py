"""Effects on external values at assert_eq! and assert_ne! call sites.

Verify the argument tuple and comparison order in rustc's normal MIR.
Neither a use in a failure handler nor a second call on the same line
can substitute for the comparison in the original expansion.
"""
from rv3_observe import only, quote, LEND, READS
from rv3_inventory import loc
from rv3_contact import access_name, anchors, qualifier, on_site
from rv3_borrows import macro_call, issue_store, edge_matches
from rv3_calls import call
from rv3_receipts import inputs
from rv3_destruction import single_runtime
from rv3_transfers import using


def side(b,pack,ordinal,read,mac):
    first = b.definition(read)
    if first is None:
        return
    i = only(q for q in b.peers(b.events[first]["at"],"Borrow")
             if b.events[q]["kind"]=="Shared" and issue_store(b,q)==first)
    if i is None or macro_call(b,i)!=mac:
        return
    l = b.events[pack]["place"]["local"]
    field = dict(local=l,projection=[dict(field=ordinal)])
    lookup = only(q for q in b.users[l] if b.events[q]["place"]==field and b.events[q]["k"]=="Copy"
                  and macro_call(b,q)==mac and b.reaches(pack,q))
    if lookup is None:
        return
    stage = only(q for q in b.peers(b.events[lookup]["at"],"Assignment") if using(b,q)==lookup)
    if stage is None or b.events[stage]["place"]["projection"]:
        return
    ptr = b.events[stage]["place"]["local"]
    for op in b.users[ptr]:
        e = b.events[op]
        if e["place"]["projection"]!=["deref"] or macro_call(b,op)!=mac or not b.reaches(stage,op):
            continue
        if e["k"]=="Copy" and e["copy_type"]:
            idx = only(j for j in b.peers(e["at"],"Assignment") if using(b,j)==op)
        elif e["k"]=="Borrow" and e["kind"]=="Shared":
            idx = issue_store(b,op)
        else:
            continue
        if idx is None or b.events[idx]["place"]["projection"]:
            continue
        arg = only(q for q in b.users[b.events[idx]["place"]["local"]] if b.events[q]["k"] in READS)
        if arg is None or b.definition(arg)!=idx or macro_call(b,arg)!=mac:
            continue
        if e["k"]=="Copy":
            cmp = only(b.peers(b.events[arg]["at"],"Assignment"))
            if (cmp is not None and b.events[arg]["ordinal"]==ordinal
                    and b.events[cmp].get("operator")=="Eq"):
                return i,"copy",cmp
        else:
            c = call(b,arg)
            if c and c.block["callee"]=="std::cmp::PartialEq::eq" and c.args.get(ordinal+1)==arg:
                return i,"borrow",c.result


def visible_argument(b,mac,sideinfo,side):
    i,how,_ = sideinfo
    e = b.events[i]
    l = e["place"]["local"]
    for t in b.participants[l]:
        if t.m.role!="dot" or not on_site(b,i,t.m):
            continue
        name = access_name(b,i,t.m)
        if not name:
            continue
        lead = mac[1]+"! borrows "+name+" immutably"
        term = side+" operand"
        if how=="copy":
            receipt = t.match(quote(lead+" and copies its value for the "+term+"."),
                              quote(lead+" and copies the "+term+"."),context=qualifier(b,i))
        else:
            receipt = t.match(quote(lead+" and reborrows it for the "+term+" of the comparison."),
                              [quote(lead+"."),quote("The "+term+" reborrows it.")],context=qualifier(b,i))
        if receipt:
            b.record([i,issue_store(b,i)],[receipt],"comparison of "+side+" macro argument")
            return t


def written_argument(b,mac,info,side,sibling,other):
    i,how,_ = info
    p = b.events[i]["place"]
    l = p["local"]
    if not b.scratch(l) or p["projection"]:
        return
    origin = only(b.defs[l])
    if origin is None or not b.reaches(origin,i) or b.events[origin]["place"]!=p:
        return
    a,z = b.site(origin)["callsite"]
    if not mac[2][0]<a<z<mac[2][1]:
        return
    maker = call(b,origin)
    if maker and how=="borrow" and 1 in maker.args and maker.block.get("method"):
        receiver = b.definition(maker.args[1])
        if receiver is not None:
            source = only(j for j in b.peers(b.events[receiver]["at"],LEND) if issue_store(b,j)==receiver)
            if source is not None:
                root = b.events[source]["place"]["local"]
                for t,_ in anchors(b,root):
                    if not on_site(b,i,t.m) or not on_site(b,source,t.m):
                        continue
                    for fn in maker.names():
                        phrase = quote(mac[1]+"! compares "+fn+"’s result by immutable reference on the "+side+".")
                        rec = t.match(phrase,phrase,context=qualifier(b,i))
                        if rec:
                            b.record([origin],[rec],"returned value used as comparison operand",
                         via=(source,))
                            return
    if sibling is None or not b.v[l]["needs_drop"]:
        return
    drop = only(k for k in b.users[l] if b.events[k]["k"]=="DropSite" and
                b.events[k]["place"]==p and macro_call(b,k)==mac and b.reaches(origin,k))
    if drop is None:
        return
    run = single_runtime(b,drop)
    if run is None or not on_site(b,drop,sibling.m):
        return
    what = "temporary used as the "+side+" operand of "+mac[1]+"!"
    notice = sibling.match(quote("Rust drops the "+what+"."),quote("The "+what+" is dropped."),
                           context=qualifier(b,drop))
    if notice:
        b.record([origin,drop,run],[notice],"unique unnamed operand and destructor in comparison",
                         via=(other,))


def condition(b,n,mac):
    e = b.events[n]
    block = b.blocks[e["at"][0]]
    if (not block.get("switch") or e["at"]!=block["end"]
            or not block.get("tested") or block["tested"]["projection"]):
        return
    l = block["tested"]["local"]
    if b.v[l]["ty"]!="bool" or len(block["targets"])!=2:
        return
    dest = dict(block["switch"]).get("0",block["otherwise"])
    good = dict(block["switch"]).get("1",block["otherwise"])
    if mac[1]=="assert_ne":
        good,dest = dest,good
    failed = b.blocks[dest]
    if (good==dest or failed.get("callee")!="core::panicking::assert_failed"
            or not all(b.blocks[q]["cleanup"] for q,j in failed["targets"])):
        return
    if e["successor"]==[dest,0]:
        return "failure"
    if e["successor"]!=[good,0] or not failed["targets"]:
        return
    # A borrow can expire on the successful switch edge, but on
    # failure persist until the (diverging) assertion call's unwind.
    # Both must be in this expansion, at the *same source line*.
    if (all([point,e["loan"]] in b.raw["region_exits"] for point in failed["targets"]) and
            any(macro_call(b,j)==mac for j in b.at.get(loc(failed["end"]),()))):
        return "both"


def assertion_ends(b,n,mac,issued):
    e = b.events[n]
    if e["loan"] is None:
        return
    i = issued.get(e["loan"])
    if i is None or not edge_matches(b,i,n):
        return
    q = b.events[i]
    if q["kind"]!="Shared":
        return
    which = condition(b,n,mac)
    if not which:
        return
    labels = []
    dest = q["store"]["local"]
    if b.root(dest):
        labels.extend(" created for "+name for _,name in anchors(b,dest))
    if not any(j!=n and b.events[j]["place"]==e["place"] and
               b.events[j]["successor"]==e["successor"] for j in b.peers(e["at"],"LoanEnd")):
        labels.append("")
    for t in b.participants[e["place"]["local"]]:
        if t.m.role!="dot" or not on_site(b,n,t.m):
            continue
        name = access_name(b,i,t.m)
        if not name:
            continue
        for label in labels:
            stem = "[Tt]he immutable borrow of "+quote(name+label)
            if which=="both":
                last = t.match(stem+r" ends here on both paths\.",stem+r" ends on both paths\.",context=qualifier(b,n))
                if not last:
                    # condition proved the unique normal continuation,
                    # *and* the exit into cleanup at assert_failed.
                    # The assertion has no second student branch.
                    last = t.match(stem+r" ends here\.",stem+r" ends\.",context=qualifier(b,n))
            else:
                def test(m,seq,k,width):
                    return seq[k][0]=="If this "+mac[1]+"! fails, "
                last = t.match(stem+r" ends here\.",stem+r" ends\.",context=test)
            if last:
                b.record([n],[last],"comparison loan ends on "+which)
                return


def assertions(b):
    names = ("assert_eq","assert_ne")
    issued = {b.events[q]["loan"]:q for q in b.kind["Borrow"] if b.events[q]["loan"] is not None}
    for n in b.kind["LoanEnd"]:
        mac = macro_call(b,n)
        if mac and mac[1] in names and not b.rows[n]["rule"] and not b.reasons[n]:
            assertion_ends(b,n,mac,issued)
    for j in b.kind["Assignment"]:
        mac = macro_call(b,j)
        if not mac or mac[1] not in names:
            continue
        agg = b.events[j].get("aggregate")
        if not agg or agg["kind"]!="tuple" or agg["arity"]!=2 or b.events[j]["place"]["projection"]:
            continue
        args = inputs(b,j)
        if not args or set(args)!={0,1}:
            continue
        sides = [side(b,j,s,args[s],mac) for s in (0,1)]
        if not all(sides) or sides[0][2]!=sides[1][2]:
            continue
        views = [visible_argument(b,mac,sides[s],d) for s,d in enumerate(("left","right"))]
        for s,d in enumerate(("left","right")):
            written_argument(b,mac,sides[s],d,views[1-s],sides[1-s][0])
