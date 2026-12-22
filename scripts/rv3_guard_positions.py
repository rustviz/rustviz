"""Match a guard restriction on a dot to the arm that creates its
RefForGuard value. The pattern is evaluated before the arm body. An
exit in a different arm is not evidence for the start of that borrow."""
import re

from rv3_borrows import issued
from rv3_contact import column, field_at
from rv3_transfers import operand, payload
from rv3_products import field_of
from rv3_link_guards import selected_lane
from rv3_observe import Body, only, pointer_targets
from rv3_paths import written_row
from rv3_words import clauses

full=re.compile(r"[Tt]he guard’s immutable borrow of (.*?) for (\w+) prevents reassignment\.")
plain=re.compile(r"[Tt]he guard borrows (.*?) immutably for (\w+)\.")
short=re.compile(r"[Tt]he guard borrows (.*?) immutably for (\w+), preventing reassignment\.")


def identity(b,n):
    ev=b.events[n]
    slot=ev["place"]
    l=slot["local"]
    name=b.root(l)
    if (not name or not b.v[l]["guard_ref"] or not b.v[l]["immutable_ref"]
            or slot["projection"] or b.site(n)["macros"]):
        return
    j=only(b.peers(ev["at"],"Assignment",slot))
    issue=issued(b,j) if j is not None else None
    if issue is None:
        return
    q=b.events[issue]
    if (q["kind"]!="Shared" or q["store"]!=slot or q["loan"] is None
            or b.site(issue)["span"]!=b.site(n)["span"]):
        return
    a,z=b.site(issue)["span"]
    g=only(v for v in b.d.hir["guard"] if v[4]==b.owner and v[7]<=a<z<=v[8])
    if (not g or not any(t[4]==name and a<=t[0]<t[1]<=z for t in b.d.hir["binding"])
            or not any(d["place"]==slot and d["name"]==name
                       and g[7]<=d["source"]["span"][0]<d["source"]["span"][1]<=g[8]
                       for d in b.v[l]["names"])):
        return
    leg=b.d.legs.get((b.owner,f"{g[5]}.{g[6]}"))
    if not leg or leg[-1]!="match" or leg[8:10]!=g[7:9] or not g[8]<=g[0]<g[1]:
        return
    if g[1]>leg[0]:
        # With matches! the arm body and the match both have the
        # invocation's callsite. The binding and guard are user input.
        macro=b.v[l].get("introducer")
        if (not macro or not macro["macros"] or macro["macros"][-1][1]!="matches"
                or list(leg[:2])!=macro["callsite"] or leg[:2]!=leg[4:6]
                or not leg[0]<=g[7] or g[1]>leg[1]):
            return
    return issue,j,g,name


def expanded_view(b,n):
    """The binding written inside a macro has a definition span in
    MIR while its HIR uses point at the invocation. Require one guard
    there, one expansion, one typed view and the exact stored place."""
    from rv3_borrows import macro_call
    ev=b.events[n]
    slot=ev["place"]
    v=b.v[slot["local"]]
    mac=macro_call(b,n)
    if (not mac or ev["k"]!="GuardView" or slot["projection"] or not v["guard_ref"]
            or not v["immutable_ref"] or not v.get("introducer")):
        return
    j=only(b.peers(ev["at"],"Assignment",slot))
    i=issued(b,j) if j is not None else None
    if i is None or any(macro_call(b,z)!=mac or b.site(n)!=b.site(z) for z in (i,j)):
        return
    loan=b.events[i]
    if (loan["store"]!=slot or loan["kind"]!="Shared" or loan["loan"] is None
            or loan["at"]!=ev["at"] or loan["place"]["projection"]==[]):
        return
    begin,end=b.site(n)["span"]
    name=only(q["name"] for q in v["names"] if q["place"]==slot and q["source"]==b.site(n))
    if not name or b.root(slot["local"])!=name or b.d.source[begin:end]!=name.encode():
        return
    intro=v["introducer"]
    if (intro["macros"]!=b.site(n)["macros"] or intro["callsite"]!=b.site(n)["callsite"]
            or not intro["span"][0]<=begin<end<=intro["span"][1]):
        return
    g=only(g for g in b.d.hir["guard"] if g[4]==b.owner and g[:2]==mac[2] and g[7:9]==mac[2])
    if (not g or g[6]!=0 or not any(u[:2]==u[5:7]==mac[2] and u[4]==b.owner and u[-1]==name
                                   for u in b.d.hir["use"])):
        return
    leg=b.d.legs.get((b.owner,f"{g[5]}.{g[6]}"))
    if not leg or leg[-1]!="match" or not leg[:2]==leg[4:6]==leg[8:10]==mac[2]:
        return
    return i,j,g,name


