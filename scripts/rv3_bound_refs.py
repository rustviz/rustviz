"""Reconstruct the two Ref operations on a named recipient.

The borrow of x, the reborrow of *tmp and the transfer to r must be
distinguishable from another initializer on the same lane. Check the
end against NLL and the exact edge, including a possible storage kill.
No product records, proof labels or inferred renderer state are inputs.
"""
from collections import defaultdict
import re

from rv3_borrows import issued
from rv3_contact import column, field_at, on_site, qualifier, resolved_use
from rv3_inventory import loc, region_points
from rv3_observe import Body, only, pointer_targets, quote
from rv3_paths import outcomes
from rv3_receipts import binding_end


def lender(b,n):
    p=b.events[n]["place"]
    l=p["local"]
    actor=b.root(l)
    if not actor or not resolved_use(b,l,b.site(n)["span"],False):
        return
    fields=b.events[n].get("fields",[])
    path=()
    for step in p["projection"]:
        if step=="deref":
            actor="*"+actor
        elif isinstance(step,dict) and "field" in step and len(path)<len(fields):
            path+=step["field"],
            field=fields[len(path)-1]
            if not field:
                return
            actor=actor.lstrip("*")+"."+field
            bind=only({v for v in b.addressed.values() if v.body==b.body and v.local==l})
            if not bind or field_at(b.d.members[bind],path)!=field:
                return
        else:
            return
    if len(fields)==len(path):
        return actor


def boundary(b,start,borrow):
    """Find the first local end of this specific recorded child.
    Require the incoming records for both loans, not just an end on
    the same source line. Losing the region is different from losing
    the local that rustc used to track this reborrow."""
    a,c=b.events[start],b.events[borrow]
    first=a["loan"]
    second=c["loan"]
    if first is None or second is None or first==second:
        return
    bb,pos=c["at"]
    g=b.blocks[bb]
    ends=[i for i in b.kind["LoanEnd"] if b.events[i]["loan"] in (first,second)
          and b.events[i]["at"][0]==bb and pos<=b.events[i]["at"][1] and not b.events[i]["imaginary"]]
    k=only(i for i in ends if b.events[i]["loan"]==second)
    if k is None:
        return
    e=b.events[k]
    stop=e["at"][1]
    to=e["successor"]
    if (not g["real"] or g["cleanup"] or stop>=g["end"][1] or to!=[bb,stop+1]
            or e["place"]!=c["place"] or any(b.events[i]["at"][1]<stop for i in ends)):
        return
    indexed=b.raw["indexed"]
    child=set(region_points(indexed.get(str(c["region"]),"")))
    parent=set(region_points(indexed.get(str(a["region"]),"")))
    if (tuple(a["at"]) not in parent or
            any((bb,j) not in child or (bb,j) not in parent for j in range(pos,stop+1))):
        return
    if [to,second] in b.raw["region_exits"]:
        if tuple(to) not in child:
            return k,False
    elif (tuple(to) in child and tuple(to) in parent
          and all(i==k or b.events[i]["at"][1]>stop for i in ends)
          and [to,first] not in b.raw["region_exits"]
          and b.site(k).get("ends_slot")==c["place"]["local"]):
        return k,True


def pair(b,j):
    w=b.events[j]
    dest=w["place"]["local"]
    if w.get("op")!="Ref" or w["place"]["projection"] or not b.root(dest):
        return
    i=issued(b,j)
    if i is None:
        return
    q=b.events[i]
    via=q["place"]["local"]
    if (q["place"]["projection"]!=["deref"] or not b.scratch(via)
            or b.site(i)["macros"] or q["store"]!=w["place"]):
        return
    p=only(b.defs[via])
    if p is None:
        return
    n=issued(b,p)
    if n is None:
        return
    a=b.events[n]
    bb,pos=q["at"]
    if (a["at"]!=[bb,pos-1] or a["store"]!=dict(local=via,projection=[])
            or b.site(i)["span"]!=b.site(n)["span"] or a["region"]==q["region"]):
        return
    actor=lender(b,n)
    if not actor:
        return
    end=None
    if a["kind"]=="Shared":
        if (q["kind"]!="Shared" or q["loan"] is not None
                or any(x["at"]==q["at"] for x in b.raw["loans"])):
            return
        source="&"+actor
    else:
        end=boundary(b,n,i)
        if not end:
            return
        source="&mut "+actor
    return [n,p,i,j],source,end


def companion(b,m):
    """A reference column's child field can quote the receipt on
    its parent. Check that field against HIR on this exact binding."""
    key=m.binding
    label=column(b,key.local,m,field=True)
    if not label or not label.startswith(key.name+"."):
        return
    uses={(u[0],u[1]) for u in b.d.hir["use"] if u[4:7]==(b.owner,key.start,key.stop)}
    if any(f[4]==b.owner and f[6:8] in uses and label==key.name+"."+str(f[-1])
           for f in b.d.hir["field"]):
        return key.name


