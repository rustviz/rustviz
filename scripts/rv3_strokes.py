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

NAMES = {"full_privilege":"full", "partial_privilege":"partial", "revoked_privilege":"revoked",
         "full_privilege_uninit":"uninit", "full_privilege_gray":"gray", "partial_privilege_gray":"gray"}


def loc(p):
    return "bb%d[%s]" % p


def keys(bits):
    while bits:
        l = bits & -bits
        yield l.bit_length()-1
        bits ^= l


def painted(e, state):
    for item in e.iter():
        if not item.tag.endswith("}line") and item.tag != "line":
            continue
        style = dict((k.strip(),v.strip()) for k,v in
                     (s.split(":",1) for s in item.get("style","").split(";") if ":" in s))
        lent = "lent" in item.get("class","").split()
        if lent != (state=="revoked"):
            return False
        if not lent:
            if style.get("stroke-dasharray") != ("4 4" if state in ("uninit","gray") else "none"):
                return False
    return state is not None


class Cuts:
    def __init__(self, d, body, facts):
        self.d = d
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

    def arm(self, leg):
        if leg not in self.by_arm:
            a,z=leg[:2]
            mine={q for q,(u,v,_,_) in self.site.items() if a<=u<v<=z}
            head={q for q in mine if not self.incoming[q] or self.incoming[q]-mine}
            tail={q for q in mine if not self.edges[q] or self.edges[q]-mine}
            self.by_arm[leg]=mine,head,tail
        return self.by_arm[leg]

    def points(self,m):
        leg = self.d.leg(m)
        row=m.line
        member=None
        if leg:
            a,z,lo,hi=leg[:4]
            member,head,tail = self.arm(leg)
            if row >= hi:
                return "exit",[(q,True) for q in sorted(tail)]
            if row < lo:
                return "entry",[(q,False) for q in sorted(head)]
        visits=[]
        for q,t in self.gaps[row]:
            if member is None or q in member:
                visits.append((t,False))
        if visits:
            return "gap",visits
        tail = [q for q in self.end[row] if member is None or q in member]
        if tail:
            return "tail",[(q,True) for q in tail if not self.edges[q] or self.edges[q]-set(tail)]
        head = [t for t in self.start[m.end] if member is None or t in member]
        return "next",[(t,False) for t in head if not self.incoming[t] or self.incoming[t]-set(head)]

    def predict(self, p, q, after):
        init,gone,dead,loans = self.f.at(q,after)
        root=p[:1]
        if dead & 1<<int(root[0]):
            return "dead"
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
            if kind in ("unique","exclusive") or kind=="reserved" and self.activation.get(k)!=q:
                return "revoked"
            shared = True
        if shared or self.f.shape.get(p)=="ref":
            return "partial"
        if any(gone & mask for _,mask in self.prefixes[p]):
            return "uninit" if self.f.shape.get(p)=="enum" else "part"
        return "full"


def inspect(d, work):
    exported = rv3_cuts.load(work,d.source,d.bodies)
    for owner, facts in exported.items():
        d.legs.update({(owner,tag):leg for tag,leg in facts.legs.items()})
    bodies={}
    seen=set()
    associated={}
    for m,e in d.strokes:
        label=e.get("data-rv-state")
        state=NAMES.get(label)
        d.stats["shapes "+str(state)]+=1
        if not painted(e,state) or not re.search(":"+str(label)+r"(?:[#/]|$)",m.id):
            d.flag(m,"paint",[label,e.get("class"),e.get("style")])
        stem = re.sub(r"/(?:line|side[12]|bevel[12])$","",m.id)
        group = (m.column,m.line,m.end,m.lane)
        if associated.setdefault(stem,(label,group)) != (label,group):
            d.flag(m,"paint members",[label,associated[stem]])
        key = (*group,m.binding,state)
        if key in seen:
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
        if m.lane and not leg:
            d.flag(m,"no arm",m.lane)
            continue
        if state=="gray":
            if leg and (m.line>=leg[3] or m.end<=leg[2]):
                d.stats["gray outside arm"]+=1
            else:
                d.flag(m,"gray overlaps",[leg])
            continue
        kind,points=reader.points(m)
        preds={reader.predict(p,*pt) for pt in points}
        preds={"full" if t=="part" else t for t in preds}
        if preds!={state}:
            d.flag(m,"cut "+kind,[state,sorted(preds),p,points[:7],leg])
        else:
            d.stats["checked "+kind+" "+state]+=1