def lender(b,i,n,m):
    """Check the entire projected place, including the downcast and the
    selected input of an or-pattern. Two alternatives can have the same
    guard local, name, binding, line and lane."""
    q=b.events[i]
    local=q["place"]["local"]
    steps=q["place"]["projection"]
    simple=operand(b,i,m,None)
    if simple:
        return simple
    part=payload(b,i)
    if not part:
        return
    case,pos,v,field,rest=part
    if rest or not q["fields"]:
        return
    label=column(b,local,m,field=True)
    if not label:
        return
    prefix=steps[:pos]
    root=label.split(".")[0]
    if (prefix==["deref"] and root==label and len(q["fields"])==1
            and (b.v[local]["ref"] or b.v[local]["ty"].startswith("std::boxed::Box<"))):
        label="*"+label
    elif prefix:
        if len(q["fields"])!=pos+1 or not all(isinstance(x,dict) and "field" in x for x in prefix):
            return
        path=tuple(x["field"] for x in prefix)
        table=b.d.members[m.binding]
        if (any(field_at(table,path[:k+1])!=q["fields"][k] for k in range(pos))
                or label!=root+"."+table[path]):
            return
    elif root!=label:
        return
    which=q["fields"][-1]
    if not which.isdecimal():
        return which+" in the "+case[1]+" variant of "+label
    if which!=str(field):
        return
    if v["arity"]>1:
        return field_of(case[1]+"(…) in ",which)+label
    if case[1]=="Some" and b.v[b.events[n]["place"]["local"]]["ty"]=="&std::string::String":
        return "the String in "+label
    return "the "+case[1]+" part of "+label


def copied_binding(b,i,m,g,name):
    """The guard on an unprojected value can be shown on the binding
    created on success. Verify its MIR copy from the guard input and
    the HIR binding span on both declarations."""
    source=b.events[i]["place"]
    if source["projection"] or not m.binding or m.lane:
        return
    slot=m.binding.local
    if column(b,slot,m)!=name or slot==source["local"]:
        return
    start,stop=b.site(i)["span"]
    if (m.binding.start,m.binding.stop)!=(start,stop) or not (g[7]<=start<stop<=g[8]):
        return
    dest={"local":slot,"projection":[]}
    for k in b.kind["Assignment"]:
        e=b.events[k]
        if e["place"]!=dest or e["op"]!="Use" or b.site(k)["span"]!=[start,stop]:
            continue
        read=only(b.peers(e["at"],"Copy",source))
        if read is not None and b.events[read]["copy_type"]:
            return b.root(source["local"])


def on_attempt(b,g,m):
    if not selected_lane(b,g,m,g[6]) or not b.d.on_branch(m):
        return False
    if m.lane:
        return True
    # At a split the common column can also host the guard,
    # between two distinct success/failure dots. Check its center.
    def same_branch(other):
        return any(x.partition(".")[0]==str(g[5]) for x in other.split("/"))
    if same_branch(b.d.stroke_lanes.get(m.id,"")):
        return False
    centers=[float(pt.get("cx")) for node in b.d.panel.iter()
             if node.get("data-rv-id")==m.id and node.get("data-rv-kind")=="dot"
             for pt in node.iter() if pt.get("cx") is not None]
    return bool(centers) and all(x==b.d.axes.get(m.handle) for x in centers)


