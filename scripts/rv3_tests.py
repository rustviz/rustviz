"""Recognize a copy into a test and a real borrow used to evaluate a guard."""
from rv3_inventory import loc
from rv3_borrows import edge_matches, issue_store
from rv3_contact import anchors, access_name, on_site, qualifier
from rv3_paths import guard_text, outcomes, lowered, check_path
from rv3_observe import only, quote, READS, LEND
from rv3_transfers import using


def tests(b):
    for i in b.kind["Copy"]:
        if b.reasons[i] or b.rows[i]["rule"]:
            continue
        e = b.events[i]
        l = e["place"]["local"]
        if not b.root(l) or not e["copy_type"]:
            continue
        stage = only(b.peers(e["at"],"Assignment"))
        if e["op"]=="Use" and stage is not None and using(b,stage)==i:
            slot = b.events[stage]["place"]
            temp = slot["local"]
            if (not b.scratch(temp) or slot["projection"] or only(b.defs[temp])!=stage):
                continue
            consumers = [k for k in b.users[temp] if b.events[k]["k"] in READS|LEND]
            if not consumers or not all(
                    b.rows[k]["rule"] in ("C8","C2") and b.events[k]["place"]==slot and
                    b.events[k].get("op") in ("Operator","ArithmeticCheck","SwitchInt")
                    and b.reaches(stage,k) for k in consumers):
                continue
        elif e["op"]=="SwitchInt":
            switch = b.blocks[e["at"][0]]
            if switch.get("tested")!=e["place"] or e["at"]!=switch["end"]:
                continue
        else:
            continue
        if any(q!=i and b.events[q]["place"]==e["place"] and b.site(q)["line"]==b.site(i)["line"]
               and b.events[q]["op"]==e["op"] and not b.rows[q]["rule"] for q in b.kind["Copy"]):
            continue
        for t,name in anchors(b,l):
            if not on_site(b,i,t.m) or access_name(b,i,t.m)!=name:
                continue
            if e["op"]=="SwitchInt":
                content = t.match("[Tt]his test reads "+quote(name+" by copying it."),
                                  "[Tt]his test copies "+quote(name+"."),context=qualifier(b,i))
            else:
                value = "immutable reference" if b.v[l]["immutable_ref"] else "value"
                content = t.match("[Tt]his copies the "+value+" in "+quote(name+"."),
                                  "[Cc]opy from "+quote(name+"."),context=qualifier(b,i))
            if content:
                b.record([i,stage],[content],"copy into test or checked operator")
                break
    for row in b.kind["GuardView"]:
        if not b.rows[row]["rule"]:
            guard(b,row)


def guard(b,row):
    view = b.events[row]
    slot = view["place"]
    var = b.v[slot["local"]]
    if slot["projection"] or not var["guard_ref"] or not var["immutable_ref"]:
        return
    i = only(j for j in b.peers(view["at"],"Borrow") if b.events[j]["store"]==slot)
    if i is None or issue_store(b,i) is None:
        return
    issue = b.events[i]
    if issue["kind"]!="Shared" or issue["loan"] is None:
        return
    l = issue["place"]["local"]
    a,z = b.site(i)["span"]
    locator = only(u for u in b.d.hir["guard"] if u[4]==b.owner and u[7]<=a<z<=u[8])
    if not locator:
        return
    switch = only(k for k,x in enumerate(b.blocks) if x["real"] and x.get("switch")
                  and guard_text(b,k) and b.sites[loc(x["end"])]["span"]==list(locator[:2]))
    for t,name in anchors(b,l):
        if (not on_site(b,row,t.m) or access_name(b,i,t.m)!=name
                or b.d.stroke_lanes.get(t.m.id, t.m.lane) != t.m.lane):
            continue
        full = [quote("The guard borrows "+name+" immutably."),
                quote("You can’t reassign "+name+" during the guard.")]
        short = quote("The guard’s immutable borrow prevents reassigning "+name+".")
        proof = t.match(full,short,context=qualifier(b,i))
        if not proof:
            continue
        b.record([row,i,issue_store(b,i)],[proof],"guard reference restricts the scrutinee")
        if switch is None:
            return
        endings = [n for n in b.kind["LoanEnd"] if edge_matches(b,i,n)]
        branches = {}
        for n in endings:
            e = b.events[n]
            if not on_site(b,n,t.m):
                continue
            if e["at"]==b.blocks[switch]["end"]:
                to = e["successor"][0]
            else:
                to = e["at"][0]
                if e["successor"]!=[to,e["at"][1]+1] or b.pred[to,0]!={tuple(b.blocks[switch]["end"])}:
                    continue
            branches[to] = n
        if (len(branches)==2 and set(branches)=={k for k,_ in b.blocks[switch]["targets"]}):
            end = quote("The immutable borrow of "+name+" ends")
            hit = t.match(end+" here on both paths[.]",end+" on both paths[.]",context=qualifier(b,i))
            if hit:
                b.record(branches.values(),[proof,hit],"loan ends at guard success and failure")
        return


def ends_at_branch(b,n,i):
    """The header's test line can differ from the selected arm."""
    edge = b.events[n]
    bb = edge["at"][0]
    if edge["at"]!=b.blocks[bb]["end"]:
        return
    nxt = edge["successor"][0]
    q = b.events[i]
    l = q["place"]["local"]
    kind = "immutable" if q["kind"]=="Shared" else "mutable"
    x,y = b.site(n)["span"]
    for t,name in anchors(b,l):
        if access_name(b,i,t.m)!=name:
            continue
        stem = "[Tt]he "+kind+" borrow of "+quote(name)+" ends"
        prefix = None
        if t.m.lane:
            leg = b.d.legs.get((b.owner,t.m.lane.split("/")[-1]))
            if not leg or leg[-1]!="match" or t.m.line!=leg[10] or not (leg[4]<=x<y<=leg[5]):
                continue
            title = b.d.source[leg[8]:leg[9]].decode().split("(")[0].strip().split("::")[-1]
            if not any(k==bb and to==nxt and a=="variant" and v==title
                       for a,v,k,to,_ in outcomes(b,nxt)):
                continue
            prefix = "In the "+title+" arm, "
        elif ("Desugaring(ForLoop)" in b.site(n)["lowering"]
              and any(u[:2]==(x,y) and u[4]==b.owner and t.m.line==u[3] for u in b.d.hir["cycle"])
              and any(v[1]=="None" and lowered(b,v,"ForLoop") for v in outcomes(b,bb))
              and b.blocks[bb]["targets"]==[edge["successor"]]):
            prefix = "After the loop, "
        if not prefix:
            continue
        def correct(m,seq,k,width):
            return (seq[k][0]==prefix and check_path(b,n,m,prefix,edge=nxt if t.m.lane else None))
        receipt = t.match(stem+" here[.]",stem+"[.]",context=correct)
        if receipt:
            b.record([n],[receipt],"end on selected arm or loop exit",
                         rows={t.m.line:"match arm entry" if t.m.lane else "for loop exit"})
            return
