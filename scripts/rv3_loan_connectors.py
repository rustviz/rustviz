"""Check short entry strokes at the test and at the following release.

This supplements the ordinary gap predictions. It never removes a gap
diagnostic. Reconstruct the incoming state from rustc, then read the
actual rails under the hit targets. An encoded permission or a polygon
alone cannot establish the paint.
"""
from collections import defaultdict
import re

KINDS = re.compile(r"\b(immutable|mutable) borrow\b|\b(?:borrowed|borrows [^,.]+?) (immutably|mutably)\b")
RESTRICTION = re.compile(r"\bborrow\b|\bborrowed\b|can’t (?:move|use|change)")
BRANCH = re.compile(r"/(?:line|side[12]|bevel[12])$")


def vertices(poly):
    try:
        a, b, c, z = [tuple(map(float, pair.split(","))) for pair in poly.get("points", "").split()]
        if a[1]==b[1] and c[1]==z[1] and abs(a[0]-b[0])==3.5:
            return (*a, *z), (*b, *c)
        return (*a, *b), (*z, *c)
    except ValueError:
        return ()


def lines(nodes):
    return [e for q in nodes for e in q.iter() if e.tag.split("}")[-1] == "line"]


def visible(nodes, poly):
    rails = vertices(poly)
    if len(rails) != 2 or any(len(a) != 4 for a in rails):
        return
    center = tuple((a+b)/2 for a,b in zip(*rails))
    actual = lines(nodes)
    names = [t.get("class", "").split() for t in actual]
    if len(names) == 2 and all("hollow" in c for c in names):
        brush, expected = "partial", rails
    elif len(names) == 1 and "lent" in names[0]:
        brush, expected = "revoked", [center]
    elif len(names) == 1 and "solid" in names[0]:
        brush, expected = "full", [center]
    else:
        return
    def coordinates(t):
        return tuple(float(t.get(k,"nan")) for k in ("x1","y1","x2","y2"))
    for t, a in zip(actual, expected):
        if not all(abs(x-y)<1e-5 for x,y in zip(coordinates(t),a)):
            return
        style = dict((k.strip(),v.strip()) for k,v in
                     (item.split(":",1) for item in t.get("style","").split(";") if ":" in item))
        if (t.get("transform") or style.get("stroke-dasharray") != (None if brush=="revoked" else "none")
                or style.get("stroke") in ("transparent","none") or style.get("display")=="none"
                or any(style.get(k) in ("0", "0.0") for k in ("opacity","stroke-opacity"))):
            return
    return brush


def affected(reader, p, q):
    bits = reader.f.at(q)[3]
    loans = {}
    for k, (issue,kind,src,_) in reader.f.loans.items():
        if not bits & (1 << k) or src[:len(p)] != p:
            continue
        if reader.f.shape.get(p) in ("ref","mut") and src[len(p):] != ("*",):
            continue
        if kind=="reserved":
            if not reader.active(k,q,False):
                continue
            kind="exclusive"
        if kind in ("exclusive","unique","shared"):
            loans[k] = ("immutable" if kind=="shared" else "mutable",src,issue)
    return loans


def at_test(r, m, p, poly):
    # Check the long sides of the actual connector. A vertical interval
    # following the release belongs to a different source gap.
    rails=vertices(poly)
    if not rails:
        return
    x,y,u,v=((a+b)/2 for a,b in zip(*rails))
    if v<=y:
        return
    leg=r.d.leg(m)
    if not leg:
        return
    lo,hi=leg[8:10]
    if not (leg[6]<=m.line<=m.end<=leg[7]):
        return
    regular=leg[10]<=m.end<=leg[11]
    previous=leg[-1]=="match" and m.line==m.end<leg[10]
    if abs(x-u)<1 and not (leg[-1]=="match" and m.line<leg[10]==m.end):
        return
    if not (regular or previous):
        # A successful guard enters a block with a shared field and
        # an exclusive field. Follow its unique predecessor at entry.
        if not (leg[-1]=="match" and leg[11]==m.line<m.end and leg[2]<=m.end<=leg[3]):
            return
        heads=set()
        for q,(a,z,l,h) in r.site.items():
            if not (leg[0]<=a<z<=leg[1] and l==m.end):
                continue
            start=(q[0],0)
            if len(r.incoming[start])!=1:
                continue
            prev,=r.incoming[start]
            if len(r.edges[prev])!=2 or not (hi<=r.site[prev][0]<r.site[prev][1]<=leg[0]):
                continue
            live=affected(r,p,start)
            if ({a for a,_,_ in live.values()}=={"immutable","mutable"} and
                    all(r.predict(p,(q[0],i),False)=="revoked"
                        and affected(r,p,(q[0],i))==live for i in range(q[1]+1))):
                heads.add(start)
        if len(heads)==1:
            at,=heads
            return [("revoked",at,affected(r,p,at))]
        return
    releases=[]
    for q,(a,z,l,h) in r.site.items():
        if regular:
            if not lo<=a<z<=hi:
                continue
        elif not (leg[4]<=a<z<lo and l==h==m.line and len(r.edges[q])==2):
            continue
        live=affected(r,p,q)
        if not live:
            continue
        leaves=[t for t in r.edges[q] if r.predict(p,t,False)=="full"
                and not affected(r,p,t)]
        # A pattern can both borrow one field and move another in
        # the same temporary. Its first move is also an endpoint.
        take=any(op["k"]=="Move" and op.get("place",{}).get("local")==m.binding.local
                 and op["place"]["projection"] for op in r.ops[q])
        if not leaves and not take:
            continue
        if previous:
            if not any(op["k"]=="ReferenceBranch" for op in r.ops[q]):
                continue
            def reaches_later_arm(t):
                seen=set()
                while t not in seen:
                    seen.add(t)
                    a,z=r.site[t][:2]
                    if lo<=a<z<=hi or leg[0]<=a<z<=leg[1]:
                        return True
                    if len(r.edges[t])!=1 or not leg[4]<=a<z<=leg[5]:
                        break
                    t,=r.edges[t]
                return False
            if not any(map(reaches_later_arm,leaves)):
                continue
        state=r.predict(p,q,False)
        if state not in ("revoked","partial"):
            continue
        releases.append((state,q,live))
    if releases and len({s for s,_,_ in releases})==1:
        return releases