def wording(b,j,t,name,source,end):
    m=t.m
    if m.end!=m.line or not on_site(b,j,m):
        return
    last=binding_end(b,j,m.binding)
    kind="an immutable" if b.v[m.binding.local]["immutable_ref"] else "a mutable"
    head=name+" gets "+kind
    short=head+" reborrow of "+source
    if last and last>m.line:
        first=quote(short)+rf"(?: once the let ends on L{last}| at binding \(L{last}\))\."
        long=first
    else:
        long=quote(head+" reference by reborrowing "+source+".")
        first=quote(short+".")
    full,brief=[long],[first]
    if end:
        k,tracking=end
        if b.site(k)["line"]!=(last or m.line):
            return
        if tracking:
            full.extend(map(quote,["Rust stops tracking the reborrow separately.","The original borrow continues."]))
            brief.extend(map(quote,["Tracking of the reborrow ends.","The original borrow continues."]))
        else:
            full.append(quote("This reborrow ends here."))
            brief.append(quote("This reborrow ends here."))
    def condition(m,seq,i,width):
        if re.fullmatch(r"In the \w+ arm, ",seq[i][0]):
            # Some(None) and None can both yield the same reference.
            # Two discriminants of one scrutinee need the nested cue.
            seen=set()
            for ty,_,k,_,_ in outcomes(b,b.events[j]["at"][0]):
                if ty=="variant":
                    span=tuple(b.sites[loc(b.blocks[k]["end"])]["span"])
                    if span in seen:
                        return False
                    seen.add(span)
        return qualifier(b,j)(m,seq,i,width)
    return t.match(full,brief,context=condition)


def constant_return(b,checked):
    """A constant's tail can reborrow into _0 through a temporary.
    The lender's local goes dead between these two operations. This
    proves the transfer, without claiming that the loan outlasts x."""
    if not b.raw["kind"].startswith("Const "):
        return
    j=only(b.defs[0])
    i=None if j is None else issued(b,j)
    if i is None:
        return
    q=b.events[i]
    via=q["place"]["local"]
    if (q["store"]!=dict(local=0,projection=[]) or q["place"]["projection"]!=["deref"]
            or q["kind"]=="Shared" or not b.scratch(via)):
        return
    p=only(b.defs[via])
    n=None if p is None else issued(b,p)
    if n is None:
        return
    a=b.events[n]
    l=a["place"]["local"]
    bb,pos=a["at"]
    if (a["store"]!=dict(local=via,projection=[]) or a["place"]["projection"]!=["deref"]
            or a["kind"]!=q["kind"] or a["region"]==q["region"] or a["loan"]==q["loan"]
            or q["at"]!=[bb,pos+2] or b.sites[loc([bb,pos+1])].get("ends_slot")!=l
            or b.site(i)["span"]!=b.site(n)["span"] or b.site(i)["macros"]
            or not b.blocks[bb]["real"] or b.blocks[bb]["cleanup"]
            or b.v[l]["ty"]!=b.v[via]["ty"] or b.v[0]["ty"]!=b.v[via]["ty"]
            or not b.v[l]["ref"] or b.v[l]["immutable_ref"] or not lender(b,n)):
        return
    for t in b.overlays[0,l]:
        m=t.m
        if (m.role!="arrow" or m.endpoints[1] or m.symbols[1]!="caller" or m.end!=m.line
                or not on_site(b,n,m) or not on_site(b,i,m)):
            continue
        name=column(b,l,m,0)
        if not name:
            continue
        head=b.raw["name"]+" gets a mutable "
        full=quote(head+"reference by reborrowing &mut *"+name+".")
        brief=quote(head+"reborrow of &mut *"+name+".")
        hit=t.match(full,brief,context=qualifier(b,i))
        if hit:
            if checked is None:
                b.record([n,p,i,j],[hit],"reborrow from the local into the constant")
                return
            for style,(start,_) in enumerate(hit[1:]):
                checked[t.target,style,start].add((b.body,j))


def bindings(b,checked=None):
    constant_return(b,checked)
    for j in b.kind["Assignment"]:
        desc=pair(b,j)
        if not desc:
            continue
        index,source,end=desc
        l=b.events[j]["place"]["local"]
        for t in b.participants[l]:
            m=t.m
            if m.role!="dot":
                continue
            name=column(b,l,m)
            if not name:
                # A companion field can quote the whole binding. Check
                # its text too, but do not give it a separate credit.
                if checked is None:
                    continue
                name=companion(b,m)
                if not name:
                    continue
            cite=wording(b,j,t,name,source,end)
            if not cite:
                continue
            if checked is not None:
                for style,(i,size) in enumerate(cite[1:]):
                    for q in range(i,i+size):
                        checked[t.target,style,q].add((b.body,j))
            else:
                b.record(index+([end[0]] if end else []),[cite],"reference received by reborrowing")
                break


def inspect(d):
    cues=(" reference by reborrowing &"," reborrow of &","Rust stops tracking the reborrow separately.",
          "Tracking of the reborrow ends.","The original borrow continues.","This reborrow ends here.")
    if not any(any(c in w for c in cues) for m in d.marks for w in m.words):
        return
    targets=list(pointer_targets(d))
    candidates=[]
    for t in targets:
        for style,words in enumerate(t.words):
            for i,(_,s) in enumerate(words):
                if (s in cues[2:] or re.search(r" gets (?:a mutable|an immutable) (?:reference by reborrowing|reborrow of) &",s)):
                    candidates.append((t,style,i))
    if not candidates:
        return
    checked=defaultdict(set)
    for raw in d.bodies.values():
        bindings(Body(d,raw,targets),checked)
    for t,style,i in candidates:
        evidence=checked[t.target,style,i]
        if len(evidence)!=1:
            d.flag(t.m,"bound reborrow",[t.words[style][i],sorted(evidence)],style)
        else:
            d.stats["verified bound reborrow clauses"]+=1
