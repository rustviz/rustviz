"""Visible value transfers through a temporary aggregate.

Associate each operand with the *written* field in the enclosing HIR
expression. Trace private intermediates only when each has one writer
and one consuming use. The moving end needs a separate consequence
at its dot, even when the other end states the complete move.
"""
from collections import defaultdict
from dataclasses import dataclass, replace
import re

from rv3_arguments import sole
from rv3_contact import access_name, column, on_site, qualifier, resolved_use
from rv3_departures import routes
from rv3_observe import Body, READS, only, pointer_targets, quote
from rv3_products import element
from rv3_receipts import aggregate_phrases, inputs
from rv3_transfers import arrow_phrase, consequence, noncopy, payload, using


@dataclass
class Product:
    event: int
    local: int
    shape: dict
    operands: dict
    members: dict
    noun: str


def written(b,i):
    e=b.events[i]
    if e.get("aggregate") and b.v[e["place"]["local"]]["needs_drop"] and e["repr"]["glue"]:
        return literal(b,i)


def literal(b,i):
    """Check the syntax and input slots independently of the need for drop glue."""
    e=b.events[i]
    p=e["place"]
    l=p["local"]
    shape=e.get("aggregate")
    if (not shape or not shape["arity"] or not b.scratch(l) or p["projection"]
            or only(b.defs[l])!=i or e["k"]!="Assignment" or b.site(i)["macros"]):
        return
    # Local declarations erase the borrow checker's region numbers.
    # Only product shape and field positions are at issue here.
    if re.sub(r"'\?\d+", "'_", e["type"])!=b.v[l]["ty"]:
        return
    noun={"tuple":"tuple","struct":"value","array":"array"}.get(shape["kind"])
    if not noun:
        return
    expr=only(r for r in b.d.hir["product_expr"] if r[4]==b.owner and list(r[:2])==b.site(i)["span"])
    ops=inputs(b,i)
    if not expr or expr[6:]!=(shape["kind"],shape["arity"]) or ops is None:
        return
    fields=list(range(shape["arity"]))
    if shape["kind"]=="struct":
        fields=shape["fields"]
        if (len(fields)!=shape["arity"] or shape["adt"]!=e["type"].partition("<")[0].split("::")[-1]
                or len(set(fields))!=len(fields)):
            return
    members={}
    for r in b.d.hir["member_expr"]:
        if r[4:6]!=expr[4:6]:
            continue
        field=str(r[6]) if shape["kind"]=="struct" else r[6]
        if field not in fields or not expr[0]<=r[0]<r[1]<=expr[1]:
            return
        pos=fields.index(field)
        if pos in members:
            return
        members[pos]=list(r[:2])
    if len(members)==shape["arity"]:
        return Product(i,l,shape,ops,members,"a temporary "+noun)


def transport(e):
    return noncopy(e) or e["k"]=="Copy" and e["copy_type"]


def staged(b,q,pos):
    j=q.operands.get(pos)
    if j is None:
        return
    into=b.events[j]
    slot=b.definition(j)
    if (slot is None or b.events[slot]["k"]!="Assignment" or b.site(slot)["macros"]
            or b.site(slot)["span"]!=q.members[pos] or sole(b,slot,READS)!=j
            or not (noncopy(into) or into["copy_type"] and into["k"] in READS)):
        return
    n=using(b,slot)
    if n is None:
        return
    src=b.events[n]
    if (not transport(src) or into["type"]!=src["type"] or src["type"]!=b.events[slot]["type"]
            or into["copy_type"]!=src["copy_type"]):
        return
    return n,slot,j


def distinguish(d,m,choices,cache):
    """Separate a literal from a same-line, nullary call result.

    Do not use the English, the column counter, or the position of
    either anonymous column. A resolved *named source* has to feed
    the literal. No binding by exclusion if an alternative is unknown.
    """
    start=d.chosen.get(m.endpoints[0])
    if not start or not m.hit or not d.hir["product_expr"]:
        return
    key=None
    for body,l in choices:
        if body!=start.body:
            return
        if body not in cache:
            cache[body]=Body(d,d.bodies[body],[])
        b=cache[body]
        i=only(b.defs[l])
        if i is None or b.site(i)["macros"] or not on_site(b,i,m):
            return
        e=b.events[i]
        if e["k"]=="CallResult" and e["arity"]==0 and e["callee"] and not e["callable"]:
            continue
        q=written(b,i)
        if not q or key is not None:
            return
        for pos in q.operands:
            route=staged(b,q,pos)
            if not route:
                continue
            n=route[0]
            if (b.events[n]["place"]==dict(local=start.local,projection=[])
                    and column(b,start.local,m,0) and on_site(b,n,m)
                    and resolved_use(b,start.local,q.members[pos],True)):
                key=body,l
        if key is None:
            return
    return key