def at_return(r, m, p):
    # The same tail expression can also be stamped on an entry
    # operation by the compiler. At a joined return, require a user
    # use, two real arrivals, and exactly one origin for this input.
    if (m.lane or m.end!=m.line+1 or len(p)!=1 or r.f.shape.get(p)!="mut"):
        return
    options=[]
    for at in r.start[m.end]:
        if not any(e["k"] in ("Move","Copy","Borrow") for e in r.ops[at]):
            continue
        live=affected(r,p,at)
        if len(live)!=1 or r.predict(p,at,False)!="revoked":
            continue
        k,=live
        if live[k][0]!="mutable":
            continue
        cur=at
        seen=set()
        while (cur not in seen and k in affected(r,p,cur) and len(r.incoming[cur])==1):
            seen.add(cur)
            cur,=r.incoming[cur]
        if len(r.incoming[cur])!=2 or k not in affected(r,p,cur):
            continue
        if {k in affected(r,p,t) for t in r.incoming[cur]}=={False,True}:
            options.append(("revoked",at,live))
    first=r.primary([(q,False) for _,q,_ in options])
    if len(first)==1 and all(t[2]==options[0][2] for t in options):
        return [t for t in options if t[1]==first[0][0]]


def kinds(words):
    return {("immutable" if match[1]=="immutable" or match[2]=="immutably" else "mutable")
            for match in KINDS.finditer(words)}


def report(r,m,p,group):
    parts={k.id:(k,e) for k,e in group}
    if m.id not in parts or not any(KINDS.search(w) for w in m.words):
        return
    center=parts[m.id][1]
    if m.role=="line":
        polys=[n for n in center if n.get("points")]
        if len(polys)!=1 or not any("through " in w for w in m.words):
            return
        poly,=polys
        options=at_return(r,m,p)
    elif m.role=="branch_line":
        poly=center
        options=at_test(r,m,p,poly)
    else:
        return
    if not options:
        return
    physical=[(n,e) for n,e in group if "/bevel" not in n.id]
    state=options[0][0]
    brush=visible([e for _,e in physical],poly)
    permitted=set.intersection(*({a for a,_,_ in live.values()} for _,_,live in options))
    errors=[]
    if brush!=state:
        errors.append(["paint",brush,state])
    for n,e in physical:
        if not any(n.words):
            continue
        for style,w in enumerate(n.words):
            if not kinds(w) or not kinds(w)<=permitted or w!=m.words[style]:
                errors.append(["text",n.id,style,w,sorted(permitted)])
    return options,errors


def inspect(d,exported,readers,make_cuts,resolve):
    grouped=defaultdict(list)
    incoming={}
    for m,e in d.strokes:
        grouped[BRANCH.sub("",m.id)].append((m,e))
    for stem,items in grouped.items():
        for m,_ in items:
            if m.id!=stem or not any(KINDS.search(w) for w in m.words):
                continue
            m=resolve(m)
            if not m.binding or m.binding.body not in exported:
                continue
            owner=m.binding.body
            if owner not in readers:
                readers[owner]=make_cuts(d,owner,exported[owner])
            reader=readers[owner]
            place=reader.identity(m)
            if not place:
                continue
            result=report(reader,m,place,items)
            if not result:
                continue
            options,errors=result
            if errors:
                d.flag(m,"incoming loan", [options,errors])
            else:
                d.stats["checked incoming loan "+options[0][0]]+=1
                # Only the measured diagonal gets the incoming cursor.
                # An adjacent vertical at the same row is a separate cut.
                if m.role=="branch_line":
                    for part,_ in items:
                        if "/bevel" not in part.id:
                            incoming[part.id]=(options[0][0],[(q,False) for _,q,_ in options])
    return incoming
