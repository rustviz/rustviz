"""Check placement of scope sentences after implicit block results.

Resolve the written block and its tail in HIR and the result write and
end of storage in MIR. Read the two strings on the student-visible dot
independently of the producer's assignment of witnesses to marks.
"""
from collections import defaultdict
from rv3_inventory import loc
from rv3_observe import Body, only, pointer_targets
from rv3_departures import routes
from rv3_paths import written_row, check_path


def lexical(d, raw):
    ends = defaultdict(set)
    tails = {h[:2] for h in d.hir["tail"]}
    for a,z,first,last in d.hir["block"]:
        if d.source[z-1:z]==b"}":
            ends[z-1,z].add((a,z))
    outputs = defaultdict(dict)
    for n,e in enumerate(raw["events"]):
        if e["k"] not in ("Assignment","ScopeEnd"):
            continue
        k,j=e["at"]
        block=raw["blocks"][k]
        if block["cleanup"] or not block["real"] or e["place"]["projection"]:
            continue
        l=e["place"]["local"]
        site=raw["sites"][loc(e["at"])]
        if site["macros"] or site["lowering"] or site["callsite"]!=site["span"]:
            continue
        span=tuple(site["span"])
        if e["k"]=="Assignment":
            if not l:
                outputs[k][j]=span
            continue
        if (not l or site.get("ends_slot")!=l or span not in ends
                or raw["vars"][l]["needs_drop"] or raw["vars"][l]["guard_ref"]):
            continue
        prior=outputs[k].get(max((s for s in outputs[k] if s<j),default=None))
        if not prior:
            continue
        x,y=prior
        if any(h[0]<=x<y<=h[1] for k in ("return","jump") for h in d.hir[k]):
            continue
        if prior in ends[span]:
            yield n,"block"
        elif prior in tails:
            containing=[(a,z) for seq in ends.values() for a,z in seq if a<x<y<z]
            if min(containing,key=lambda p:p[1]-p[0],default=None) in ends[span]:
                yield n,"tail"


def block_test(b, case):
    from rv3_short_circuit import operator
    from rv3_paths import spelling
    _,val,k,_,_=case
    test=b.blocks[k]
    slot=test.get("tested")
    if not slot or slot["projection"]:
        return
    n=only(i for i in b.defs[slot["local"]] if b.events[i]["place"]==slot)
    if n is None:
        return
    e=b.events[n]
    use=only(q for q in b.peers(test["end"],"Move",slot)
             if b.events[q].get("op")=="SwitchInt")
    if (e.get("op")!="Operator" or e.get("operator") not in operator
            or e.get("type")!="bool" or use is None or b.definition(use)!=n
            or e["at"][0]!=k or e["at"][1]>=test["end"][1]):
        return
    outer=tuple(b.sites[loc(test["end"])]["span"])
    if outer not in {h[:2] for h in b.d.hir["block"]} or not spelling(b,k):
        return
    tail=tuple(b.site(n)["span"])
    if (not outer[0]<tail[0]<tail[1]<outer[1] or b.site(n)["macros"]
            or tail not in {h[:2] for h in b.d.hir["tail"]}
            or tail not in {h[:2] for h in b.d.hir["operation"] if h[4]==b.body and h[-1]=="binary"}
            or any(outer[0]<a<tail[0]<tail[1]<z<outer[1] for a,z,*_ in b.d.hir["block"])):
        return
    expr=" ".join(b.d.source[slice(*tail)].decode().split())
    if " "+operator[e["operator"]]+" " not in expr:
        return
    return expr if val else f"({expr}) is false"


