"""Read a partially moved rail under rulings 43, 47 and the G25 ruling.

The compiler's parent bit may stay set after moving its last usable
field. Test every field path against both sides of the move lattice.
Only fields that could be used by the same expression on all incoming
paths justify a continuous parent. A remaining destructor, an anonymous
temporary and a sibling only reachable by pattern are insufficient.
"""
from collections import defaultdict
import math
import re

from rv3_component_moves import component
from rv3_loan_connectors import BRANCH, lines


def children(c, m, p, points):
    """Return the fixed, untouched fields, or None if proof is absent."""
    b=m.binding
    kind=c.f.shape.get(p)
    if kind not in ('tuple','array','struct','enum'):
        return
    var=c.r['vars'][b.local]
    # Type-checked projections from HIR include fields that never got a
    # MovePath. They can only be lost by an ancestor or a subfield move.
    fields={p[:1]+path:name for (a,z,name),(path,_) in c.f.fields.items()
            if (a,z)==(b.start,b.stop) and path[:len(p)-1]==p[1:] and len(path)>=len(p)}
    if (len(p)==1 and kind in ('tuple','struct') and var.get("user")
            and var.get('product_fields') is not None
            and sum(len(path)==2 for path in fields)!=var['product_fields']):
        return
    if (not var.get("user") or kind in ('enum','array')):
        fields={}
    moved=set()
    for op in c.d.events(b,("Move",)):
        if (not op.get("move_out") or op.get("copy_type") or tuple(op["at"]) not in c.site
                or not op["place"]["projection"]):
            continue
        if spec:=component(m,op):
            moved.add(spec[0])
    allowed=set(fields)
    for pt in points:
        q,after=pt[:2]
        live,lost,dead,borrow=c.f.at(q,after)
        absent={path for path,bit in c.prefixes[p] if lost & bit}
        if (p not in c.f.places or dead & (1<<b.local)
                or not live & c.f.places[p] or lost & c.f.places[p]
                or not (absent & moved)):
            return
        if len(pt)>2:
            borrow &= c.f.at(pt[2])[3]
        for k,(_,loan,lender,_) in c.f.loans.items():
            if (borrow & (1<<k) and loan in ("exclusive","unique")
                    and lender[:len(p)]==p):
                absent.add(lender)
        allowed={f for f in allowed if not any(
            f[:len(v)]==v or v[:len(f)]==f for v in absent)}
    return {m.column.split(".")[0]+fields[f] for f in allowed}


def rails(d,m):
    if not hasattr(d,'member_shapes'):
        grouped=defaultdict(list)
        for t,e in d.strokes:
            if '/bevel' not in t.id:
                grouped[BRANCH.sub("",t.id)].append(e)
        d.member_shapes=grouped
    visible=lines(d.member_shapes[BRANCH.sub("",m.id)])
    if len(visible)==1 and "stroke:transparent" in visible[0].get("style","").replace(" ",""):
        # The target is a wider transparent line between two independent
        # visible rails. Match both geometric ends, not their XML order.
        target=visible[0]
        def endpoints(n):
            return tuple(float(n.get(k)) for k in ("x1","y1","x2","y2"))
        x,y,u,v=endpoints(target)
        dx,dy=u-x,v-y
        if not (width:=math.hypot(dx,dy)):
            return visible
        pair=[]
        actual=[n for n in d.panel.iter() if n.tag.endswith("}line")
                and "hollow" in n.get("class","").split()
                and n.get("data-hash")==target.get("data-hash")]
        for shift in (-1.75/width,1.75/width):
            side=x-shift*dy,y+shift*dx,u-shift*dy,v+shift*dx
            found=[n for n in actual if math.dist(endpoints(n),side)<1e-5]
            if len(found)==1:
                pair.extend(found)
        if len(pair)==2:
            return pair
    return visible


def check(c,m,p,points,state):
    fields=children(c,m,p,points)
    if fields is None:
        return
    # G69, G81, G123 and G124 add obligations beyond the rail. A
    # partial value carried into destruction, replacement or a failure
    # spur needs an independent check of the mark at the endpoint too.
    if not fields and (
            any(t.binding==m.binding and t.role=="dot" and m.line<=t.line<=m.end
                and ("drop" in t.id or "out_of_scope" in t.id) for t in c.d.marks)
            or any(lo<=m.end and hi>=m.line for _,_,lo,hi,*_ in c.d.hir["question"])):
        c.d.stats["partial endpoint obligations"]+=1
        return
    ink=rails(c.d,m)
    if not ink:
        return
    for n in ink:
        css=dict((k.strip(),v.strip()) for k,v in
                 (s.split(":",1) for s in n.get("style","").split(";") if ":" in s))
        if (n.get("transform") or 'lent' in n.get("class","").split()
                or css.get("stroke") in ("transparent","none")
                or css.get("display")=="none" or float(css.get("stroke-opacity","1"))<0.25
                or css.get("stroke-dasharray")!=("none" if fields else "4 4")):
            return "hollow sibling" if fields else "visible dashes"
    if not fields:
        c.d.stats["checked no readable field"]+=1
        return "uninit"
    if len(ink)!=2 or any("solid" in n.get("class","").split() for n in ink):
        return "hollow sibling"
    if (not all(m.words) or not ("whole" in m.words[0] or "can’t read" in m.words[0])
            or not all(any(re.search(r"(?<!\w)"+re.escape(f)+r"(?!\w)",w)
                           for f in fields) for w in m.words)):
        c.d.flag(m,"partial caption",[p,points,sorted(fields)])
    c.d.stats["checked hollow sibling"]+=1
    # On an immutable variable the full state is itself hollow.
    return state if state in ("partial","full") else "hollow sibling"
