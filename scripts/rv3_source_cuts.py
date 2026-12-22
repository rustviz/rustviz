"""Resolve the compiler side of a visible segment before checking its ink.

A source gap is not necessarily the gap of an adjacent MIR edge. The
entry of a function precedes every argument use. A fork shoulder arrives
at the event before its successor is taken. An early exit's last point
does not describe the surviving path. All comparisons use normal MIR.
"""
from collections import defaultdict


def releases(c, local, row):
    """End of an actual loan on a specific normal edge."""
    for q in c.start[row]:
        for op in c.ops[q]:
            if (op['k'] != 'LoanEnd' or op['place']['local'] != local
                    or op.get('imaginary') or not op.get('successor')):
                continue
            t = tuple(op['successor'])
            k = op.get('loan')
            if t not in c.edges[q] or k not in c.f.loans:
                continue
            issue, kind, lender, _ = c.f.loans[k]
            if (lender not in ((str(local),), (str(local),'*')) or kind=='fake'
                    or not c.f.at(q)[3] & 1<<k or c.f.at(t)[3] & 1<<k):
                continue
            yield q,t,issue


def dots(c, m):
    if not hasattr(c,'cuts_dots'):
        c.cuts_dots=defaultdict(list)
        for t in c.d.marks:
            if t.role=='dot' and t.binding:
                c.cuts_dots[t.binding,t.column].append(t)
    return c.cuts_dots[m.binding,m.column]


def repoint(c,m,p,q,t,leg):
    """G37. The input ends at a release. The reference between that
    release and the overwrite on this same arm must also be visible."""
    if (c.f.shape.get(p)!='mut' or not m.id.endswith('/line')
            or c.predict(p,q,False)!='revoked' or c.predict(p,t,False)!='full'):
        return
    sites=[u for u in c.start[m.line+1] if u[0]==t[0] and u[1]>t[1]
           and leg[0]<=c.site[u][0]<c.site[u][1]<=leg[1] and any(
               op['k']=='Assignment' and op['place']==dict(local=m.binding.local,projection=[])
               for op in c.ops[u])]
    if len(sites)!=1:
        return
    end=sites[0]
    if any(c.predict(p,(t[0],i),False)!='full' for i in range(t[1],end[1]+1)):
        return
    lanes={v.id:v.line for v in dots(c,m) if v.lane==m.lane and v.line in (m.line,m.line+1)}
    pts=sorted((lanes[u],float(e.get("cx")),float(e.get("cy")))
               for e in c.d.panel.iter() if (u:=e.get("data-rv-id")) in lanes
               and e.get("cx") and e.get("cy") and not e.get("transform"))
    from rv3_loan_connectors import lines
    if len(pts)==2 and [v[0] for v in pts]==[m.line,m.line+1]:
        expected=pts[0][1:]+pts[1][1:]
        ink=lines([node for v,node in c.d.strokes
                   if v.handle==m.handle and v.lane==m.lane and v.line==m.line
                   and v.end==m.line+1 and not node.get("transform")])
        if len(ink)==1 and "solid" in ink[0].get("class","").split() and not ink[0].get("transform"):
            line=ink[0]
            css=dict((k.strip(),v.strip()) for k,v in
                     (s.split(":",1) for s in line.get("style","").split(";") if ":" in s))
            if (tuple(float(line.get(a)) for a in ('x1','y1','x2','y2'))==expected
                    and css.get("stroke-dasharray")=="none" and css.get("display")!="none"
                    and css.get("stroke") not in ("none","transparent")
                    and float(css.get("opacity","1"))>=0.25):
                c.d.stats['checked release to overwrite']+=1
                return
    c.d.flag(m,'cut entry',['disconnected release',['full'],p,[q,t,end],leg,pts])