def immediate(d,members,cache):
    """A whole call result moved at once may have no active drop site.

    In this case require a visible incoming call and its HIR token,
    a unique usage as the actual input of a product on this same row,
    and an endpoint which ends right at that use.
    """
    from rv3_surfaces import written_result
    arrow=only(m for m in members if m.role=="arrow" and m.endpoints[0] is None)
    if (not arrow or not arrow.hit
            or not any(m.role=="dot" and m.hit for m in members)
            or not all(m.line==m.end==arrow.line for m in members)):
        return
    options=[]
    for body,raw in d.bodies.items():
        if body not in cache:
            cache[body]=Body(d,raw,[])
        b=cache[body]
        for i in b.kind["CallResult"]:
            l=b.events[i]["place"]["local"]
            if (b.scratch(l) and b.v[l]["needs_drop"] and on_site(b,i,arrow)
                    and written_result(d,arrow,body,l)):
                options.append((b,i,l))
    if len(options)!=1:
        return
    b,i,l=options[0]
    n=sole(b,i,READS)
    if n is None or b.definition(n)!=i or not on_site(b,n,arrow) or not noncopy(b.events[n]):
        return
    j=only(b.peers(b.events[n]["at"],"Assignment"))
    if j is None or not (q:=written(b,j)):
        return
    for m in members:
        if m!=arrow and m.role=="arrow" and (m.endpoints[0]!=arrow.endpoints[1]
                or (b.body,q.local) not in d.temp_options.get(m.endpoints[1],())):
            return
    idx=b.events[n]["ordinal"]
    if q.operands.get(idx)==n and q.members[idx]==b.site(i)["span"]:
        return b.body,l


def location(b,t,l,end=None):
    m=t.m
    if m.line!=m.end:
        return False
    if end is None:
        if m.role!="dot" or m.endpoints[0]!=m.handle or b.d.columns.get(m.handle)!=m.column:
            return False
        h=m.handle
    else:
        if m.role!="arrow" or len(m.endpoints)!=2:
            return False
        h=m.endpoints[end]
    key=b.d.temp_bindings.get(h)
    return (key is not None and (key.body,key.local)==(b.body,l)
            and (end is not None or m.binding==key))


def check(b,t,kind,signature,explain,brief,context):
    """Keep failed parses for the attachment check, separately per style.

    A signature selects candidate speech on an already located mark.
    It cannot award credit. Require complete words AND the path for
    both styles on this particular operation.
    """
    hit=t.match(explain,brief,context=context)
    if hit or any(re.search(signature,w) for w in t.m.words):
        accepted=b.literal_checks[t.target,kind]
        if hit:
            accepted.update((0,1,"pair"))
        else:
            for k,(seq,form) in enumerate(zip(t.words,(explain,brief),strict=True)):
                if replace(t,words=[seq,seq]).match(form,form,context=context):
                    accepted.add(k)
    return hit


def receipt(b,q):
    for t in b.participants[q.local]:
        if not location(b,t,q.local) or not on_site(b,q.event,t.m):
            continue
        for explain,brief,via in aggregate_phrases(b,q.event,q.operands):
            if via:
                continue
            full="[Tt]his temporary "+quote(explain+".")
            short="[Tt]his temporary "+quote(brief+".")
            hit=check(b,t,"construction",r"[Tt]his temporary (?:now |owns a new |holds (?:a tuple|an array))",
                     full,short,qualifier(b,q.event))
            if hit:
                return hit


