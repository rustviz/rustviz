"""Compare actual SVG stroke paint with rustc at the displayed source gap.

Inputs are the final timeline, source locations, normal MIR edges, an HIR
walk and a separate compiler's dataflow cursors. No RustViz site tables,
access facts, proof records or encoded privilege/permission inputs.
"""
from bisect import bisect_right
from collections import defaultdict
from dataclasses import replace
import re

import rv3_cuts
import rv3_component_moves

NAMES = {"full_privilege":"full", "partial_privilege":"partial", "revoked_privilege":"revoked",
         "full_privilege_uninit":"uninit", "full_privilege_gray":"gray", "partial_privilege_gray":"gray"}


def loc(p):
    return "bb%d[%s]" % p


def keys(bits):
    while bits:
        l = bits & -bits
        yield l.bit_length()-1
        bits ^= l


def closure_window(d, m):
    """Locate an actual closure value and the end of its enclosing let."""
    b = m.binding
    decl = d.decls.get(b)
    if (not decl or m.role != "line" or m.column != b.name
            or not decl[2] <= m.line < decl[3] < m.end):
        return None
    local = d.bodies[b.body]["vars"][b.local]
    if (local.get("closure") is None or not local.get("user")
            or not decl[0] <= b.start < b.stop <= decl[1]
            or local["source"]["macros"]):
        return None
    return decl[3]


def closure_caption(d, m, stop):
    """The printed row can differ from the HIR row after a hidden line.

    Keep the HIR row for the ink cut. Resolve the Brief citation back
    through the actual code panel and require a unique printed row.
    """
    labels = [line for line, source in d.physical.items() if source == stop]
    return bool(stop and len(labels) == 1 and m.binding and tuple(m.words) == (
        f"{m.binding.name} isn’t in scope until its let ends.",
        f"{m.binding.name} comes into scope after the let on L{labels[0]}.",
    ))


def receiving_let(d, binding, decl):
    """Recover the particular let, including lets in a closure body.

    HIR ids are relative to the outer owner even when MIR is separate.
    Require a single matching HIR definition in the pattern and the
    innermost MIR body around the entire declaration.
    """
    a, z, lo, hi = decl
    v = d.bodies[binding.body]["vars"][binding.local]
    if not v.get("user") or v["source"]["macros"]:
        return False
    owners = sorted((end-start, body) for start,end,_,_,body in d.hir["body"]
                    if start <= a < z <= end)
    if not owners or owners[0][1] != binding.body:
        return False
    matches = [(owner,l,r) for l,r,_,_,owner,_,start,end,ll,hh,pa,pz,*_ in d.hir["initializer"]
               if (start,end,ll,hh)==decl and a<=pa<=binding.start<binding.stop<=pz<=l<r<=z]
    if len(matches) != 1:
        return False
    owner = matches[0][0]
    return sum(1 for l,r,_,_,o,_,s in d.hir["definition"]
               if (owner,binding.start,binding.stop,binding.name)==(o,l,r,str(s))) == 1


