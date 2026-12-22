"""Check owner text on a single returning match arm independently of the join."""
from rv3_loan_connectors import affected, RESTRICTION


def selected(reader, mark, place):
    if mark.role!="branch_line" or len(place)!=1 or mark.end!=mark.line+1:
        return
    leg=reader.d.leg(mark)
    if not leg or leg[-1]!="match":
        return
    a,z,first,last=leg[:4]
    if not first<=mark.line<=last<=mark.end<=leg[7]:
        return
    # Select the block by the compiler's range for this specific body.
    # A brace containing the join or an additional entry is ambiguous.
    ends=[q for q,site in reader.site.items() if site[:2]==(a,z) and len(reader.edges[q])==1
          and next(iter(reader.edges[q]))[0]!=q[0]]
    if len(ends)!=1:
        return
    end,=ends
    join,=reader.edges[end]
    if len(reader.incoming[join])<2 or any(q[0]!=end[0] and a<=x<y<=z
            for q,(x,y,_,_) in reader.site.items()):
        return
    points=[(end[0],i) for i in range(end[1]+1)]
    if not reader.incoming[points[0]] or any(reader.incoming[v]!={u} for u,v in zip(points,points[1:])):
        return
    if any(reader.predict(place,q,False)!="full" or affected(reader,place,q) for q in points):
        return
    possible=[]
    # A restriction on an earlier pattern comparison, or on some
    # other input to the join, can't apply throughout this free block.
    for k,(issue,kind,source,_) in reader.f.loans.items():
        if kind!="exclusive" or source!=place:
            continue
        if k in affected(reader,place,join):
            arrivals=[t for t in reader.incoming[join] if k in affected(reader,place,t)]
            if arrivals and end not in arrivals:
                possible.append((k,issue,arrivals))
                continue
        earlier=[]
        q=points[0]
        seen=set()
        while q not in seen and len(reader.incoming[q])==1:
            seen.add(q)
            q,=reader.incoming[q]
            if not leg[4]<=reader.site[q][0]<reader.site[q][1]<=leg[5]:
                break
            if k in affected(reader,place,q):
                earlier.append(q)
                break
        if earlier:
            possible.append((k,issue,earlier))
    if possible:
        return dict(arm=leg,points=points,join=join,elsewhere=possible)


def inspect(reader,m,place):
    if not any(m.words):
        return
    if interval:=selected(reader,m,place):
        for style,text in enumerate(m.words):
            if RESTRICTION.search(text):
                reader.d.flag(m,"outside arm loan",interval,style)
            else:
                reader.d.stats["checked free match interval"]+=1