def tuple_source(b, choice):
    """Recover the source of a dereferenced field of a match tuple."""
    disc=b.events[choice[4]]
    src=disc["input"]
    path=src["projection"]
    if (len(path)!=2 or path[1]!="deref" or not isinstance(path[0],dict)
            or "field" not in path[0]):
        return
    index=path[0]["field"]
    write=only(b.defs[src["local"]])
    if write is None:
        return
    make=b.events[write]
    if ((make.get("aggregate") or {}).get("kind")!="tuple" or make["place"]["projection"]
            or make["at"][0]!=disc["at"][0] or make["at"][1]>=disc["at"][1]):
        return
    arg=only(j for j in b.at[loc(make["at"])] if b.events[j].get("op")=="Aggregate"
             and b.events[j].get("ordinal")==index and b.events[j]["k"]=="Move")
    if arg is None:
        return
    init=b.definition(arg)
    if init is None or b.events[init].get("op")!="Ref":
        return
    borrowed=only(b.events[j]["place"] for j in b.at[loc(b.events[init]["at"])]
                  if b.events[j]["k"]=="Borrow")
    if borrowed and not borrowed["projection"]:
        return b.root(borrowed["local"])


def first_match(b, i):
    """Check the receipt from slice::first, then prove the full partition
    ending at the shared scope dot without consulting its tooltip."""
    from rv3_paths import direct_outcome, outcomes
    from rv3_scope_exits import forced
    import re
    l = b.events[i]["place"]["local"]
    if not b.v[l].get("immutable_ref") or not b.v[l].get("pattern"):
        return
    pair = [n for n in b.users[l] if b.events[n]["k"] == "ScopeEnd" and b.rows[n]["lane"] == "normal"]
    if len(pair) != 2 or i not in pair or len({tuple(b.site(n)["span"]) for n in pair}) != 1:
        return
    ends = {b.events[n]["at"][0] for n in pair}
    ok = only(k for k in ends if len(outcomes(b, k)) == 3)
    fail = only(k for k in ends if len(outcomes(b, k)) == 1)
    if ok is None or fail is None:
        return
    first, = outcomes(b, fail)
    middle = only(t for t in outcomes(b, ok) if t[:2] == ("bool", True))
    last = only(t for t in outcomes(b, ok) if t != first and t[:2] == ("variant", "Some"))
    if (first[:2] != ("variant", "Some") or first not in outcomes(b, ok) or not middle or not last
            or b.sites[loc(b.blocks[first[2]]["end"])]["span"] != b.v[l]["pattern"]["span"]):
        return
    def other(t):
        return only(direct_outcome(b, t[2], k) for k, j in b.blocks[t[2]]["targets"]
                    if not j and k != t[3] and k not in b.blocks[t[2]].get("invalid", ()))
    mid_no, last_no = other(middle), other(last)
    slot = b.events[first[4]]["input"]
    recv = only(b.defs[slot["local"]])
    bind = only(b.defs[l])
    if (slot["projection"] or recv is None or bind is None
            or b.events[recv]["k"] != "CallResult"
            or b.events[recv].get("callee") != "core::slice::<impl [T]>::first"
            or b.events[recv]["place"] != slot
            or not b.v[slot["local"]]["ty"].startswith("std::option::Option<&")
            or b.events[bind]["k"] != "Assignment"
            or b.events[bind]["place"]["projection"]
            or not any(b.events[n]["k"] == "Copy" and b.events[n]["place"] ==
                       dict(local=slot["local"], projection=[{"downcast": 1}, {"field": 0}])
                       for n in b.at[loc(b.events[bind]["at"])])
            or not mid_no or mid_no[:2] != ("bool", False) or not last_no or last_no[:2] != ("variant", "None")):
        return
    a, z = b.site(recv)["span"]
    written = b.d.source[a:z].decode()
    allotted = [(b.events[recv]["at"][0], first[2]), (first[3], b.events[bind]["at"][0]),
                 (b.events[bind]["at"][0], middle[2]), (middle[3], last[2]),
                 (last[3], ok), (last_no[3], fail), (mid_no[3], fail)]
    if (re.fullmatch(r"\w+\.first\(\)", written) and all(forced(b, x, y) for x, y in allotted)
            and sum(b.source(j) == written and b.blocks[b.events[j]["at"][0]].get("call_source") == "Normal"
                    for j in b.kind["CallResult"]) == 1):
        return f"When {written} returns Some, "



