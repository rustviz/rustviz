"""Observe a raw address or a conversion at the receiving binding.

A RawPtr through a staged Ref is different from a direct raw borrow.
A cast with another pointee has its own move from a private temporary.
"""
from rv3_borrows import issued, erased
from rv3_contact import anchors, on_site, resolved_use, qualifier
from rv3_observe import only, quote


def pointer(ty):
    if ty.startswith(("*const ", "*mut ")):
        mode,pointee=ty.split(" ",1)
        return mode+" "+("String" if pointee=="std::string::String" else pointee)


def address_site(b,n):
    site=b.site(n)
    return (not site["macros"] and site["span"]==site["callsite"]
            and only(h for h in b.d.hir["address"] if h[4]==b.owner and list(h[:2])==site["span"]))


def slot(b,n):
    """Validate a raw assignment or a following PtrToPtr or Use."""
    e=b.events[n]
    p=e["place"]
    l=p["local"]
    v=b.v[l]
    src=e.get("input")
    if (p["projection"] or not src or e["op"]!="RawPtr" or not v["copy_type"] or not address_site(b,n)
            or v["ty"]!=erased(e["type"]) or not pointer(v["ty"])):
        return
    if v["user"]:
        return n, None
    if not b.scratch(l) or only(b.defs[l])!=n:
        return
    j=only(b.users[l])
    if j is None or b.definition(j)!=n:
        return
    m=b.events[j]
    block,i=e["at"]
    if (m["k"]!="Move" or m["op"] not in ("Use","Cast") or m["place"]!=p
            or m["type"]!=e["type"] or not m["copy_type"] or len(m["move_out"])!=1
            or m["ordinal"]!=0 or m["at"]!=[block,i+1]):
        return
    k=only(b.peers(m["at"],"Assignment"))
    if k is None:
        return
    to=b.events[k]
    var=b.v[to["place"]["local"]]
    ty=var["ty"]
    x,y=b.site(k)["span"]
    a,z=b.site(n)["span"]
    if (to["op"]!=m["op"] or to["place"]["projection"] or to["place"]==p
            or not var["user"] or ty!=erased(to["type"]) or not pointer(ty)
            or (m["op"]=="Use" and ty!=v["ty"]) or b.site(k)["macros"]
            or b.site(k)["span"]!=b.site(j)["span"] or not x<=a<z<=y):
        return
    return k,j


def from_reference(b,n):
    e=b.events[n]
    src=e["input"]
    t=src["local"]
    v=b.v[t]
    if src["projection"]!=["deref"] or not b.scratch(t) or not v["ref"]:
        return
    r=only(b.defs[t])
    if r is None or not b.reaches(r,n):
        return
    k=issued(b,r)
    if k is None:
        return
    x=b.events[k]
    place=x["place"]
    l=place["local"]
    block,i=e["at"]
    kind="&" if x["kind"]=="Shared" else "&mut "
    ty=erased(e["type"])
    expected=("*const " if kind=="&" else "*mut ")+b.v[l]["ty"]
    if (place["projection"] or x["loan"] is None or x["at"]!=[block,i-1] or x["store"]!={"local":t,"projection":[]}
            or expected!=ty or v["ty"]!=kind+b.v[l]["ty"] or b.site(k)["span"]!=b.site(n)["span"]
            or b.site(k)["macros"]):
        return
    return k,r


