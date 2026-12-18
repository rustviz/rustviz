"""Compact accounts of building values: prove each source and slot separately."""
from rv3_arguments import sole
from rv3_borrows import issue_store, macro_call
from rv3_calls import call, logo
from rv3_contact import anchors, access_name, column, lane, on_site, qualifier
from rv3_observe import only, quote, READS
from rv3_paths import written_row
from rv3_receipts import inputs, part_name, binding_end
from rv3_results import vec_array, result_names
from rv3_transfers import noncopy, consequence, arrow_phrase


def vec(b,j):
    c = call(b,j)
    if not c or "vec!" not in result_names(b,c):
        return
    stage = vec_array(b,c)
    if stage is None:
        return
    l = b.events[j]["place"]["local"]
    for t,label in anchors(b,l):
        if not on_site(b,j,t.m):
            continue
        for idx,use in (inputs(b,stage) or {}).items():
            child = b.definition(use)
            if child is None or not noncopy(b.events[use]):
                continue
            term = b.events[child]
            addr = label+"["+str(idx)+"]"
            if term["k"]=="CallResult" and term["type"]=="std::string::String":
                maker = call(b,child)
                if not maker:
                    continue
                for fn in result_names(b,maker):
                    claim = t.match(quote(addr+" now owns a String moved from "+fn+"’s result."),
                                    quote(addr+" gets a String from "+fn+" (moved)."),context=qualifier(b,j))
                    if claim:
                        b.record([child,use],[claim],"returned String at vector position "+str(idx),via=(j,))
                        break
            elif (agg:=term.get("aggregate")) and agg["kind"]=="struct" and agg["arity"] and (
                    set(agg["constants"])==set(range(agg["arity"])) and not inputs(b,child)):
                hits = []
                for name in agg["fields"]:
                    place = addr+"."+name
                    hit = t.match(quote(place+" now holds the assigned value."),
                                  quote(place+" gets its value."),context=qualifier(b,j))
                    if not hit:
                        break
                    hits.append(hit)
                else:
                    b.record([child,use],hits,"complete product at vector position "+str(idx),via=(j,))


def forwarded_variant(b,i,parts):
    made = b.events[i]
    agg = made["aggregate"]
    n = sole(b,i,READS)
    if n is None or b.definition(n)!=i:
        return
    used = b.events[n]
    outer = call(b,n)
    if (not outer or not outer.written or set(outer.args)!={1} or outer.args[1]!=n
            or not outer.argument(0) or list(outer.argument(0)[:2])!=b.site(i)["span"]
            or outer.block["arguments"][0]["span"]!=b.site(i)["span"]):
        return
    evidence = [i,n]
    wording = []
    variant = agg["name"]
    if agg["arity"]==0 and not parts:
        for fn in outer.names():
            wording.append(fn+" receives "+variant+".")
    elif len(parts)==1 and noncopy(used):
        member,sent = next(iter(parts.items()))
        inner = b.definition(sent)
        if inner is None or not noncopy(b.events[sent]):
            return
        maker = call(b,inner)
        if not maker or not maker.written:
            return
        if not any(row[4]==b.owner and row[6]==member and list(row[:2])==maker.site["span"] and
                   any(app[4:6]==row[4:6] and list(app[:2])==b.site(i)["span"] for app in b.d.hir["application"])
                   for row in b.d.hir["argument"]):
            return
        evidence.extend([inner,sent])
        if (outer.block["callee"]==maker.block["callee"]=="std::boxed::Box::<T>::new"
                and outer.target()==maker.target()=="Box::new"
                and sum(1 for u in parts.values() if b.events[u]["type"].startswith("std::boxed::Box<"))==1):
            wording.append("The inner Box moves into "+variant+"(…), which moves into the outer Box::new.")
        elif (maker.block["callee"]=="std::convert::From::from"
              and b.events[inner]["type"]=="std::string::String" and agg["arity"]==1):
            for fn in outer.names():
                wording.append("The new String moves into "+variant+"(…), which is passed to "+fn+".")
    goal = b.events[outer.result]["place"]
    for t in b.lines[outer.written[8]]:
        if not logo(outer,t.m) or t.m.endpoints[0] or not lane(b,i,t.m):
            continue
        final = None
        if t.m.endpoints[1] and not column(b,goal["local"],t.m,1,field=True):
            if not b.scratch(goal["local"]):
                continue
            recipient = sole(b,outer.result,READS)
            if recipient is None or b.definition(recipient)!=outer.result:
                continue
            final = only(b.peers(b.events[recipient]["at"],"Assignment"))
            if final is None or not column(b,b.events[final]["place"]["local"],t.m,1,field=True):
                continue
        for phrase in wording:
            hit = t.match(quote(phrase),quote(phrase),context=qualifier(b,i))
            if hit:
                b.record(evidence,[hit],"variant constructed and supplied to call",
                         via=(outer.result,final),unbound="fn")
                return