def split_ink(line, pattern, window):
    # Expand the actual non-repeating dash intervals in diagram space.
    # Require the original vertical, the complete 4px on/off pattern up
    # to the source boundary, and uninterrupted access after it.
    y, bound, bottom = window
    if (line.get("transform") or not y < bound < bottom or not pattern
            or not re.fullmatch(r"[0-9]+(?: [0-9]+)+", pattern)):
        return False
    try:
        if (float(line.get("x1")) != float(line.get("x2"))
                or float(line.get("y1")) != y or float(line.get("y2")) != bottom):
            return False
        lengths = list(map(int, pattern.split()))
    except (ValueError, TypeError):
        return False
    if len(lengths) % 2 or sum(lengths) != bottom - y:
        return False
    for i, span in enumerate(lengths):
        if not span:
            continue
        if y < bound:
            if i % 2 != ((y - window[0]) // 4) % 2 or span != min(4, bound-y):
                return False
        elif i % 2:
            return False
        y += span
    return y == bottom


def painted(e, state, window=None):
    lines = 0
    for item in e.iter():
        if not item.tag.endswith("}line") and item.tag != "line":
            continue
        style = dict((k.strip(),v.strip()) for k,v in
                     (s.split(":",1) for s in item.get("style","").split(";") if ":" in s))
        lent = "lent" in item.get("class","").split()
        if lent != (state=="revoked"):
            return False
        lines += 1
        if window:
            if state != "full" or not split_ink(item,style.get("stroke-dasharray"),window):
                return False
        elif not lent:
            if style.get("stroke-dasharray") != ("4 4" if state in ("uninit","gray") else "none"):
                return False
    return state is not None and (not window or lines in (1, 2))


class Cuts:
    def __init__(self, d, body, facts):
        self.d = d
        self.owner = body
        self.r = d.bodies[body]
        self.f = facts
        self.edges = defaultdict(set)
        self.incoming = defaultdict(set)
        self.site = {}
        self.start = defaultdict(list)
        self.end = defaultdict(list)
        self.gaps = defaultdict(list)
        self.by_arm = {}
        for block in self.r["blocks"]:
            if not block["real"] or block["cleanup"]:
                continue
            bb, last = block["end"]
            for j in range(last+1):
                q = (bb,j)
                s = self.r["sites"][loc(q)]
                a,z = s["callsite"]
                lo,hi = s["line"],bisect_right(d.offs,z)
                self.site[q] = (a,z,lo,hi)
                self.start[lo].append(q)
                self.end[hi].append(q)
                for t in block["targets"] if j==last else [(bb,j+1)]:
                    t = tuple(t)
                    if self.r["blocks"][t[0]]["cleanup"]:
                        continue
                    self.edges[q].add(t)
                    self.incoming[t].add(q)
                    target = self.r["sites"][loc(t)]["line"]
                    if target > hi:
                        self.gaps[hi].append((q,t))
        self.ops = defaultdict(list)
        for op in self.r["events"]:
            self.ops[tuple(op["at"])].append(op)
        self.loops = [t for t in d.hir["loop"] if any(
            a<=t[0]<t[1]<=z and own==body for a,z,_,_,own in d.hir["body"])]
        self.returns = [pair[:2] for pair in d.hir["leave"] if pair[-1]==body]
        self.jumps = [item for tag in ("return","break","continue","question") for item in d.hir[tag]
                      if any(u<=item[0]<item[1]<=v and owner==body for u,v,_,_,owner in d.hir["body"])]
        self.escapes = defaultdict(list)
        for t in d.marks:
            if t.role!="dot" or not t.binding or t.binding.body!=body or ":exit_path_" not in t.id:
                continue
            for a,z,lo,hi,*_ in self.jumps:
                if lo<=t.line<=hi:
                    self.escapes[t.binding].append((t,a,z,lo,hi))
        self.inners = [(a,z,l,h) for a,z,l,h,own in d.hir["body"] if own!=body]
        self.activation = {x["loan"]:tuple(x["activate"]) for x in self.r["loans"] if x.get("activate")}
        self.prefixes = defaultdict(list)
        for pp,mask in facts.places.items():
            for i in range(1,len(pp)):
                self.prefixes[pp[:i]].append((pp,mask))

    def identity(self, m):
        b = m.binding
        root,_,tail=m.column.partition(".")
        p = (str(b.local),)
        if not tail:
            return p
        typ = self.f.fields.get((b.start,b.stop,"."+tail))
        if typ is not None:
            path,shape = typ
            pp = p+path
            self.f.shape[pp]=shape
            return pp
        idx = next((path for path,v in self.d.members[b].items() if v==tail),None)
        if idx is not None:
            return p+tuple(map(str,idx))
        return None

    @staticmethod
    def inside(x,y,a,z):
        return a<=x<y<=z

    def arm(self, leg):
        if leg not in self.by_arm:
            a,z=leg[:2]
            # Synthetic drops and end braces often use a single byte at
            # an arm's edge. Only follow those from inside the arm.
            mine={q for q,(u,v,_,_) in self.site.items() if a<=u<v<=z}
            # A single brace can be shared by the two break edges.
            # Measure immediately before the merged successor, not
            # inside a brace chosen by rustc as its display span.
            shared={q for q in mine if self.site[q][:2]==(z-1,z) and
                    self.incoming[q]-mine and self.incoming[q]&mine}
            for q in shared:
                mine.discard(q)
            head={q for q in mine if not self.incoming[q] or self.incoming[q]-mine}
            tail={q for q in mine if self.edges[q]-mine}
            self.by_arm[leg]=mine,head,tail
        return self.by_arm[leg]

    def start_arm(self, leg):
        member,head,_=self.arm(leg)
        a,z=leg[8:10]
        if leg[-1]=="question":
            # The syntactic question mark is reused on cleanup and
            # on success. Select the actual ControlFlow split first.
            controls=[q for q,(x,y,*_) in self.site.items() if (x,y)==leg[4:6]
                      and len(self.edges[q])>1 and self.r["blocks"][q[0]].get("switch")]
            if len(controls)==1:
                q,=controls
                branch=[t for t in self.edges[q] if self.site[t][:2]==leg[:2] and
                        t[0] not in self.r["blocks"][q[0]].get("invalid",())]
                if len(branch)==1:
                    return branch
                return controls
        if leg[-1]=="match":
            # A pattern itself may take a payload. The slant into
            # that pattern precedes its first move.
            pats={q for q,(u,v,_,_) in self.site.items() if a<=u<v<=z}
            entry={q for q in pats if not self.incoming[q] or self.incoming[q]-pats}
            if entry:
                return sorted(entry)
        if leg[-1] in ("if","else","while","skip","loop-exit","rhs","short-circuit"):
            # The discriminant, not the arm's body, determines when
            # the source match has finished evaluating the test.
            switches=[q for q,(u,v,_,_) in self.site.items()
                      if a<=u<v<=z and len(self.edges[q])>1]
            if switches:
                return sorted(switches)
        return sorted(head)

    def cross(self, q, exits):
        # An assignment on call success is visible at the successor.
        # Loan expiry is a before-effect of the next MIR operation.
        # An arm has not yet joined its siblings. At a shared
        # successor use its incoming state, not the merged one.
        return [((t,False) if len(self.incoming[t])==1 else (q,True,t))
                for t in sorted(exits)] or [(q,True)]

    def outer_entry(self,leg,binding=None):
        qs=self.start_arm(leg)
        if leg[-1] in ("if","else","skip","while","loop-exit","short-circuit","rhs"):
            whole=leg[4:6]
            inside=leg[-1] in ("if","while","rhs")
            # Choose a target by which HIR arm it enters. The false
            # target can be synthetic, in which case it is the only
            # successor left after identifying the body entry.
            if whole==leg[:2]==leg[8:10] and self.d.source[slice(*whole)].lstrip().startswith(
                    (b"assert!",b"assert_eq!",b"assert_ne!",b"debug_assert!")) and len(qs)==1:
                # An assert can be expanded to if !(condition) with
                # both branches covering the same callsite. Identify
                # the divergent reporting arm by its CFG successor.
                q,=qs
                diverge=[t for t in self.edges[q] if not self.edges[tuple(self.r["blocks"][t[0]]["end"])]]
                if len(diverge)==1:
                    return [(t,False) for t in self.edges[q] if (t in diverge)==inside]
            other=next((a for (owner,_),a in self.d.legs.items()
                        if owner==self.owner and a[4:6]==whole and a[-1] in ("if","while","rhs")),None)
            if other:
                yes,_,_=self.arm(other)
                choices=[]
                for q in qs:
                    entered=[]
                    for t in sorted(self.edges[q]):
                        todo=[t]
                        visited=set()
                        while todo:
                            x=todo.pop()
                            if x in visited:
                                continue
                            visited.add(x)
                            if x in yes and self.site[x][:2] != (other[1]-1,other[1]):
                                entered.append(t)
                                break
                            a,z=self.site[x][:2]
                            if (a,z)==whole or leg[8]<=a<=z<=leg[9]:
                                todo.extend(self.edges[x])
                    if entered and self.edges[q]-set(entered):
                        choices.extend((t,False) for t in self.edges[q] if (t in entered)==inside)
                if choices:
                    if len(choices)>1 and inside and binding:
                        # A slant ends at the pattern's move dot when
                        # the first test in a let chain takes a field.
                        # Otherwise use the edge entering the body.
                        moves=[(q,False) for q in self.site if leg[8]<=self.site[q][0]<self.site[q][1]<=leg[9]
                               and any(e["k"]=="Move" and e["place"]["local"]==binding.local for e in self.ops[q])]
                        if moves:
                            return self.primary(moves)
                        if len(qs)>1:
                            last=max(self.site[q][1] for q in qs)
                            final=[t for t in choices if any(t[0] in self.edges[q] for q in qs if self.site[q][1]==last)]
                            if final:
                                return sorted(set(final))
                    return sorted(set(choices))
        return [(q,False) for q in qs]

    def primary(self, candidates):
        # Keep the first observation on each path. Some MIR operands
        # inherit the original scrutinee's line even inside a guard.
        # They do not take control back to the top of the match.
        unique=list(dict.fromkeys(candidates))
        if len(unique)<2:
            return unique
        qs={pt[0] for pt in unique}
        initial=[]
        for item in unique:
            bb,j=item[0]
            if not any(k==bb and t<j for k,t in qs):
                initial.append(item)
        # An intermediate synthetic MIR span can point back up to
        # the scrutinee after control has already entered a guard.
        # Follow a unique predecessor chain without crossing a loop.
        if len(initial)<2:
            return initial
        wanted={pt[0] for pt in initial}
        def earliest(q):
            seen={q}
            while len(self.incoming[q])==1:
                prev,=self.incoming[q]
                if prev in seen or self.site[prev][2]>self.site[q][3]+1:
                    break
                if prev in wanted:
                    return False
                seen.add(prev)
                q=prev
            return True
        return [pt for pt in initial if earliest(pt[0])] or initial

    def next_source(self,row,end,member):
        for l in range(row+1,end+1):
            starts=[]
            for t in self.start[l]:
                if member is not None and t not in member:
                    continue
                a,z,lo,hi=self.site[t]
                if (not self.incoming[t] or any(self.site[q][3]<=row or (
                        self.site[q][2]<=row and self.site[q][0]<=a<z<=self.site[q][1])
                        for q in self.incoming[t])):
                    starts.append((t,False))
            if starts:
                return self.primary(starts)
        return []

    def side(self,m):
        # A stroke to an exit dot ends *at* the take. Its neighbouring
        # continuation starts on the arm which bypassed that exit.
        for dot,a,z,lo,hi in self.escapes[m.binding]:
            if not lo<=m.line<=hi:
                continue
            if m.line==m.end and m.lane==dot.lane:
                ops=[(q,False) for q in self.start[m.line] if a<=self.site[q][0]<self.site[q][1]<=z and
                     any(e["k"] in ("Move","Copy","DropSite","Borrow","Assignment") and
                         e.get("place",{}).get("local")==m.binding.local for e in self.ops[q])]
                if ops:
                    return "departure",self.primary(ops)
            leg=self.d.leg(dot)
            if leg and m.lane!=dot.lane and leg[-1] in ("if","while"):
                peers=[s for (own,_),s in self.d.legs.items() if own==self.owner and s[4:6]==leg[4:6]
                       and s[-1] in ("skip","loop-exit")]
                if len(peers)==1:
                    targets=self.outer_entry(peers[0])
                    if targets:
                        return "bypass",targets
        return None

    def before_merge(self, leg, starts):
        """When rustc gives the join the closing brace of an arm,
        use only incoming edges from that arm. A synthetic Goto may
        use the whole if as its span, even on the written else edge.
        Require a real split with separate origins in the two arms.
        """
        if not leg or leg[-1] not in ("match","if","else"):
            return starts
        out=[]
        for point in starts:
            q=point[0]
            if (len(point)!=2 or point[1] or len(self.incoming[q])<2 or
                    self.site[q][:2]!=(leg[1]-1,leg[1])):
                out.append(point)
                continue
            def origin(prev):
                seen=set()
                while prev not in seen:
                    seen.add(prev)
                    u,v=self.site[prev][:2]
                    if leg[0]<=u<v<=leg[1] and (u,v)!=(leg[1]-1,leg[1]):
                        return True
                    if (u,v)!=leg[4:6]:
                        return False
                    if len(self.incoming[prev])!=1:
                        return None
                    prev,=self.incoming[prev]
                return None
            edges={p:origin(p) for p in self.incoming[q]}
            if set(edges.values())=={True,False}:
                out.extend((p,True,q) for p,ours in sorted(edges.items()) if ours)
            else:
                out.append(point)
        return out

    def points(self,m):
        where,points=self.raw_points(m)
        if where=="next" and not points:
            from rv3_alternative_fields import nested_match
            if joint:=nested_match(self,m):
                return "inner match",joint
            if tail:=self.matched_tail(m):
                return "matched tail",tail
        return where,self.before_merge(self.d.leg(m),points)

    def matched_tail(self, m):
        # HIR exports the successful let-else at the semicolon.
        # A later use in that lane can run up to the loop's brace.
        # The else path can have a different end on the same row.
        # Select by the actual last use, then test every instruction
        # in the final block from that statement to the slot's end.
        leg = self.d.leg(m)
        if not leg or leg[-1] != "matched" or m.line <= leg[3] or not m.binding:
            return
        slot = {"local": m.binding.local, "projection": []}
        uses = [q for q in self.start[m.line] if self.site[q][0] >= leg[5]
                and any(op["k"] == "ReferenceLastUse" and op["place"] == slot for op in self.ops[q])]
        if len(uses) != 1:
            return
        ends = [q for q in self.start[m.end] if self.dominates(uses[0], q)
                and any(op["k"] == "ScopeEnd" and op["place"] == slot for op in self.ops[q])]
        if len(ends) != 1:
            return
        block, stop = ends[0]
        start = (block, 0)
        if (start not in self.start[m.line] or self.site[start][0] < leg[5]
                or not self.dominates(uses[0], start)):
            return
        return [((block, i), False) for i in range(stop+1)]

    def guard_cut(self,m,leg):
        # Match legs include the source rows of the guard *before*
        # the arm body. A cut there is after evaluation of the
        # preceding guard statement, not at pattern entry. Include
        # every MIR copy of the guard (notably for or-patterns).
        if leg[-1]!="match":
            return []
        matches=[g for g in self.d.hir["guard"] if g[4]==self.owner
                 and f"{g[5]}.{g[6]}"==m.lane and g[7:9]==leg[8:10]
                 and g[1]<=leg[0] and g[2]<m.line<m.end<=g[3]]
        if len(matches)!=1:
            return []
        a,z=matches[0][:2]
        return sorted((t,False) for q,t in self.gaps[m.line]
                      if self.site[t][2]==m.end and all(
                          a<=self.site[k][0]<self.site[k][1]<=z for k in (q,t)))

    def guard_slots(self,b):
        # A single HIR let in a repeated guard can have a different
        # MIR slot on each visit. Resolve by *definition* and matching
        # user-local assignments, never by the expected paint.
        peers=self.d.equivalent.get((b.body,b.start,b.stop),())
        if len(peers)<2 or b not in self.d.decls:
            return {}
        a,z,_,_=self.d.decls[b]
        if (sum(g[4]==self.owner and g[0]<=a<z<=g[1] for g in self.d.hir["guard"])!=1
                or sum(t[:2]==(b.start,b.stop) for t in self.f.defs[b.name])!=1):
            return {}
        writes={}
        for v in peers:
            var=self.r["vars"][v.local]
            if (not var.get("user") or var.get("guard_ref") or v.name!=b.name
                    or var["ty"]!=self.r["vars"][b.local]["ty"]
                    or var["source"]["span"]!=[b.start,b.stop]):
                return {}
            assigned=[q for q,ops in self.ops.items() if q in self.site
                      and a<=self.site[q][0]<self.site[q][1]<=z and any(
                          op["k"]=="Assignment" and op["place"]==dict(local=v.local,projection=[])
                          for op in ops)]
            if len(assigned)!=1:
                return {}
            writes[v.local]=assigned[0]
        if len({self.site[q][:2] for q in writes.values()})!=1:
            return {}
        return writes

    def predictions(self,m,p,points,*,fields=()):
        writes=self.guard_slots(m.binding)
        if not writes:
            return {self.predict(p,*pt,fields=fields) for pt in points}
        values=set()
        for pt in points:
            q,after=pt[:2]
            roots=[l for l,s in writes.items() if self.dominates(s,q) and (s!=q or after)]
            dead=self.f.at(q,after)[2]
            if len(roots)!=1 or any(not dead & (1<<l) for l in writes if l!=roots[0]):
                values.add("ambiguous guard local")
            else:
                values.add(self.predict((str(roots[0]),)+p[1:],*pt))
        return values

    def nested_turn(self,m):
        # A for-loop test can leave without executing its body. At
        # adjacent closing braces of nested for loops take the inner
        # completion reaching the next outer test. The outer None
        # edge, though also mapped to the outer brace, skips this cut.
        if m.lane or m.end!=m.line+1:
            return []
        closing={t[:4] for t in self.f.legs.values() if t[-1]=="for"
                 and t[:2]==t[4:6] and t[3] in (m.line,m.end) and t[:4] in self.loops}
        pairs=[(i,o) for i in closing for o in closing if i[3]==m.line and o[3]==m.end
               and o[0]<i[0]<i[1]<o[1]]
        if len(pairs)!=1:
            return []
        inner,outer=pairs[0]
        cuts=[]
        for q in self.end[m.line]:
            if self.site[q]!=inner or len(self.edges[q])!=1:
                continue
            t,=self.edges[q]
            if self.site[t]!=outer:
                continue
            seen=set()
            at=t
            while at not in seen and self.site[at]==outer and len(self.edges[at])==1:
                seen.add(at)
                nxt,=self.edges[at]
                if self.dominates(nxt,q) and self.site[nxt]==outer:
                    cuts.append((t,False))
                    break
                at=nxt
        return cuts

    def aggregate_cut(self,m,member):
        # An aggregate's MIR assignment spans the *whole* initializer.
        # The last operand is available before the closing delimiter.
        # In particular the reservation of an earlier operand has not
        # yet been activated. Identify the consumed last operand and
        # the activation in that same aggregate, on a single edge.
        pts=[]
        for k,t in self.activation.items():
            if t not in self.site or member is not None and t not in member:
                continue
            q,kind,source,_=self.f.loans[k]
            if kind!="reserved" or source[0]!=str(m.binding.local) or q not in self.site:
                continue
            x,y,lo,hi=self.site[t]
            a,z,first,last=self.site[q]
            if not (lo<=first<=last<m.line<hi==m.end and x<=a<z<=y):
                continue
            if (len(self.incoming[t])!=1 or not any(v["k"]=="Assignment" for v in self.ops[t])
                    or not any(v["k"]=="Activation" and v.get("loan")==k for v in self.ops[t])):
                continue
            prev,=self.incoming[t]
            u,v,l,h=self.site[prev]
            if not (z<=u<v<=y and l==h==m.line and self.edges[prev]=={t} and
                    any(r["k"]=="Assignment" and s["k"]=="Move" and r["place"]==s["place"]
                        for r in self.ops[prev] for s in self.ops[t])):
                continue
            pts.append((prev,True,t))
        return sorted(set(pts))

    def return_drop(self,m):
        """The diagonal to a return's own drop dot has no HIR arm.
        Match both ends of the physical segment, then the HIR return,
        result store and unique normal continuation to this local's drop.
        """
        if m.role != "branch_line" or not m.lane or self.d.leg(m) or m.line != m.end:
            return
        b=m.binding
        spans=[(a,z) for a,z,lo,hi,owner in self.d.hir["leave"]
               if owner==self.owner and lo==hi==m.line]
        if len(spans)!=1:
            return
        a,z=spans[0]
        dots=[x for x in self.d.marks if x.role=="dot" and x.handle==m.handle
              and x.line==m.line and x.lane==m.lane and (not x.binding or x.binding==b)]
        if len(dots)!=1 or m.handle not in self.d.axes:
            return
        circles=[k for j in self.d.panel.iter() if j.get("data-rv-id")==dots[0].id
                 for k in j.iter() if k.get("cx") and k.get("cy") and k.get("r")]
        members=[e for x,e in self.d.strokes if x.handle==m.handle and x.id==m.id]
        if len(circles)!=1 or len(members)!=1 or not members[0].get("x2"):
            return
        x,y,u,v=[float(members[0].get(k)) for k in ("x1","y1","x2","y2")]
        cx,cy,r=[float(circles[0].get(k)) for k in ("cx","cy","r")]
        if y>=v or abs(self.d.axes[m.handle]-x)>r or abs(self.d.axes[m.handle]-cx)<=r:
            return
        # An early return can split above its source row, then run
        # straight down to the drop. Account for both sides of the
        # bend and still check the same HIR and MIR locations below.
        bent = (u-cx)**2+(v-cy)**2>r**2
        if bent:
            from rv3_return_stub import elbow, whole
            if not elbow(self.d, m, dots[0], cx, cy, r):
                return
        stores=[q for q,(i,j,*_) in self.site.items() if a<=i<j<=z
                and any(op["place"]=={"local":0,"projection":[]}
                        and op["k"] in ("CallResult","Assignment") for op in self.ops[q])]
        if len(stores)!=1:
            return
        at=stores[0]
        seen=set()
        while at not in seen:
            seen.add(at)
            if any(op["place"]=={"local":b.local,"projection":[]} and op["k"]=="DropSite"
                   for op in self.ops[at]):
                if bent and not whole(self, m, at):
                    return
                return at
            if len(self.edges[at])!=1:
                return
            at=next(iter(self.edges[at]))

    def raw_points(self,m):
        leg = self.d.leg(m)
        row=m.line
        member=None
        binding=m.binding
        if m.lane and not leg and (drop:=self.return_drop(m)):
            return "return drop", [(drop,False)]
        if self.loops and m.role == "line" and not m.lane:
            from rv3_loop_exits import prove
            if proof := prove(self.d, m):
                return "loop result", [(proof["join"], False)]
        if branch:=self.side(m):
            return branch
        if binding.name=="iter" and binding.start<binding.stop and any(
                tag=="for" and (a,z)==(binding.start,binding.stop)
                for a,z,*_,tag in self.f.legs.values()):
            # The hidden iterator is held between next calls. Its
            # temporary reborrow *in* next is a different instant.
            refs=[(q,False) for q,ops in self.ops.items() if q in self.site
                  and self.site[q][:2]==(binding.start,binding.stop)
                  and any(o["k"]=="Borrow" and o["place"]["local"]==binding.local for o in ops)]
            if refs:
                return "for",refs
        if leg:
            a,z,lo,hi=leg[:4]
            member,head,tail = self.arm(leg)
            if row < lo or row==m.end==leg[6] and row<=lo:
                if pts:=self.guard_cut(m,leg):
                    return "guard",pts
                return "entry",self.outer_entry(leg,binding)
            if row >= hi and member:
                # Guard failure can carry the start byte of an arm
                # body on StorageDead, but never executes that body.
                # Exclude synthetic closing quotes on such a route.
                leaving=[q for q in tail if not (self.site[q][1]-self.site[q][0]==1
                         and any(e["k"]=="ScopeEnd" for e in self.ops[q]) and
                         not any(x in member for x in self.incoming[q]))]
                visits=[p for q in sorted(leaving) for p in self.cross(q,self.edges[q]-member)]
                return "exit",visits
        if len(self.loops)>1 and (pts:=self.nested_turn(m)):
            return "inner loop end",pts
        if self.activation and (pts:=self.aggregate_cut(m,member)):
            return "aggregate",pts
        # Captures are held during the inner body. Inspect the outer
        # call before the return edge, not a point inside the callee.
        for a,z,l,h in self.inners:
            if l<=row<h:
                calls=[q for q,(x,y,lo,hi) in self.site.items() if x<=a<z<=y and
                       any(e["k"]=="CallResult" for e in self.ops[q])]
                if calls:
                    width=min(self.site[q][1]-self.site[q][0] for q in calls)
                    return "capture",[(q,False) for q in calls if self.site[q][1]-self.site[q][0]==width]
        visits=[]
        for q,t in self.gaps[row]:
            if member is not None and q not in member:
                continue
            # A closing brace belongs to the next arm on exits from
            # the test. It does not execute that arm's first statement.
            if self.site[t][2] > m.end and any(a<=self.site[q][0]<z for a,z in self.returns):
                continue
            visits.append((t,False))
        if not leg:
            # A binding introduced by a pattern is absent on a failed
            # match. Identify it by HIR offset, not the painted state.
            bound=m.binding
            scopes=[s for (owner,_),s in self.d.legs.items() if owner==bound.body and len(s)>11
                    and s[8]<=bound.start<bound.stop<=s[9] and s[-1] in ("match","if","while","for")
                    and s[10]<=row<s[3]]
            if scopes:
                visits=[pt for pt in visits if any(s[0]<=self.site[pt[0]][0]<s[1] for s in scopes)]
        reached=self.next_source(row,m.end,member)
        if visits:
            nearest=min(self.site[t][2] for t,_ in visits)
            if reached and min(self.site[t][2] for t,_ in reached)<nearest:
                return "next",reached
            if nearest<=m.end:
                visits=[pt for pt in visits if self.site[pt[0]][2]==nearest]
            return "gap",self.primary(visits)
        if reached and min(self.site[q][2] for q,_ in reached)<m.end:
            return "next",reached
        # A closing brace can have no incoming line transition, e.g.
        # after a full-span assignment of the block result. Observe
        # the still-live variable at its own destructor / StorageDead
        # before a sibling arm rejoins. Do not follow a different
        # local's scope end or the other edge's synthetic unit store.
        closing=[]
        for q in self.end[m.end]:
            x,y,_,_=self.site[q]
            if member is not None and q not in member:
                continue
            if (self.d.source[x:y].strip() not in (b"}",b")") and not
                (any(self.d.source[a:z].startswith(b"for ") and lo<=binding.line and hi==m.end and
                     (a,z)==(x,y) for a,z,lo,hi in self.loops))):
                continue
            if any(op["k"] in ("DropSite","ScopeEnd") and op["place"]["local"]==binding.local
                   for op in self.ops[q]):
                closing.append((q,False))
        if closing:
            # Elaboration may generate another drop on an earlier
            # return. Only the path that reached the displayed row
            # can describe a line after it.
            def came_from_row(pt):
                q=pt[0]
                seen=set()
                while q not in seen:
                    seen.add(q)
                    u,v,lo,hi=self.site[q]
                    if lo==hi==row:
                        return True
                    if hi<row or len(self.incoming[q])!=1:
                        return False
                    q=next(iter(self.incoming[q]))
                return False
            traced=[pt for pt in closing if came_from_row(pt)]
            return "scope",self.primary(traced or closing)
        if reached:
            return "next",reached
        active = {q for q in self.end[row] if member is None or q in member}
        if active:
            # Drop divergent calls from a gap leading to another row.
            tail = [pt for q in sorted(active) for t in sorted(self.edges[q]-active)
                    if self.site[t][2]>row or not any(
                        x in active for x in self.edges[t])
                    for pt in self.cross(q,{t})]
            if tail:
                return "tail",self.primary(tail)
        nexts = [t for t in self.start[m.end] if member is None or t in member]
        if nexts:
            return "next",self.primary([(t,False) for t in nexts if not self.incoming[t] or self.incoming[t]-set(nexts)])
        if leg and row==lo:
            return "start",self.outer_entry(leg)
        # Empty blocks, comments and skipped statements have no
        # effect here. Identify the enclosing lexical expression
        # and its actual entry or the surrounding crossing edge.
        spans=[q for q in self.start[row] if self.site[q][3]==m.end
               and (member is None or q in member)]
        if spans:
            return "span",self.primary([(q,False) for q in spans])
        for prev in range(row-1,0,-1):
            skip=[(t,False) for q,t in self.gaps[prev] if self.site[t][2]>=m.end and
                  (member is None or (q in member and t in member))]
            if skip:
                return "skip",self.primary(skip)
        return "next",[]

    def dominates(self, q, t):
        # A reservation only becomes exclusive after activation.
        if q is None:
            return False
        if q[0]==t[0]:
            return q[1]<=t[1]
        b=t[0]
        while b in self.f.dominator:
            b=self.f.dominator[b]
            if b==q[0]:
                return True
        return False

    def active(self,k,q,after):
        # rustc_borrowck::path_utils::is_active. Entry at activation
        # counts. On a path where the loan is live but the reservation
        # does not dominate (e.g. a join), it is also active. Only the
        # interior of the reservation is exempt. An after-effect at
        # issuance precedes entry at the next instruction.
        a=self.activation.get(k)
        if a is None:
            return False
        site=self.f.loans[k][0]
        if after and q==site:
            return False
        successor=site[0],site[1]+1
        return self.dominates(a,q) or not self.dominates(successor,q)

    def variant_moves(self,m,p,points):
        # Reconstruct the selected variant and field from rustc before
        # the arm merges. Another arm can lose another field at the same
        # join. Destruction of the owner itself is not a field take.
        leg=self.d.leg(m)
        if not leg or leg[-1]!="match" or not points or len(p)!=1:
            return
        by_variant=defaultdict(set)
        for q,ops in self.ops.items():
            if q not in self.site:
                continue
            a,z=self.site[q][:2]
            if not (leg[8]<=a<z<=leg[9] or leg[0]<=a<z<=leg[1]):
                continue
            for op in ops:
                if op["k"]!="Move" or not op.get("move_out") or op.get("copy_type"):
                    continue
                place=op["place"]
                path=place["projection"]
                base=p
                if path[:1]==["deref"]:
                    base=p+("*",)
                    path=path[1:]
                if (str(place["local"])!=p[0] or len(path)!=2 or
                        not isinstance(path[0],dict) or not isinstance(path[1],dict)
                        or "downcast" not in path[0] or "field" not in path[1]):
                    continue
                parent=base+("v"+str(path[0]["downcast"]),)
                slot=path[1]["field"]
                key=parent+(str(slot),)
                if parent not in self.f.variants or key not in self.f.places:
                    continue
                mask=self.f.places[key]
                def removed(t,after,*_):
                    init,gone,dead,_=self.f.at(t,after)
                    return (bool(gone&mask) and not init&mask and init&self.f.places[p] and
                            not (dead & 1<<int(p[0])) and self.dominates(q,t) and (q!=t or after))
                if all(removed(*pt) for pt in points):
                    by_variant[parent].add(slot)
        if len(by_variant)!=1:
            return
        (parent,absent),=by_variant.items()
        name,fields=self.f.variants[parent]
        self.d.stats["certain variant exits"]+=1
        if "*" in parent:
            self.d.stats["certain boxed variant exits"]+=1
        for i,words in enumerate(m.words):
            if not words:
                continue
            if re.search(r"\b(?:may (?:already )?have (?:been )?moved|possible (?:partial )?move)\b",words,re.I):
                self.d.flag(m,"variant certainty",[name,sorted(absent),points],i)
            if not re.search(r"move|use.+whole|[Pp]artial",words):
                continue
            wrong=[v for k,(v,_) in self.f.variants.items() if k[:-1]==parent[:-1] and k!=parent and
                   re.search(r"(?<!\w)"+re.escape(v)+r"(?!\w)",words)]
            if wrong:
                self.d.flag(m,"wrong variant",[name,wrong,points],i)
            for slot,field in enumerate(fields):
                if not field.isdecimal():
                    expr=r"(?<!\w)"+re.escape(field)+r" in the "+re.escape(name)+r" variant"
                else:
                    order=["first","second","third","fourth","fifth"]
                    expr=(order[slot]+" field" if slot<len(order) else r"field number "+str(slot+1))
                    expr+=r" (?:of|in) "+re.escape(name)+r"\("
                if slot not in absent and re.search(expr,words):
                    self.d.flag(m,"wrong variant field",[name,fields,sorted(absent),points],i)

    def predict(self, p, q, after, into=None, *, fields=()):
        init,gone,dead,loans = self.f.at(q,after)
        if into is not None:
            loans &= self.f.at(into)[3]
            for op in self.ops[q]:
                if (op["k"]=="CallResult" and str(op.get("place",{}).get("local"))==p[0]
                        and not op["place"]["projection"]):
                    for path,bit in self.f.places.items():
                        if path[0]==p[0]:
                            init|=bit
                            gone&=~bit
        root=p[:1]
        if dead & 1<<int(root[0]):
            # MaybeStorageDead includes a bypass edge when a temporary
            # is created on only one branch. A live incoming value and
            # a dead incoming slot together mean maybe-uninitialized.
            return "uninit" if init & self.f.places.get(root,0) else "dead"
        exact = next((p[:i] for i in range(len(p),0,-1) if p[:i] in self.f.places),None)
        if not exact:
            return "missing"
        mask = self.f.places[exact]
        if not init & mask or gone & mask:
            return "uninit"
        shared=False
        for k in keys(loans):
            site,kind,source,_ = self.f.loans[k]
            if kind=="fake" or source[:len(p)]!=p and p[:len(source)]!=source:
                continue
            # A strict field of a referent has its own restriction.
            # #1073 keeps the *reference slot* in its ordinary style,
            # even though borrowing the entire referent is forbidden.
            if (len(p)==1 and self.f.shape.get(p) in ("ref","mut") and
                    len(source)>2 and source[1]=="*" and (source[2]!="*" or k in fields)):
                continue
            if kind in ("unique","exclusive") or kind=="reserved" and self.active(k,q,after):
                return "revoked"
            shared = True
        if shared or self.f.shape.get(p)=="ref":
            return "partial"
        if any(gone & mask for _,mask in self.prefixes[p]):
            if self.f.shape.get(p)=="enum":
                # One field taken from a multi-field variant leaves
                # a partial owner. No whole-read permission follows.
                for key,(variant,fields) in self.f.variants.items():
                    if key[:-1]!=p or len(fields)<2:
                        continue
                    parts=[self.f.places.get(key+(str(i),),0) for i in range(len(fields))]
                    if any(gone&bit and not init&bit for bit in parts) and any(not gone&bit for bit in parts):
                        return "part"
                return "uninit"
            return "part"
        return "full"


def column(m):
    return m.id.partition("@L")[0]


def anonymous(d,exported):
    spans=defaultdict(list)
    for k in d.marks+[m for m,e in d.strokes]:
        if k.line and k.column.startswith("(temporary"):
            spans[column(k)].append(k)
    if not spans:
        return {}
    # Source-to-drop extent, not type spelling or ordinal. Identify
    # the unnamed slot produced at this row with this destruction site.
    events=defaultdict(list)
    for owner,r in d.bodies.items():
        for op in r["events"]:
            loc_id=op.get("place",{}).get("local")
            if loc_id and op["k"] in ("Assignment","CallResult","DropSite","Borrow","ScopeEnd"):
                site=r["sites"][loc(tuple(op["at"]))]
                events[owner,loc_id].append((op["k"],site["line"],bisect_right(d.offs,site["callsite"][1])))
    resolved={}
    for name,group in spans.items():
        start=min(k.line for k in group)
        end=max(k.end for k in group)
        drops={k.line for k in group if k.role=="dot" and "temporary_drop" in k.id}
        it=[key for key in d.bindings["iter"] if key.line==start and
            any(a==key.start and z==key.stop and l==start and h==end and leg[-1]=="for"
                for a,z,l,h,*leg in exported[key.body].legs.values())]
        if len(it)==1:
            resolved[name]=it[0]
            continue
        eligible=[]
        for (owner,local),ops in events.items():
            v=d.bodies[owner]["vars"][local]
            if v["user"] or v["arg"]:
                continue
            if not any(kind in ("Assignment","CallResult") and l<=start<=h
                       for kind,l,h in ops) and v["source"]["line"]!=start:
                continue
            sites={l for kind,l,h in ops if kind=="DropSite"}
            if (drops and not drops.issubset(sites)) or not (end in sites or
                     any(l<=end<=h and kind in ("DropSite","ScopeEnd") for kind,l,h in ops)):
                continue
            eligible.append(d.binding_type(owner,local,name,*v["source"]["callsite"],v["source"]["line"]))
        if len(eligible)==1:
            resolved[name]=eligible[0]
    return resolved


def actual_binding(d,m,exported):
    if m.binding:
        return m.binding
    # Synthetic column labels are numbered by the drawing. Resolve
    # them by source and MIR role, never by that display counter.
    ns=re.sub(r"₀|[₁-₉]","",m.column.split(".")[0].lstrip("*"))
    candidates=[]
    if ns.startswith("(temporary") and column(m) in d.anonymous:
        return d.anonymous[column(m)]
    if ns.startswith("(temporary"):
        for key in d.bindings["iter"]:
            if (key.line==m.line and any(a==key.start and z==key.stop and l==m.line and h==m.end
                      and leg[-1]=="for" for a,z,l,h,*leg in exported[key.body].legs.values())):
                candidates.append(key)
    elif slot:=re.fullmatch(r"\(parameter (\d+)\)",ns):
        i=int(slot[1])
        for body,r in d.bodies.items():
            if i>=len(r["vars"]):
                continue
            v=r["vars"][i]
            if v["arg"] and not v.get("names") and v["source"]["line"]<=m.line and any(
                    owner==body and m.end<=hi for _,_,lo,hi,owner in d.hir["body"]):
                if any(owner==body and lo<=m.end<=hi for _,_,lo,hi,owner in d.hir["body"]):
                    candidates.append(d.binding_type(body,i,ns,*v["source"]["callsite"],v["source"]["line"]))
    else:
        for x in d.bindings[ns]:
            if x.line>m.line or not any(own==x.body and lo<=m.end<=hi for _,_,lo,hi,own in d.hir["body"]):
                continue
            # Same-name variables in distinct loops or match arms
            # can share a column. Require their precise HIR scope.
            scopes=[leg for leg in exported[x.body].legs.values() if leg[-1] in
                    ("if","while","match","for") and leg[8]<=x.start<x.stop<=leg[9]]
            if scopes and not any(s[10]<=m.line and m.end<=s[3] for s in scopes):
                continue
            if not d.bodies[x.body]["vars"][x.local].get("guard_ref"):
                candidates.append(x)
    if len(candidates)==1:
        return candidates[0]
    return None


def inspect(d, work):
    from rv3_stroke_joins import inspect as inside_row
    from rv3_reference_fields import holder_state, returned_state
    exported = rv3_cuts.load(work,d.source,d.bodies)
    for owner, facts in exported.items():
        d.legs.update({(owner,tag):leg for tag,leg in facts.legs.items()})
    d.anonymous=anonymous(d,exported)
    bodies={}
    # Distinguish a dot within one row from a gap between two rows.
    # Reconstruct the two different cuts before grouping rail copies.
    sides=inside_row(d,exported,bodies,Cuts)
    from rv3_route_screen import inspect as check_routes
    routes=check_routes(d,exported,bodies,Cuts)
    from rv3_loan_connectors import inspect as check_connectors
    from rv3_match_lifetime import inspect as check_match_arm
    from rv3_inactive import inspect as check_inactive
    def resolve(m):
        return m if m.binding else replace(m,binding=actual_binding(d,m,exported))
    import rv3_holder_paint
    conflicts=rv3_holder_paint.checks(d,exported,bodies,Cuts,resolve)
    incoming=check_connectors(d,exported,bodies,Cuts,resolve)
    seen=set()
    associated={}
    notes = defaultdict(list)
    # A short bevel between two rails has no lane attribute. It
    # belongs to its matching endpoints, never to a third path.
    joints=defaultdict(set)
    for m,e in d.strokes:
        if m.lane and "/side" in m.id:
            for n in (1,2):
                joints[(m.column,m.line,m.end,e.get("x"+str(n)),e.get("y"+str(n)))].add(m.lane)
    for m,e in d.strokes:
        if "/bevel" in m.id and not m.lane:
            ends=[joints[m.column,m.line,m.end,e.get("x"+str(n)),e.get("y"+str(n))] for n in (1,2)]
            if len(ends[0]&ends[1])==1:
                m=replace(m,lane=next(iter(ends[0]&ends[1])))
            else:
                d.flag(m,"detached bevel",list(map(sorted,ends)))
        if not m.binding and (binding:=actual_binding(d,m,exported)):
            m=replace(m,binding=binding)
        label=e.get("data-rv-state")
        state=NAMES.get(label)
        # An accurate brush can still leave the restriction unexplained.
        # Check the central target even without a browser hit. Decorative
        # sides inherit its words. Gray guides describe another path.
        if (label and not label.endswith("_gray") and not e.get("data-rv-part")
                and (label.startswith("revoked") or label.endswith("_uninit"))):
            d.stats["restriction word pairs"]+=1
            if len(m.words)!=2 or not all(text.strip() for text in m.words):
                d.flag(m,"silent restriction",[label,list(m.words)])
        if state=="gray" or any(text.startswith("This path skips ") for text in m.words):
            check_inactive(d,m,e)
        d.stats["shapes "+str(state)]+=1
        window = None
        if stop := closure_window(d, m):
            window = tuple(d.baselines.get(i,0)-5 for i in (m.line,stop,m.end))
            if d.baselines.get(stop) is None or not all(y>0 for y in window):
                d.flag(m,"binding row",[stop,window])
            if any(m.words) and not closure_caption(d, m, stop):
                d.flag(m,"binding interval",list(m.words))
        good_ink=painted(e,state,window)
        if id(e) in conflicts:
            good_ink=state=="full" and window is None and rv3_holder_paint.ink(d,m,e,conflicts[id(e)])
            d.stats["checked conflict boundary"]+=1
        if not good_ink or not re.search(":"+str(label)+r"(?:[#/]|$)",m.id):
            d.flag(m,"paint",[label,e.get("class"),e.get("style")])
        stem = re.sub(r"/(?:line|side[12]|bevel[12])$","",m.id)
        group = (m.column,m.line,m.end,m.lane)
        if associated.setdefault(stem,(label,group)) != (label,group):
            d.flag(m,"paint members",[label,associated[stem]])
        # A main stroke and an unlabelled branch piece can share both
        # endpoints but refer to a merge and one predecessor respectively.
        # Comparing just the first would hide a repaint of the other.
        key = (*group,m.binding,m.role,state,sides.get(id(e),(None,))[0])
        # Reuse a state comparison for an identical interval only.
        # Each different tooltip on a side or bevel needs its own
        # interpretation, even when both have the very same paint.
        if m.role=="branch_line" and m.binding and m.binding.body in exported and any(m.words):
            owner=m.binding.body
            if owner not in bodies:
                bodies[owner]=Cuts(d,owner,exported[owner])
            axis=bodies[owner]
            if subject:=axis.identity(m):
                check_match_arm(axis,m,subject)
        if m.words in notes[key]:
            continue
        notes[key].append(m.words)
        if key in seen:
            if m.binding and m.binding.body in bodies:
                reader=bodies[m.binding.body]
                p=reader.identity(m)
                if p:
                    _,points=sides.get(id(e)) or reader.points(m)
                    if any(reader.f.shape.get(q)=="enum" for q in (p,p+("*",))):
                        reader.variant_moves(m,p,points)
                    rv3_component_moves.inspect(reader,m,p,points)
            continue
        seen.add(key)
        d.stats["interval "+str(state)]+=1
        b=m.binding
        if not b:
            d.flag(m,"no definition",m.column)
            continue
        if b.body not in bodies:
            bodies[b.body]=Cuts(d,b.body,exported[b.body])
        reader=bodies[b.body]
        p=reader.identity(m)
        if not p:
            d.flag(m,"no projection",m.column)
            continue
        leg=d.leg(m)
        if m.lane and not leg and not reader.return_drop(m):
            d.flag(m,"no arm",m.lane)
            continue
        if state=="gray":
            if leg and (m.line>=leg[3] or m.end<=leg[2]):
                d.stats["gray outside arm"]+=1
            elif routes.get(m.id,(None,))[0] in ("after continue","after break","for exit"):
                d.stats["checked skip after exit"]+=1
            else:
                d.flag(m,"gray overlaps",[leg])
            continue
        # A preparatory line tracks a source name before the end of
        # its let. Check both the HIR extent and the unfilled MIR slot
        # at declaration. A break can produce a result inside the
        # initializer. Check that store on the selected arm separately.
        # Its initialized destination is still inaccessible by name.
        decl=d.decls.get(b)
        preparing=e.get("data-rv-prep")=="true"
        inside=decl and decl[2]<=m.line<decl[3] and m.end<=decl[3]
        pending=inside and m.line<m.end and receiving_let(d,b,decl)
        within=(inside and (pending or
                not any(a>=decl[0] and z<=decl[1] for a,z,_,_ in reader.inners)))
        if within:
            assigned=defaultdict(list)
            empty=[]
            pattern=reader.r["vars"][b.local].get("pattern") or {}
            tokens={(b.start,b.stop),tuple(pattern.get("callsite",()))}
            for q,(a,z,lo,hi) in reader.site.items():
                if (a,z) in tokens and reader.predict(p,q,False) in ("uninit","dead"):
                    empty.append(q)
                if not (decl[0]<=a<z<=decl[1] and hi<=m.line):
                    continue
                if leg and not (leg[0]<=a<z<=leg[1] or leg[8]<=a<z<=leg[9]):
                    continue
                if any(o["k"] in ("Assignment","CallResult") and o.get("place",{}).get("local")==b.local
                       and not o["place"]["projection"] for o in reader.ops[q]):
                    assigned[hi].extend((q,True,t) for t in reader.edges[q])
            if preparing:
                if not empty or state!="uninit" or m.role!="line":
                    d.flag(m,"pending",[state,decl,empty])
                else:
                    d.stats["checked preparatory uninit"]+=1
                continue
            if assigned and any(t.binding==b and t.role=="dot" and t.line in assigned and
                                (not leg or d.leg(t)==leg) for t in d.marks):
                pts=assigned[max(assigned)]
                choices={reader.predict(p,*pt) for pt in pts}
                if pending:
                    if not empty or state!="uninit" or choices not in ({"full"},{"partial"}):
                        d.flag(m,"cut staged",[state,sorted(choices),p,pts,leg,decl,empty])
                    else:
                        d.stats["checked unbound receipt "+next(iter(choices))]+=1
                elif choices!={state}:
                    d.flag(m,"cut staged",[state,sorted(choices),p,pts,leg])
                else:
                    d.stats["checked staged "+state]+=1
                continue
            if pending and leg and empty:
                if state!="uninit":
                    d.flag(m,"pending arm",[state,decl,empty,leg])
                else:
                    d.stats["checked pending arm"]+=1
                continue
            if not leg:
                if state!="uninit" or not empty:
                    d.flag(m,"pending",[state,decl,empty])
                else:
                    d.stats["checked staged uninit"]+=1
                continue
        kind,points=sides.get(id(e)) or reader.points(m)
        import rv3_source_cuts
        chosen=rv3_source_cuts.select(reader,m,p,kind,points,incoming)
        if chosen:
            rule,points=chosen
            d.stats["resolved "+rule]+=1
        if any(reader.f.shape.get(q)=="enum" for q in (p,p+("*",))):
            reader.variant_moves(m,p,points)
        rv3_component_moves.inspect(reader,m,p,points)
        returned_state(reader,m,p,e,state)
        # #1073 also applies through a chain of Box dereferences.
        # Distinguish slot and referent only for independently verified
        # field loans at these same points and both restrictions.
        fields=holder_state(reader,m,p,state,points,e)
        preds=reader.predictions(m,p,points,fields=fields or ())
        if preds=={"part"}:
            import rv3_partial_paint
            result=rv3_partial_paint.check(reader,m,p,points,state)
            if result:
                preds={result}
        preds={"full" if t=="part" else t for t in preds}
        if (chosen and chosen[0]=='before release' and state=="full" and preds=={"partial"}
                and incoming[m.id][0]=="partial"):
            # Both sides of the hollow ribbon, the captions and the
            # loan were checked in rv3_loan_connectors.visible/report.
            # A never-mutable owner has the same ink while lent.
            d.stats["checked hollow loan input"]+=1
            continue
        if kind in ("entry","start") and not points and routes.get(m.id,(None,))[0]=="continue approach":
            d.stats["checked approach to continue"]+=1
        elif preds!={state}:
            d.flag(m,"cut "+kind,[state,sorted(preds),p,points[:7],leg])
        else:
            d.stats["checked "+kind+" "+state]+=1