def introduced_before_release(b,i,t,src,k,z):
    # The restriction on this single guard slot precedes its end. Do
    # not identify an end by words alone when a second loan of the
    # same projected place could also be using this dot.
    q=b.events[i]
    if any(b.events[p]["place"]==q["place"] and p!=i and written_row(b,p)==t.m.line
           for p in b.kind["Borrow"]):
        return True
    end=re.compile(r"[Tt]he immutable borrow of "+re.escape(src)+r" ends\b")
    return all(not any(end.match(s) for _,s in seq[:at]) for seq,at in zip(t.words,(k,z)))


def guard_operand(b,targets):
    # A loan used *in* the guard (including its call receiver) need
    # not be a RefForGuard. Require a unique borrow of this whole
    # binding on this row, inside the written guard expression.
    for i in b.kind["Borrow"]:
        q=b.events[i]
        if q["kind"]!="Shared" or q["loan"] is None or q["place"]["projection"]:
            continue
        a,z=b.site(i)["span"]
        g=only(x for x in b.d.hir["guard"] if x[4]==b.owner and x[0]<=a<z<=x[1])
        if not g or b.site(i)["macros"]:
            continue
        row=written_row(b,i)
        if not row or any(j!=i and b.events[j]["place"]==q["place"] and written_row(b,j)==row
                          for j in b.kind["Borrow"]):
            continue
        local=q["place"]["local"]
        for t in targets:
            m=t.m
            if m.line!=row or m.role!="dot":
                continue
            label=column(b,local,m)
            if not label:
                continue
            token=re.escape(label)
            direct=re.compile(r"(\S+) borrows "+token+r" immutably\.")
            indirect=re.compile(r"Rust borrows "+token+r" immutably, then reborrows it for (.+)\.")
            def pair(s):
                if found:=direct.fullmatch(s):
                    return "immutable borrow of "+label+" for "+found[1]+"."
                if found:=indirect.fullmatch(s):
                    return "immutable borrow of "+label+", then reborrow for "+found[1]+"."
            k=only(j for j,(_,s) in enumerate(t.words[0]) if pair(s))
            if k is None:
                continue
            prefix,s=t.words[0][k]
            brief=pair(s)
            # Identical path constraints and call. Initial capital only
            # if this is a new sentence without a heading.
            z=only(j for j,(p,u) in enumerate(t.words[1]) if p==prefix and
                   u==(brief if prefix else brief[0].upper()+brief[1:]))
            ok=(z is not None and m.end==row and m.endpoints==(m.handle,None)
                and on_attempt(b,g,m) and introduced_before_release(b,i,t,label,k,z))
            if ok:
                b.d.stats["guard operand lane"]+=1
            else:
                b.d.flag(m,"guard operand lane",[i,g[5],g[6]])


def compact_pair(b,i,t,k):
    """Diagnostic only. A long path may leave room for just one
    sentence about the restriction, identical in the two styles.
    Check both the visible arm and the compiler path to the issuer.
    """
    from rv3_contact import qualifier
    m=t.m
    if (not m.hit or m.role!="dot" or not m.lane or not m.binding or not m.handle
            or m.symbols!=(m.column,"") or b.d.symbol_handles.get(m.column)!=m.handle
            or not m.id.startswith(m.column+"@L") or b.d.chosen.get(m.handle)!=m.binding
            or k>=len(t.words[1]) or t.words[0][k]!=t.words[1][k]):
        return
    prefix,text=t.words[0][k]
    match=short.fullmatch(text)
    if (not match or not prefix.startswith("On each pass where ")
            or not all(qualifier(b,i,distinguish=True)(m,seq,k,1) for seq in t.words)):
        return
    return match