def named(b,q,pos,route):
    n,slot,j=route
    read=b.events[n]
    local=read["place"]["local"]
    if (not b.root(local) or read["place"]["projection"]
            or not resolved_use(b,local,q.members[pos],True)):
        return
    goal=element(q.shape,pos,q.noun)
    for t in b.overlays[1,q.local]:
        if (not location(b,t,q.local,1) or not on_site(b,n,t.m)
                or not (name:=access_name(b,n,t.m,0))):
            continue
        edge=check(b,t,"input",r" to .* of a temporary (?:array|tuple|value)\.",
                  *arrow_phrase(b,n,name,goal),qualifier(b,n))
        if not edge:
            continue
        b.literal_hits.add(edge[0])
        links=[edge]
        if noncopy(read):
            explicit_consequence(b,n,name,goal,t.m.line)
            if not (hit:=consequence(b,n,name,goal,t.m.line)):
                continue
            b.literal_hits.add(hit[0])
            links.append(hit)
        b.record([n,slot,j],links,"named input delivered to literal field",via=[q.event])
        return


def explicit_consequence(b,n,name,goal,line):
    from rv3_borrows import mut_required
    from rv3_contact import anchors
    e=b.events[n]
    for t,src in anchors(b,e["place"]["local"]):
        if src!=name or t.m.line!=line or not on_site(b,n,t.m):
            continue
        suffix=" until reassigned" if mut_required(b,t.m,e["place"]) else ""
        check(b,t,"source",r" move[ds] to .* of a temporary (?:array|tuple|value)\.",
             [quote(name+" moves to "+goal+"."),quote("You can’t use "+name+suffix+".")],
             [quote(name+" moved to "+goal+"."),quote("Unusable"+suffix+".")],qualifier(b,n))


def projected(b,q,n,label):
    """First member, optionally followed by a checked enum payload."""
    e=b.events[n]
    steps=e["place"]["projection"]
    fields=e.get("fields")
    if not steps or not isinstance(steps[0],dict) or "field" not in steps[0]:
        return
    pos=steps[0]["field"]
    if not 0<=pos<q.shape["arity"] or q.shape["kind"]=="array" or not fields:
        return
    f=q.shape["fields"][pos] if q.shape["kind"]=="struct" else str(pos)
    if fields[0]!=f:
        return
    base=element(q.shape,pos,label)
    ty=b.events[q.operands[pos]]["type"] if pos in q.operands else None
    if not ty:
        return
    if len(steps)==1 and len(fields)==1 and e["type"]==ty:
        if label=="this temporary" and not f.isdecimal():
            return label+"’s "+f+" field"
        return base
    info=payload(b,n)
    if not info:
        return
    _,offset,case,idx,rest=info
    if offset!=1 or case["arity"]!=1 or idx or rest or len(fields)!=2 or fields[1]!="0":
        return
    if (ty=="std::option::Option<std::string::String>" and case["name"]=="Some"
            and e["type"]=="std::string::String"):
        return "the String in "+base
    return "the "+case["name"]+" part of "+base


def pattern_row(b,n,m):
    if on_site(b,n,m):
        return True
    if not m.lane or not on_site(b,n,m,anchor=False):
        return False
    # Lane extents begin at the body, but a move into a binding
    # can occur in its pattern. Check the exact arm, not just its row.
    leg=routes(b.d,b.raw).scopes.get(m.lane.split("/")[-1])
    a,z=b.site(n)["span"]
    if not leg or not leg[8]<=a<z<=leg[9] or not routes(b.d,b.raw).lane(m,leg[:2]):
        return False
    if leg[-1]=="match":
        return True
    return leg[-1]=="if" and any(r[:2]==leg[8:10] and r[4]==b.owner and r[6]<=a<z<=r[7]
                                 for r in b.d.hir["test"])


def removed(b,q,n):
    field=projected(b,q,n,"this temporary")
    if not field:
        return
    for t in b.participants[q.local]:
        if not location(b,t,q.local) or not pattern_row(b,n,t.m):
            continue
        desc="["+field[0].upper()+field[0]+"]"+quote(field[1:]+" moved out.")
        both=[desc,quote("You can’t use the whole temporary.")]
        hit=check(b,t,"partial move",r"can’t use the whole temporary",both,both,
                 qualifier(b,n,distinguish=bool(payload(b,n))))
        if hit:
            return hit