def select(c, m, p, kind, points, incoming):
    if len(p)!=1 or not m.binding:
        return
    b=m.binding
    leg=c.d.leg(m)
    local=b.local
    marks=dots(c,m)
    if (kind=='gap' and m.role=='line' and not leg and m.line==b.line
            and m.end==m.line+1 and c.r['vars'][local]['arg']
            and any(t.line==m.line and ':init_ref_param' in t.id for t in marks)
            and any(t.line==m.end and t.column==m.column and
                    ('move' in t.id or 'lend' in t.id) for t in marks)
            and any(op['k']=='Parameter' and op['place']['local']==local
                    for op in c.ops[0,0])):
        effects=[q for q in c.site if any(
            op['k'] in ('Borrow','Move','Assignment','DropSite')
            and op.get('place',{}).get('local')==local for op in c.ops[q])]
        if effects and min(c.site[q][2] for q in effects)==m.end:
            return 'parameter input', [((0,0),False)]
    if kind=='entry' and leg and m.role=='branch_line' and m.line==m.end:
        # The inherited loan reaches the test. Its release is the
        # destination of the incoming stroke, not its start.
        if any(t.line==m.line and t.lane==m.lane and 'reacquire' in t.id for t in marks):
            choices={(q,t) for q,t,_ in releases(c,local,m.line)
                     if len(c.edges[q])>1 and leg[8]<=c.site[q][0]<c.site[q][1]<=leg[9]
                     and (any(pt[0]==t for pt in points) or t in c.arm(leg)[1])}
            if len(choices)==1:
                q,t=choices.pop()
                repoint(c,m,p,q,t,leg)
                if m.id in incoming and (q,False) in incoming[m.id][1]:
                    return 'before release',[(q,False)]
    if kind=='scope' and not leg and m.role=='line' and m.end==m.line+1:
        # A destructor on the end row can use a guard's borrow.
        # Inspect the input to that drop, not the subsequent cleanup.
        if (any(t.line==m.line and 'lend' in t.id for t in marks)
                and any(t.line==m.end and 'reacquire' in t.id for t in marks)):
            inputs={q for q,_,k in releases(c,local,m.end) if k in c.site
                    and c.site[k][2]==m.line and c.dominates(k,q)
                    and any(op['k']=='DropSite' for op in c.ops[q])}
            if len(inputs)==1:
                return 'live through drop',[(inputs.pop(),False)]
    if (kind=='next' and leg and m.role=='branch_line' and m.line<leg[3]==m.end
            and any(t.line==m.line and t.lane==m.lane and 'reacquire' in t.id for t in marks)):
        selected={(q,t) for q,t,_ in releases(c,local,m.line)
                  if leg[0]<=c.site[q][0]<c.site[q][1]<=leg[1]
                  and any(op['k'] in ('CallResult','DropSite') for op in c.ops[q])}
        if len(selected)==1:
            q,t=selected.pop()
            if all(c.site[u][2] <= m.line or c.site[u][2]>=m.end for u in c.site if c.dominates(t,u)):
                return 'after release',[(q,True,t)]
    if (kind=='gap' and m.role=='branch_line' and not leg
            and any(t.line==m.line and 'break_jump' in t.id for t in marks)
            and any(lo==m.line for _,_,lo,_ in c.d.hir['break'])):
        # Independent HIR break argument, reaching-definition analysis
        # and rustc rejection both inside the block and at its join.
        if proof:=c.d.break_read(m,b):
            if 'join' in proof:
                return 'block join',[(tuple(proof['join']),False)]
    if kind=='tail' and c.escapes.get(b):
        # One statement consumes a value and returns. The other consumes
        # the same value on the complementary arm of the same switch.
        escapes=[(t,begin) for t,begin,_,lo,hi in c.escapes[b]
                 if lo==hi==m.line and 'exit_path_move' in t.id]
        if len(escapes)!=1:
            return
        t,begin=escapes[0]
        arm=c.d.leg(t)
        if not arm or arm[-1]!='if':
            return
        other={g for g in c.f.legs.values() if g[4:8]==arm[4:8] and g[-1]=='else'}
        if len(other)!=1:
            return
        peer=other.pop()
        def moves(inside):
            return [q for q,(a,z,_,_) in c.site.items() if inside[0]<=a<z<=inside[1]
                    and any(op['k']=='Move' and op.get('move_out') and
                            op['place']==dict(local=local,projection=[]) for op in c.ops[q])]
        first,second=moves(arm),moves(peer)
        if (len(first)!=1 or len(second)!=1 or c.site[first[0]][2]!=m.line
                or c.site[first[0]][1]>begin or c.site[second[0]][2]<=m.line):
            return
        if m.role=='branch_line' and m.line==m.end and m.lane==t.lane:
            return 'leaving arm',[(first[0],False)]
        if m.role=='line' and not m.lane and m.line<m.end<=c.site[second[0]][2]:
            return 'surviving arm',[(second[0],False)]