def retry_pair(b,i,g,t,k):
    """A guard can be drawn at the centre of a reused column.

    Establish the assignment and lender in evidence(). Require a unique
    earlier guard in the same match, the earlier failure in both styles,
    and a code link to the actual declaration on this attempt.
    """
    from rv3_contact import qualifier
    m=t.m
    key=m.binding
    if (not m.hit or not key or m.lane or m.role!="dot" or not m.handle
            or not m.symbols[0] or m.symbols[1]
            or b.d.symbol_handles.get(m.symbols[0])!=m.handle
            or not m.id.startswith(m.symbols[0]+"@L")
            or key!=b.binding(m,m.handle) or key.local!=b.events[i]["place"]["local"]
            or k>=len(t.words[1]) or t.words[0][k]!=t.words[1][k]):
        return
    prior=only(x for x in b.d.hir["guard"] if x[4:6]==g[4:6] and x[6]+1==g[6])
    if not prior or not prior[8]<=prior[0]<prior[1]<=g[7]:
        return
    prefix,text=t.words[0][k]
    comparison=b.d.source[prior[0]:prior[1]].decode()
    if (not prefix.startswith("On each pass where ")
            or not prefix.endswith(" and ("+comparison+") is false, ")
            or not all(qualifier(b,i,distinguish=True)(m,seq,k,1) for seq in t.words)):
        return
    # The displayed subject can be the input enum or the local
    # reference bound by the pattern. Only that exact input or binding
    # can be used to verify the repeated dot.
    if b.events[i]["place"]["projection"]:
        if (b.d.chosen.get(m.handle)!=key or not column(b,key.local,m)
                or not any((a,z) in b.d.tokens[m.handle] and (owner,x,y)==(b.owner,key.start,key.stop)
                           for a,z,_,_,owner,x,y,*_ in b.d.hir["use"])):
            return
    elif (not g[7]<=key.start<key.stop<=g[8] or key.line!=m.line
            or (key.start,key.stop) not in b.d.tokens[m.handle]
            or column(b,key.local,m)!=f"{m.column}(L{m.line})"):
        return
    return short.fullmatch(text)


def evidence(b,n,t,*,diagnostic=False):
    x=identity(b,n)
    if not x and diagnostic:
        x=expanded_view(b,n)
    if not x:
        return
    i,j,g,name=x
    m=t.m
    l=b.events[i]["place"]["local"]
    display=column(b,l,m,field=True)
    if (m.line!=m.end or m.endpoints!=(m.handle,None)
            or not all(written_row(b,k)==m.line for k in (n,i,j))
            or not on_attempt(b,g,m)):
        return
    src=lender(b,i,n,m) if display else copied_binding(b,i,m,g,name)
    for k,(prefix,s) in enumerate(t.words[0]):
        a=full.fullmatch(s)
        if not a and diagnostic:
            a=compact_pair(b,i,t,k) or retry_pair(b,i,g,t,k)
        if not a:
            a=plain.fullmatch(s)
            if (not a or k+1>=len(t.words[0]) or t.words[0][k+1][1]!=
                    "You can’t reassign "+a[1]+" during the guard."):
                continue
        if not src or (src,name)!=a.groups():
            continue
        for z,(p,brief) in enumerate(t.words[1]):
            bmatch=short.fullmatch(brief)
            if (bmatch and prefix==p and a.groups()==bmatch.groups()
                    and (a.re is not short or k==z)
                    and introduced_before_release(b,i,t,src,k,z)):
                yield (k,z),(i,j,n),g


def paired_projected(b):
    """A guard on *box or a variant field, released on both outcomes.

    Require both cuts of this loan, not a second borrow of the source.
    The path on the first sentence governs the attempt. The next
    sentence covers both exits of the guard within that attempt.
    """
    from rv3_contact import qualifier
    from rv3_end_origins import both_exits

    for view in b.kind["GuardView"]:
        origin = identity(b, view)
        if not origin:
            continue
        i, store, g, name = origin
        q = b.events[i]
        local = q["place"]["local"]
        proj = q["place"]["projection"]
        if only(b.peers(q["at"], "GuardView", q["store"])) != view:
            continue
        ends = both_exits(b, i, g)
        if not ends or any(b.site(j)["macros"] for j in ends):
            continue
        if proj == ["deref"]:
            ty = b.v[local]["ty"]
            if (not ty.startswith("std::boxed::Box<") or not ty.endswith(">")
                    or b.v[q["store"]["local"]]["ty"] != "&" + ty[len("std::boxed::Box<"):-1]):
                continue
            variant = None
        else:
            part = payload(b, i)
            if not part or part[1] or part[4]:
                continue
            variant = part[0][1]
        for t in b.participants[local]:
            m = t.m
            if (m.role != "dot" or not column(b, local, m)
                    or any(written_row(b, j) != m.line for j in ends)):
                continue
            readings = list(evidence(b, view, t))
            if len(readings) != 1:
                continue
            (k, z), start, _ = readings[0]
            src = lender(b, i, view, m)
            if not src:
                continue
            head = "The guard’s immutable borrow of " + src + " for " + name
            expected = (" ends here on both paths.", " ends on both paths.")
            if not all(pos + 1 < len(seq) and seq[pos+1] == ("", head + suffix)
                       and qualifier(b, i)(m, seq, pos, 2)
                       for seq, pos, suffix in zip(t.words, (k, z), expected)):
                continue
            prefix = t.words[0][k][0]
            if variant is None:
                if not m.lane or prefix != "On this path, ":
                    continue
            elif prefix != f"When Rust matches {variant}, ":
                continue
            if not full.fullmatch(t.words[0][k][1]):
                continue
            pair = [(t.target, [k+n, 1], [z+n, 1]) for n in (0, 1)]
            b.record([*start, *ends], pair, "projected guard reference on both outcomes")