def extracted(b,q,n):
    e=b.events[n]
    write=only(b.peers(e["at"],"Assignment"))
    if (write is None or using(b,write)!=n or not transport(e) or not b.reaches(q.event,n)
            or b.events[write]["type"]!=e["type"] or b.site(n)["macros"]
            or b.events[write]["place"]["projection"]):
        return
    target=b.events[write]["place"]["local"]
    source=projected(b,q,n,q.noun)
    if not source:
        return
    hole=None
    if noncopy(e):
        hole=removed(b,q,n)
        if hole:
            b.literal_hits.add(hole[0])
    for t in b.overlays[0,q.local]:
        if (not location(b,t,q.local,0) or not pattern_row(b,n,t.m)
                or not (dst:=column(b,target,t.m,1))):
            continue
        action=check(b,t,"extraction",r" from .* of a temporary (?:tuple|value) to ",
                    *arrow_phrase(b,n,source,dst),qualifier(b,n,distinguish=bool(payload(b,n))))
        if action:
            b.literal_hits.add(action[0])
            if not noncopy(e) or hole:
                b.record([n,write],[action,hole] if hole else [action],
                         "literal member delivered to binding", via=[q.event])
            return


def supplied(b,q,pos):
    j=q.operands[pos]
    call=b.definition(j)
    if (call is None or b.events[call]["k"]!="CallResult" or sole(b,call,READS)!=j
            or not noncopy(b.events[j]) or b.site(call)["span"]!=q.members[pos]
            or b.site(call)["macros"] or b.events[call]["type"]!=b.events[j]["type"]):
        return
    l=b.events[j]["place"]["local"]
    if not b.v[l]["needs_drop"]:
        return
    goal=element(q.shape,pos,q.noun)
    for t in b.participants[l]:
        if not location(b,t,l) or not on_site(b,j,t.m):
            continue
        hit=check(b,t,"result",r"[Tt]his temporary move[sd] to ",
                 ["[Tt]his temporary moves to "+quote(goal+"."),quote("You can’t use this temporary.")],
                 ["[Tt]his temporary moved to "+quote(goal+"."),quote("Unusable.")],qualifier(b,j))
        if hit:
            b.literal_hits.add(hit[0])
            b.record([j],[hit],"whole result moved to literal field",via=[call,q.event])
            return


def from_member(b,q,pos,route):
    """An input moved out of the result of a written call.

    Require the HIR field token and the actual field of the returned
    ADT. The source dot and both arrows have different endpoints.
    """
    from rv3_calls import call
    from rv3_receivers import origin
    n,slot,j=route
    e=b.events[n]
    l=e["place"]["local"]
    steps=e["place"]["projection"]
    if (not noncopy(e) or not e.get("fields") or len(e["fields"])!=1 or len(steps)!=1
            or not isinstance(steps[0],dict) or "field" not in steps[0]):
        return
    field=e["fields"][0]
    idx=steps[0]["field"]
    first=only(b.defs[l])
    if first is None or b.events[first]["k"]!="CallResult" or sole(b,first,READS)!=n:
        return
    maker=call(b,first)
    if (not maker or not maker.written or maker.site["macros"] or maker.target()!=maker.function
            or maker.target() not in maker.names() or not b.v[l]["needs_drop"]
            or b.events[first]["type"]!=b.v[l]["ty"]):
        return
    member=only(r for r in b.d.hir["field"] if r[4]==b.owner and list(r[:2])==q.members[pos])
    if not member or member[6:8]!=maker.written[:2] or str(member[-1])!=field:
        return
    result=only(r for r in b.d.bodies.values() if r["name"]==maker.block["callee"])
    if not result:
        return
    stores=[v["aggregate"] for v in result["events"] if v.get("aggregate")
            and v["place"]==dict(local=0,projection=[]) and v["type"]==b.v[l]["ty"]]
    if not stores or not all(s["kind"]=="struct" and 0<=idx<len(s["fields"])
                             and s["fields"][idx]==field for s in stores):
        return
    fn=maker.function
    receipt=None
    for t in b.overlays[1,l]:
        if (location(b,t,l,1) and origin(b,maker,t.m) and on_site(b,first,t.m)
                and t.m.symbols[0]==fn):
            receipt=check(b,t,"call result",r"temporary (?:receives|holds)",
                    "[Tt]his temporary receives the value returned by "+quote(fn+"."),
                    "[Tt]his temporary holds "+quote(fn+"’s result."),qualifier(b,first))
            if receipt:
                break
    if not receipt:
        return
    b.literal_hits.add(receipt[0])
    label=f"field {field} of {fn}’s result"
    hole=None
    for t in b.participants[l]:
        if not location(b,t,l) or not on_site(b,n,t.m):
            continue
        forms=["[Ff]"+quote(label[1:]+" moved out."),quote("You can’t use the whole temporary.")]
        hole=check(b,t,"call field",r"use the whole temporary",forms,forms,qualifier(b,n))
        if hole:
            break
    if not hole:
        return
    b.literal_hits.add(hole[0])
    goal=element(q.shape,pos,"a temporary")
    for edge in b.overlays[1,q.local]:
        if (not location(b,edge,q.local,1) or not origin(b,maker,edge.m)
                or not on_site(b,n,edge.m) or edge.m.symbols[0]!=fn):
            continue
        tail=quote(label+" to "+goal+".")
        hit=check(b,edge,"projected input",r" to .* of a temporary\.",
                  "[Tt]his moves "+tail,"[Mm]ove from "+tail,qualifier(b,n))
        if hit:
            b.literal_hits.add(hit[0])
            b.record([first,n,slot,j],[receipt,hole,hit],"field of result delivered to literal",via=[q.event])
            if q.shape["kind"]=="tuple":
                forwarded(b,q,n,pos,t,field,fn)
            return