def test(b, i, m, p):
    from rv3_paths import outcomes, backward, lowered
    if p == f"If {m.column} is bound, ":
        from rv3_optional_binding import conditional
        return i in (conditional(b, m) or ())
    if p.endswith(".first() returns Some, "):
        return p == first_match(b, i)
    if check_path(b,i,m,p):
        return True
    if not b.d.on_branch(m):
        return False
    choices=outcomes(b,b.events[i]["at"][0])
    parent=None
    if b.raw["kind"]=="Closure" and b.raw["name"].endswith("::{closure#0}"):
        name=b.raw["name"].rsplit("::",1)[0].split("::")[-1]
        if len(b.v)>2 and b.v[1]["ty"]=="{async fn body of "+name+"()}" and b.v[2]["ty"]=="std::future::ResumeTy":
            parent=name
            if p==f"While polling {parent}’s future, ":
                return True
    for a in choices:
        if a[0]=="bool":
            place=b.blocks[a[2]].get("tested")
            if place and not place["projection"] and b.v[place["local"]]["ty"]=="bool":
                name=b.root(place["local"])
                if name and p==f"When {name} is {str(a[1]).lower()}, ":
                    return True
        if a[0]!="variant":
            continue
        if (origin:=tuple_source(b,a)) and p==f"When {origin} is {a[1]}, ":
            return True
        if parent and a[1]=="Ready" and lowered(b,a,"Await"):
            if p==f"While polling {parent}’s future, when .await completes, " and any(
                    b.blocks[v].get("callee")=="std::future::Future::poll"
                    and b.blocks[v]["end"]==[v,j] and [a[2],0] in b.blocks[v]["targets"]
                    for v,j in b.pred[a[2],0]):
                return True
        for z in choices:
            if z==a or backward(b,z[2],a[2])!=a[3]:
                continue
            if z[0]=="bool":
                term=block_test(b,z)
                if term and p==f"When matching {a[1]} and {term}, ":
                    return True
            if z[0]=="variant" and p==f"In the ({a[1]}, {z[1]}) arm, ":
                parts=[b.events[q[4]]["input"] for q in (a,z)]
                if (parts[0]["local"]==parts[1]["local"] and b.site(a[4])["span"]==b.site(z[4])["span"]
                        and all(src["projection"]==[{"field":idx},"deref"] for idx,src in enumerate(parts))):
                    return True
    return False


later="When the first Some matches but a later test fails, "