def inspect(d):
    pending={(k,style,idx) for k,m in enumerate(d.marks) if m.role=="dot"
             for style,rx in enumerate((full,short)) if "guard" in m.words[style]
             for idx,s in enumerate(clauses(m.words[style])) if rx.search(s) or style==0 and (plain.search(s) or short.search(s))}
    if not pending and not d.hir["guard"]:
        return
    targets=[t for t in pointer_targets(d) if t.m.role=="dot"]
    found={}
    for raw in d.bodies.values():
        b=Body(d,raw,targets)
        guard_operand(b,targets)
        for n in b.kind["GuardView"]:
            for t in targets:
                if "guard" not in t.m.words[0]:continue
                for pair,ids,g in evidence(b,n,t,diagnostic=True):
                    for style,idx in enumerate(pair):
                        found.setdefault((t.target,style,idx),set()).add((b.body,ids,g))
    for k,style,idx in sorted(pending):
        m=d.marks[k]
        if only(found.get((k,style,idx),())) is None:
            d.flag(m,"guard pattern and lane",[idx,clauses(m.words[style])[idx]],style)
        else:
            d.stats["guard pattern and lane"]+=1


def macro_copies(d, m, clause):
    """A source macro can expand to two copies on alternative paths.

    Resolve the invocation, all printed copy clauses and both sides
    of the expansion. A projection or another copy of the same spelling
    in a different expansion cannot supply this mark.
    """
    from rv3_borrows import macro_call
    from rv3_lane_fields import continued
    from rv3_words import clauses
    if (m.role not in ("dot","call") or not m.binding or not m.hit or m.line != m.end
            or m.endpoints != (m.handle,None) or m.symbols != (m.column,"")
            or d.columns.get(m.handle)!=m.column):
        return
    b=Body(d,d.bodies[m.binding.body],list(pointer_targets(d)))
    if b.binding(m,m.handle)!=m.binding:
        return
    hits=[i for i in b.kind["Copy"] if b.events[i]["copy_type"] and not b.events[i]["move_out"]
          and written_row(b,i)==m.line and b.events[i]["place"]["local"]==m.binding.local
          and b.rows[i]["lane"]=="normal" and operand(b,i,m,None)==m.column and macro_call(b,i)]
    if not 1<=len(hits)<=2:
        return
    mac=only({macro_call(b,i) for i in hits})
    if not mac or not any(g[4]==b.owner and g[:2]==mac[2] and g[7:9]==mac[2] for g in d.hir["guard"]):
        return
    if len(hits)==2:
        a,z=[b.events[i] for i in hits]
        if (a["place"]!=z["place"] or a["at"][0] in continued(b.raw,z)
                or z["at"][0] in continued(b.raw,a)):
            return
    claim=f"{mac[1]}! copies {m.column}."
    expected=[claim] if len(hits)==1 else ["On this path, "+claim,claim]
    if clause not in expected or any([s for s in clauses(words) if "! copies " in s]!=expected for words in m.words):
        return
    return "macro copy"
