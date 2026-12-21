"""Independently read pointer operands on existing product receipts."""
from rv3_borrows import erased
from rv3_contact import anchors, on_site, qualifier, resolved_use
from rv3_members import position
from rv3_observe import only, quote
from rv3_pointer_receipts import address_site, from_reference, pointer
from rv3_receipts import inputs


def field(b,i):
    """Match the numbered MIR operand to its written field or HIR tuple position."""
    e=b.events[i]
    p=e["place"]
    l=p["local"]
    if not b.scratch(l) or p["projection"] or b.site(i)["macros"]:
        return
    j=only(b.users[l])
    if j is None or b.definition(j)!=i:
        return
    m=b.events[j]
    if (m["k"]!="Move" or m["op"]!="Aggregate" or len(m["move_out"])!=1
            or p!=m["place"] or e["type"]!=m["type"] or b.v[l]["ty"]!=erased(m["type"])):
        return
    pos=m["ordinal"]
    root=only(b.peers(m["at"],"Assignment"))
    if root is None or (inputs(b,root) or {}).get(pos)!=j or b.site(root)["macros"]:
        return
    dest=b.events[root]
    g=dest["aggregate"]
    if dest["place"]["projection"] or dest["successor"] or b.site(root)["span"]!=b.site(j)["span"]:
        return
    span=tuple(b.site(root)["span"])
    child=tuple(b.site(i)["span"])
    if g["kind"]=="enum":
        app=only(b.applications.get(span,()))
        if (not app or app[-2:]!=(1,"call") or g["arity"]!=1 or pos!=0
                or b.d.source[app[6]:app[7]].decode().split("::")[-1]!=g["name"]
                or not only(h for h in b.d.hir["argument"] if h[:2]==child and h[4:]==(b.owner,app[5],pos))):
            return
    elif g["kind"] in ("tuple","struct"):
        parent=only(h for h in b.d.hir["product_expr"] if h[:2]==span and h[4]==b.owner
                    and h[6:]==(g["kind"],g["arity"]))
        if not parent:
            return
        label=pos if g["kind"]=="tuple" else g["fields"][pos]
        if not only(h for h in b.d.hir["member_expr"] if h[:2]==child and h[4:]==(b.owner,parent[5],label)):
            return
    else:
        return
    return root,pos,j


def member(b,i):
    e=b.events[i]
    p=e["input"]
    if (not p or p["projection"]!=["deref"] or not pointer(erased(e["type"]))
            or not b.v[e["place"]["local"]]["copy_type"]):
        return
    reached=field(b,i)
    if not reached:
        return
    root,idx,j=reached
    via=[root]
    dest=b.events[root]
    shape=dest["aggregate"]["kind"]
    local=dest["place"]["local"]
    wrapped=None
    if b.scratch(local) and shape=="tuple":
        wrapped=field(b,root)
        if not wrapped or b.events[wrapped[0]]["aggregate"]["kind"]!="enum":
            return
        via.extend([wrapped[0],wrapped[2]])
        root=wrapped[0]
        local=b.events[root]["place"]["local"]
    name=b.root(local)
    if not name or not b.v[local]["user"]:
        return
    l=p["local"]
    ty=erased(e["type"])
    text=b.source(i,"span")
    if b.scratch(l):
        address=from_reference(b,i)
        if not address or not address_site(b,i):
            return
        via.extend(address)
        l=b.events[address[0]]["place"]["local"]
        receipt=("&mut " if ty.startswith("*mut ") else "&")
        if not b.root(l) or text!=receipt+b.root(l) or not resolved_use(b,l,b.site(i)["span"],False):
            return
        source=text
    else:
        v=b.v[l]
        x=b.root(l)
        ref="&" if v["immutable_ref"] else "&mut "
        mode,pointee=ty.split(" ",1)
        if (not x or not v["ref"] or v["ty"]!=ref+pointee or (mode=="*mut" and v["immutable_ref"])
                or not resolved_use(b,l,b.site(i)["span"],text==x)):
            return
        if text==x:
            source="the reference in "+x
        elif address_site(b,i) and text==f"&raw {mode[1:]} *{x}":
            source=None
        else:
            return
    for t in b.participants[local]:
        if t.m.role!="dot" or not all(on_site(b,k,t.m) for k in (root,i,j)):
            continue
        if wrapped or shape=="enum":
            variant=b.events[root]["aggregate"]
            if not position(b,root,((root,0),),t.m):
                continue
            label="that field" if not wrapped else f"tuple field {idx}"
            pre=quote(f"{name} now holds the {variant['name']} variant with 1 field.")
            small=quote(f"{name} holds the {variant['name']} variant (1 field).")
        else:
            label=position(b,root,((root,idx),),t.m)
            if not label:
                continue
            pre=quote(f"{label} now holds a copy.")
            small=quote(f"{label} gets a copy.")
            if shape=="tuple":
                label=f"tuple field {idx}"
        if source is None:
            d=label[:1].upper()+label[1:] if label.startswith(("that ","tuple ")) else label
            long=f"{d} gets {text}."
            short=f"{text} for {label}."
        else:
            long=f"Rust converts {source} to {pointer(ty)} for {label}."
            short=f"{text} as {pointer(ty)} for {label}."
        head=t.match(pre,small,context=qualifier(b,root))
        hit=t.match(quote(long),quote(short),context=qualifier(b,i))
        if head and hit and all(x[0]>y[0] for x,y in zip(hit[1:],head[1:])):
            b.record([i,j],[head,hit],"raw pointer delivered to exact product position",via=via,related=[l])
            return


def pointer_members(b):
    for i in b.kind["Assignment"]:
        if b.events[i]["op"]=="RawPtr":
            member(b,i)