def failed_chain(b, i):
    """Resolve the three tests in source order, then check each way
    to reach the exit. The failed second match bypasses the comparison."""
    from rv3_paths import backward, direct_outcome, outcomes
    from rv3_scope_exits import forced
    event=b.events[i]
    l=event["place"]["local"]
    end=event["at"][0]
    if event["k"]!="ScopeEnd" or not b.v[l].get("pattern"):
        return
    sibling=only(n for n in b.users[l] if b.events[n]["k"]=="ScopeEnd"
                 and n!=i and b.rows[n]["lane"]=="normal")
    if sibling is None or b.site(i)["span"]!=b.site(sibling)["span"]:
        return
    passed=b.events[sibling]["at"][0]
    if passed==end:
        return
    pattern=tuple(b.v[l]["pattern"]["span"])
    def span(k):
        return tuple(b.sites[loc(b.blocks[k]["end"])]["span"])
    choices=outcomes(b,passed)
    a=only(t for t in choices if t[:2]==("variant","Some") and span(t[2])==pattern)
    bind=only(b.defs[l])
    if (not a or bind is None or b.events[bind]["k"]!="Assignment"
            or not forced(b,a[3],b.events[bind]["at"][0]) or backward(b,end,a[2])!=a[3]):
        return
    def missing(t):
        return only(direct_outcome(b,t[2],k) for k,j in b.blocks[t[2]]["targets"]
                    if not j and k!=t[3] and k not in b.blocks[t[2]].get("invalid",()))
    binary={u[:2]:u for u in b.d.hir["operation"] if u[4]==b.body and u[-1]=="binary"}
    def conjunction(op):
        return op and b.d.source[op[7]:op[10]].strip()==b"&&"
    for h in b.d.hir["leg"]:
        if h[4]!=b.body or h[-1]!="if" or h[1]!=b.site(i)["span"][1]:
            continue
        outer=binary.get(h[11:13])
        if not conjunction(outer):
            continue
        inner=binary.get(outer[6:8])
        if not conjunction(inner) or not inner[6]<=pattern[0]<pattern[1]<=inner[7]:
            continue
        mid=only(t for t in choices if t[:2]==("variant","Some")
                 and inner[10]<=span(t[2])[0]<span(t[2])[1]<=inner[11])
        last=only(t for t in choices if t[:2]==("bool",True) and span(t[2])==outer[10:12])
        if not mid or not last:
            continue
        p,q=missing(mid),missing(last)
        if not p or p[:2]!=("variant","None") or not q or q[:2]!=("bool",False):
            continue
        if not all("std::option::Option<" in b.v[b.events[t[4]]["input"]["local"]]["ty"]
                   and {v["name"] for v in b.events[t[4]]["variants"]}=={"Some","None"}
                   for t in (a,mid)):
            continue
        slot=b.blocks[last[2]]["tested"]
        n=only(b.defs[slot["local"]])
        if (n is None or b.events[n].get("op")!="Operator" or b.events[n]["type"]!="bool"
                or b.events[n]["place"]!=slot or tuple(b.site(n)["span"])!=outer[10:12]):
            continue
        if (forced(b,b.events[bind]["at"][0],mid[2]) and forced(b,mid[3],last[2])
                and forced(b,p[3],end) and forced(b,q[3],end)
                and forced(b,last[3],passed)):
            return sibling


def check_failures(b, targets, receipts):
    from rv3_contact import column
    expected={}
    for i in b.kind["ScopeEnd"]:
        if b.rows[i]["lane"]!="normal" or not b.root(b.events[i]["place"]["local"]):
            continue
        if failed_chain(b,i) is not None:
            expected[i]=set()
    for t in targets:
        m=t.m
        if not m.binding or m.binding.body!=b.body:
            continue
        for s,seq in enumerate(t.words):
            for p,word in seq:
                if p!=later:
                    continue
                n=only(i for i in expected if b.events[i]["place"]["local"]==m.binding.local)
                name=column(b,m.binding.local,m)
                if (n is None or not name or word!=name+(" goes out of scope."," leaves scope.")[s]
                        or m.role!="dot" or m.endpoints!=(m.handle,None) or not b.d.on_branch(m)
                        or m.line!=m.end or m.line!=written_row(b,n)
                        or not routes(b.d,b.raw).lane(m,b.site(n)["span"])
                        or s in expected[n]):
                    b.d.flag(m,"later test failure",[b.body,n,p,word],s)
                    continue
                receipts.append((m.id,s,p,"later",b.body,n,m.binding.local,word))
                expected[n].add(s)
                b.d.stats["checked later failure"]+=1
    for n,found in expected.items():
        l=b.events[n]["place"]["local"]
        for s in {0,1}-found:
            mark=next((t.m for t in b.participants[l] if t.m.role=="dot"
                       and t.m.line==written_row(b,n)),None)
            if mark:
                b.d.flag(mark,"missing later test failure",[b.body,n,l],s)
            else:
                b.d.stats["unplaced later failure"]+=1