def forwarded(b,q,n,pos,dot,field,fn):
    """A field moves when building the tuple. Binding it is conditional."""
    slot=dict(local=q.local,projection=[dict(field=pos)])
    uses=[k for k in b.users[q.local] if b.events[k]["place"]==slot and b.events[k]["k"]=="Move"]
    if len(uses)!=1:
        return
    k=uses[0]
    e=b.events[k]
    dest=only(b.peers(e["at"],"Assignment"))
    if (not noncopy(e) or dest is None or using(b,dest)!=k or not b.reaches(q.event,k)
            or b.events[n]["type"]!=e["type"] or b.events[dest]["place"]["projection"]):
        return
    for t in b.overlays[0,q.local]:
        if not location(b,t,q.local,0) or not pattern_row(b,k,t.m):
            continue
        name=column(b,b.events[dest]["place"]["local"],t.m,1)
        if not name:
            continue
        label=f"field {field} of {fn}’s result to {name}."
        hit=check(b,t,"conditional recipient",r"field .* of .*’s result to ",
                  "[Tt]his moves "+quote(label),"[Mm]ove from "+quote(label),
                  qualifier(b,k,distinguish=True))
        if not hit:
            continue
        b.literal_hits.add(hit[0])
        def condition(m,seq,i,width):
            clause=seq[i+1]
            return (qualifier(b,n)(m,seq,i,1)
                    and clause in [(f"If Rust binds {name}, ","it gets that value."),
                                   ("If bound, ",f"{name} gets that value.")])
        place=quote(f"field {field} of the result of {fn} into a temporary.")
        preparation=check(b,dot,"conditional binding",r"into a temporary\. If ",
                    ["[Tt]his moves "+place,quote("it gets that value.")],
                    ["[Mm]ove from "+place,quote(name+" gets that value.")],condition)
        # The source dot for this second move must state the new
        # restriction on the tuple, separately from that on the call.
        part=removed(b,q,k)
        if part and preparation:
            b.record([k,dest],[preparation,hit,part],"conditional binding of staged field",via=[n,q.event])
        return


def literals(b):
    b.literal_hits=set()
    b.literal_checks=defaultdict(set)
    if not b.d.hir["product_expr"]:
        return
    for i in b.kind["Assignment"]:
        q=written(b,i)
        if not q:
            continue
        if hit:=receipt(b,q):
            b.literal_hits.add(hit[0])
            b.record([i],[hit],"literal owner receives aggregate")
        for pos in q.operands:
            if route:=staged(b,q,pos):
                named(b,q,pos,route)
                from_member(b,q,pos,route)
            else:
                supplied(b,q,pos)
        for n in b.users[q.local]:
            if b.events[n]["k"] in READS and b.events[n]["place"]["projection"]:
                extracted(b,q,n)


def inspect(d):
    if not d.hir["product_expr"] or not any(s.startswith("(temporary") for s in d.columns.values()):
        return
    targets=list(pointer_targets(d))
    found=set()
    checks=defaultdict(set)
    for raw in d.bodies.values():
        b=Body(d,raw,targets)
        literals(b)
        found.update(b.literal_hits)
        for key,styles in b.literal_checks.items():
            checks[key].update(styles)
    for (k,kind),styles in checks.items():
        if "pair" not in styles:
            for style in {0,1}-styles or {0,1}:
                d.flag(d.marks[k],"literal field",kind,style)
    d.stats["literal predicates"]+=len(checks)
    d.stats["literal field marks"]+=len(found)
    return found