def update(b,i,parts):
    pack = b.events[i]
    agg = pack["aggregate"]
    to = pack["place"]["local"]
    a,z = b.site(i)["span"]
    for idx,n in parts.items():
        e = b.events[n]
        src = e["place"]["local"]
        if (e["place"]["projection"]!=[dict(field=idx)] or e["fields"]!=[agg["fields"][idx]]
                or b.v[src]["ty"]!=b.v[to]["ty"]):
            continue
        for t in b.overlays[0,src]:
            if t.m.role!="arrow" or not lane(b,i,t.m) or not b.binding(t.m,t.m.endpoints[1]):
                continue
            original,dest = (b.binding(t.m,h) for h in t.m.endpoints)
            if original.local!=src or dest.local!=to or t.m.line!=binding_end(b,i,dest):
                continue
            uses = [u for u in b.d.hir["use"] if u[4]==b.owner and a<=u[0]<u[1]<=z and
                    u[5:7]==(original.start,original.stop) and b.d.source[a:u[0]].rstrip().endswith(b"..")]
            lhs = part_name(b,i,idx,t.m)
            rhs = access_name(b,n,t.m,0)
            if len(uses)!=1 or not lhs or not rhs:
                continue
            hit = t.match(*arrow_phrase(b,n,rhs,lhs),context=qualifier(b,n))
            if not hit:
                continue
            if noncopy(e):
                effect = consequence(b,n,rhs,lhs,t.m.line)
                if effect:
                    b.record([n],[hit,effect],"field moved by struct update",
                         rows={binding_end(b,i,dest):"completed struct update"})
            elif e["k"]=="Copy" and e["copy_type"]:
                b.record([n],[hit],"field copied by struct update",
                         rows={binding_end(b,i,dest):"completed struct update"})
            break


def debugging(b,i,parts):
    if len(parts)!=1 or not macro_call(b,i) or macro_call(b,i)[1]!="dbg":
        return
    n = next(iter(parts.values()))
    start = b.definition(n)
    if start is None or b.events[start]["op"]!="Ref" or b.site(start)["macros"]:
        return
    a,z = b.site(i)["callsite"]
    x,y = b.site(start)["span"]
    if not a<x<y<z or not any(addr[4]==b.owner and addr[:2]==(x,y) for addr in b.d.hir["address"]):
        return
    issue = only(j for j in b.peers(b.events[start]["at"],"Borrow")
                 if issue_store(b,j)==start and b.events[j]["kind"]=="Shared")
    if issue is None:
        return
    for t,_ in anchors(b,b.events[issue]["place"]["local"]):
        name = access_name(b,issue,t.m)
        if not name or not on_site(b,issue,t.m) or not on_site(b,i,t.m):
            continue
        receipt = t.match(quote("dbg! receives an immutable reference to "+name+"."),
                          quote("dbg! borrows "+name+" immutably."),context=qualifier(b,issue))
        if receipt:
            b.record([issue,start,n],[receipt],"explicit reference supplied to dbg!")
            return


def construction(b):
    for j in b.kind["CallResult"]:
        if macro_call(b,j) and macro_call(b,j)[1]=="vec":
            vec(b,j)
    for i in b.kind["Assignment"]:
        e = b.events[i]
        agg = e.get("aggregate")
        if not agg or e["place"]["projection"]:
            continue
        parts = inputs(b,i)
        if parts is None:
            continue
        if agg["kind"]=="enum":
            forwarded_variant(b,i,parts)
        elif agg["kind"]=="struct" and b.root(e["place"]["local"]):
            update(b,i,parts)
        elif agg["kind"]=="tuple":
            debugging(b,i,parts)
