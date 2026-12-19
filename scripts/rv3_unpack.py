"""Destructuring a temporary tuple into named bindings.

A move directly to the binding would be a different operation. The
receipts below require the source, its position in this exact tuple
and the move back out of that position. No match by names alone.
"""
from rv3_arguments import sole
from rv3_calls import call
from rv3_contact import access_name, column, on_site, qualifier
from rv3_literals import written, staged, projected
from rv3_observe import only, quote, READS
from rv3_results import result_names
from rv3_transfers import using, noncopy, consequence


def reaches_member(b,q,n,pos):
    """The tuple definition must reach this read along every normal edge.
    Only a move from a distinct tuple field leaves this field intact.
    Do not infer disjointness for indices, pointers or enum variants."""
    if q.shape["kind"]!="tuple" or not 0<=pos<q.shape["arity"]:
        return False
    def sibling(j):
        e=b.events[j]
        path=e["place"]["projection"]
        if not noncopy(e) or len(path)!=1 or not isinstance(path[0],dict):
            return False
        other=path[0].get("field")
        return (other in q.operands and other!=pos and path==[dict(field=other)]
                and projected(b,q,j,q.noun) is not None)
    return b._reaches(q.event,n,sibling=sibling)


def destination(b,q,n,assign,pos):
    item=b.events[n]
    write=b.events[assign]
    if (item["place"]!=dict(local=q.local,projection=[dict(field=pos)]) or not noncopy(item)
            or not reaches_member(b,q,n,pos) or item["type"]!=write["type"]
            or write["place"]["projection"] or b.site(assign)["macros"] or using(b,assign)!=n):
        return
    member=projected(b,q,n,q.noun)
    if not member:
        return
    marker=r"[Mm]ove from "+quote(member+".")
    l=write["place"]["local"]
    lo,hi=b.site(assign)["span"]
    a,z=b.site(q.event)["span"]
    v=b.v[l]
    declared=only(v.get("names",()))
    pattern=v.get("pattern")
    if (not pattern or not v["user"] or v["copy_type"] or not declared
            or declared["place"]!=write["place"] or declared["source"]["span"]!=[lo,hi]
            or v["source"]["span"]!=[lo,hi] or b.site(n)["span"]!=[lo,hi]):
        return
    init=only(r for r in b.d.hir["initializer"] if r[4]==b.owner and r[:2]==(a,z)
              and list(r[10:12])==pattern["span"] and r[10]<=lo<hi<=r[11])
    if not init:
        return
    for t in b.participants[l]:
        m=t.m
        if (m.role!="dot" or not (name:=column(b,l,m)) or not on_site(b,n,m)
                or not on_site(b,q.event,m) or not lo<=m.binding.start<m.binding.stop<=hi):
            continue
        decl=b.d.decls.get(m.binding)
        if not decl or decl!=init[6:10] or not decl[0]<=lo<hi<=a<z<=decl[1]:
            continue
        field=t.match(marker,marker,context=qualifier(b,n))
        if field:
            yield t,name,field


def from_source(b,q,part,t,name):
    i,stage,into=part
    e=b.events[i]
    l=e["place"]["local"]
    if (not noncopy(e) or e["place"]["projection"] or b.site(i)["macros"]
            or not noncopy(b.events[into]) or not on_site(b,i,t.m)):
        return
    for start in b.participants[l]:
        m=start.m
        source=access_name(b,i,m)
        if not source or m.role!="dot" or not on_site(b,i,m):
            continue
        lost=consequence(b,i,source,name,m.line)
        if not lost:
            continue
        stage_text=start.match([r"[Tt]his moves "+quote(source+" into a temporary."),
                                quote("The assignment to "+name+" uses that value.")],
                               quote(source+" moves into a temporary for "+name+"."),context=qualifier(b,i))
        dest=t.match(quote(name+" receives the value moved from "+source+"."),
                     r"[Ss]tore the value moved from "+quote(source+" in "+name+"."),context=qualifier(b,i))
        if stage_text and dest:
            yield [i,stage,into],[lost,stage_text,dest]


def from_call(b,q,pos,t,name):
    into=q.operands[pos]
    j=b.definition(into)
    if (j is None or b.events[j]["k"]!="CallResult" or not noncopy(b.events[into])
            or sole(b,j,READS)!=into or b.events[j]["type"]!=b.events[into]["type"]
            or b.site(j)["span"]!=q.members[pos] or b.site(j)["macros"] or not on_site(b,j,t.m)):
        return
    c=call(b,j)
    if not c or c.result!=j or not c.written:
        return
    for fn in result_names(b,c):
        dest=t.match(quote(name+" receives the result of "+fn+"."),
                     r"[Ss]tore the result of "+quote(fn+" in "+name+"."),context=qualifier(b,j))
        stage=t.match([r"[Tt]his prepares the result of "+quote(fn+" in a temporary."),
                       quote("The assignment to "+name+" uses that value.")],
                      r"[Tt]he result of "+quote(fn+" prepared in a temporary for "+name+"."),
                      context=qualifier(b,j))
        if dest and stage:
            yield [j,into],[stage,dest]


def field_receipts(b,q,pos):
    route=staged(b,q,pos)
    for n in b.users[q.local]:
        if b.events[n]["k"]!="Move":
            continue
        i=only(b.peers(b.events[n]["at"],"Assignment"))
        if i is None:
            continue
        for t,name,field in destination(b,q,n,i,pos):
            matches=from_source(b,q,route,t,name) if route else from_call(b,q,pos,t,name)
            for inputs,proofs in matches:
                yield [*inputs,n,i],[*proofs,field]


def unpack(b):
    if not b.d.hir["product_expr"]:
        return
    for i in b.kind["Assignment"]:
        q=written(b,i)
        if not q or q.shape["kind"]!="tuple":
            continue
        fields=[]
        receipts=[]
        destinations=set()
        for pos in q.operands:
            part=only(field_receipts(b,q,pos))
            if part:
                indices,hits=part
                before=len(b.conclusions)
                b.record(indices,hits,"temporary tuple field moved to its pattern binding",via=[i])
                if len(b.conclusions)==before:
                    continue
                fields.extend(indices)
                receipts.extend(hits)
                destinations.add(hits[-1][0])
        # The individual placements establish the complete tuple only
        # when every field has unique evidence. No inferred fillers.
        if (len(destinations)==q.shape["arity"] and len(fields)==len(set(fields))
                and set(q.operands.values())<=set(fields)):
            b.record([i],receipts,"complete tuple with every field placed and removed",via=fields)