def receipts(b,n):
    out=slot(b,n)
    if not out:
        return
    dest,transfer=out
    e=b.events[n]
    ids=[n,dest,transfer]
    via=[]
    ty=erased(e["type"])
    p=e["input"]
    target=b.events[dest]["place"]["local"]
    if not p["projection"] and dest==n:
        l=p["local"]
        x=b.root(l)
        mode,pointee=ty.split(" ",1)
        if not x or b.v[l]["ty"]!=pointee or not resolved_use(b,l,b.site(n)["span"],False):
            return
        expr=f"&raw {mode[1:]} {x}"
        if b.source(n,"span")!=expr:
            return
        full=f"{expr} takes the address of {x} without borrowing it."
        brief=f"{expr} takes {x}’s address without a borrow."
    else:
        route=from_reference(b,n)
        if not route:
            return
        k,r=route
        l=b.events[k]["place"]["local"]
        x=b.root(l)
        if not x or not resolved_use(b,l,b.site(n)["span"],False):
            return
        expr=("&mut " if ty.startswith("*mut ") else "&")+x
        if b.source(n,"span")!=expr:
            return
        via.extend([k,r])
        full=f"Rust converts {expr} to {pointer(ty)}"
        brief=f"{expr} as {pointer(ty)}"
        if b.events[dest]["op"]=="Cast":
            kind=pointer(b.v[target]["ty"])
            full+=f", then casts that pointer to {kind}"
            brief+=f", then as {kind}"
        full+="."
        brief+="."
    for t,name in anchors(b,target):
        if name!=b.root(target) or not on_site(b,n,t.m) or not on_site(b,dest,t.m):
            continue
        hit=t.match([quote(f"{name} now holds a raw pointer."),quote(full)],
                    [quote(f"{name} holds a raw pointer."),quote(brief)],context=qualifier(b,dest))
        if hit:
            b.record(ids,[hit],"typed pointer formation and receipt",via=via,related=[l])
            return


def write(b,n):
    """Write through a just-formed raw pointer to a dereference."""
    e=b.events[n]
    p=e["place"]
    src=e.get("input")
    l=p["local"]
    if (not src or src["projection"]!=["deref"] or p["projection"] or not b.scratch(l)
            or not address_site(b,n) or not e["type"].startswith("*mut ") or b.v[l]["ty"]!=erased(e["type"])):
        return
    h=src["local"]
    who=b.root(h)
    pointee=b.v[l]["ty"][5:]
    if (not who or not b.v[h]["ref"] or b.v[h]["immutable_ref"]
            or b.v[h]["ty"]!="&mut "+pointee or not resolved_use(b,h,b.site(n)["span"],False)):
        return
    block,i=e["at"]
    dest=only(b.peers([block,i+1],"Assignment",dict(local=l,projection=["deref"])))
    if dest is None or set(b.defs[l])!={n,dest}:
        return
    x=b.events[dest]
    if x["op"]!="Use" or erased(x["type"])!=pointee:
        return
    movement=only(b.peers(x["at"],"Move"))
    if movement is None:
        return
    m=b.events[movement]
    if (m["op"]!="Use" or m["ordinal"]!=0 or m["place"]["projection"] or len(m["move_out"])!=1
            or erased(m["type"])!=pointee):
        return
    position=b.definition(movement)
    if position is None:
        return
    j=issued(b,position)
    if j is None:
        return
    reborrow=b.events[j]
    xref=reborrow["place"]
    if (reborrow["kind"]!="Shared" or xref["projection"]!=["deref"] or not b.scratch(xref["local"])
            or reborrow["at"][0]!=block or reborrow["at"][1]>=i):
        return
    prior=only(b.defs[xref["local"]])
    if prior is None or not b.reaches(prior,j):
        return
    k=issued(b,prior)
    if k is None:
        return
    borrow=b.events[k]
    source=borrow["place"]
    arg=b.root(source["local"])
    if (borrow["kind"]!="Shared" or borrow["loan"] is None or source["projection"]
            or not arg or borrow["at"]!=[block,reborrow["at"][1]-1]
            or b.site(k)["span"]!=b.site(j)["span"] or not address_site(b,k)
            or not resolved_use(b,source["local"],b.site(k)["span"],False)):
        return
    a,z=b.site(dest)["span"]
    if not all(a<=b.site(u)["span"][0]<b.site(u)["span"][1]<=z for u in (n,k)):
        return
    for t,name in anchors(b,h,("dot","call")):
        if name!=who or not on_site(b,n,t.m) or not on_site(b,dest,t.m):
            continue
        hit=t.match(quote(f"Rust forms &raw mut *{who} and writes &{arg} through that pointer."),
                    quote(f"Raw pointer &raw mut *{who} for storing &{arg}."),context=qualifier(b,n))
        if hit:
            b.record([n,dest,movement],[hit],"raw dereference used immediately for assignment",
                     via=[k,prior,j,position],related=[h,source["local"]])
            return


def stored(b):
    for n in b.kind["Assignment"]:
        if b.events[n]["op"]=="RawPtr":
            receipts(b,n)
            write(b,n)