def inspect(d):
    from rv3_optional_binding import inspect as check_optional
    check_optional(d)
    todo={k: list(lexical(d,b)) for k,b in d.bodies.items()}
    if not any(todo.values()):
        return
    receipts=[]
    targets=list(pointer_targets(d))
    for k,pairs in todo.items():
        if not pairs:
            continue
        b=Body(d,d.bodies[k],targets)
        paths=routes(d,d.bodies[b.owner])
        if d.hir["operation"]:
            check_failures(b,targets,receipts)
        for source,kind in pairs:
            expected=b.raw["events"][source]
            i=only(j for j in b.at[loc(expected["at"])] if b.events[j]==expected)
            if i is None:
                raise ValueError((k,source,expected))
            l=b.events[i]["place"]["local"]
            name=b.root(l)
            if not name or b.rows[i]["lane"]!="normal":
                continue
            candidates=[v for v in d.bindings[name] if v.body==k and v.local==l]
            key=only(candidates)
            if not key:
                continue
            row=written_row(b,i)
            homes=[h for h,keys in d.declared.items() if key in keys and d.columns.get(h)==name]
            if not homes:
                continue
            # A neutral end-of-scope sentence may accompany an
            # account of initialization on another path, even on
            # this same dot. Do not let it replace the latter.
            same=[n for n in b.users[l] if b.events[n]["k"]=="ScopeEnd"
                  and b.rows[n]["lane"]=="normal"]
            selected=[]
            for s,ending in enumerate((" goes out of scope."," leaves scope.")):
                plain=(f"the scope for {name} ends here.",f"end of scope for {name}.")[s]
                found=[]
                matches=[]
                for t in targets:
                    m=t.m
                    if m.handle not in homes or m.column!=name:
                        continue
                    if "If the guard fails on L" in m.words[s] and m.binding == key:
                        from rv3_guard_ends import pair
                        if (retired := pair(b, m)) and i in retired[s]:
                            phrase, _ = retired[s][i]
                            matches.append((m, phrase, False))
                    if (" is bound and the condition finishes without returning early, " in m.words[s]
                            and not b.v[l]["needs_drop"] and b.v[l]["copy_type"]):
                        from rv3_scope_exits import let_outcomes
                        if i in (let_outcomes(b,m) or ()):
                            matches.append((m,"condition",False))
                    if " goes out of scope on both paths." in m.words[s]:
                        from rv3_scope_exits import receipt, after_question
                        proof=receipt(b,t)
                        if (proof and i in proof[0]) or i in (after_question(b,t) or ()):
                            matches.append((m,"both",False))
                    from rv3_contact import declaration_name
                    display=declaration_name(b,key,m.handle,name)
                    if not display:
                        continue
                    for p,word in t.words[s]:
                        neutral=word[:1].lower()+word[1:]==plain
                        if word!=display+ending and not (neutral and same==[i]):
                            continue
                        good_lane=paths.lane(m,b.site(i)["span"])
                        good_path=test(b,i,m,p)
                        found.append((m,p,good_lane,good_path))
                        if (m.role=="dot" and m.endpoints==(m.handle,None)
                                and m.binding in (None,key) and m.line==m.end==row
                                and good_lane and good_path):
                            matches.append((m,p,neutral))
                if hit:=only(matches):
                    d.stats["lexical "+kind+" result"]+=1
                    selected.append(hit)
                    display=name if hit[1]=="both" else declaration_name(b,key,hit[0].handle,name)
                    visible = plain if hit[2] else display+ending
                    if "If the guard fails on L" in hit[0].words[s] and hit[1].startswith("If the guard"):
                        from rv3_guard_ends import pair
                        visible = pair(b,hit[0])[s][i][1]
                    receipts.append((hit[0].id,s,hit[1],kind,k,i,l,visible))
                else:
                    mark=next((m for m,p,_,_ in found if m.binding==key),None)
                    if mark is None:
                        mark=next((m for m,p,_,_ in found),None)
                    if mark is None:
                        mark=next((m for m in d.marks if m.handle in homes and m.line==row),None)
                    if mark is None:
                        mark=next((m for m in d.marks if m.handle in homes),None)
                    if mark is None:
                        d.stats["no lexical "+kind+" target"]+=1
                    else:
                        d.flag(mark,"lexical "+kind+" result",
                            [k,i,l,row,[(m.line,p,a,c,m.binding and m.binding.local)
                                        for m,p,a,c in found]],s)
            if len(selected)==2:
                (a,p,x),(z,q,y)=selected
                if a.id!=z.id or p!=q or x!=y:
                    d.flag(a,"lexical end differs between styles",[k,i,l,row,a.id,p,z.id,q])
    return receipts
