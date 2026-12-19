"""Which occupant is destroyed at a write on a folded mark?

Observe only final pointer text. Rebuild the sequence of old slots,
normal edges, and assignments from the independent rustc dump.
"""
from bisect import bisect_right
from rv3_contact import access_name, lane
from rv3_observe import Body, only, pointer_targets
from rv3_paths import written_row
from rv3_replacements import plain_drop
from rv3_destruction import ord_name
from rv3_inventory import loc
from rv3_words import clauses, replacement_issues, timing
import re

def same_place(b,i):
    """The continuation must immediately store into the very same slot."""
    e=b.events[i]
    if e["k"]!="DropSite" or not e.get("replace") or not e.get("normal"):
        return
    at=e["normal"]
    block=b.blocks[e["at"][0]]
    if (block["end"]!=e["at"] or at[1]!=0 or b.blocks[at[0]]["cleanup"]
            or at not in block["targets"] or b.pred[tuple(at)]!={tuple(e["at"])}):
        return
    return only(b.peers(at,"Assignment",e["place"]))


def attached(b,i,m):
    if not m.binding or m.binding.body!=b.body or not m.hit:
        return
    e=b.events[i]
    if m.end!=m.line or m.binding.local!=e["place"]["local"] or not lane(b,i,m):
        return
    at=b.site(i)
    lo,hi=at["callsite"]
    # Drop and store can both name only the LHS. Resolve exactly
    # that operand of an HIR assignment before using the closing
    # row of its RHS, in the body that contains the store.
    if not (m.line==written_row(b,i) or (lo<hi and m.line==bisect_right(b.d.offs,hi-1)) or
            any(k=="assign" and owner==b.owner and (x,y)==(lo,hi)
                and a<=x<y<=u<v==z and end==right==m.line
                and bisect_right(b.d.offs,z-1)==m.line
                for a,z,_,end,owner,_,x,y,_,_,u,v,_,right,k in b.d.hir["operation"])):
        return
    return access_name(b,i,m)


def path(b,first,last):
    """Walk a unique run in reverse from the final drop to the
    first write. An alternative origin or exit ends the run."""
    return straight(b,tuple(b.events[first]["at"]),last)


def straight(b,start,last):
    current=tuple(b.events[last]["at"])
    seen=set()
    while current not in seen:
        if current==start:
            return True
        seen.add(current)
        k,j=current
        if j:
            current=(k,j-1)
            continue
        prev=only(b.pred[current])
        if prev is None:
            return False
        block=b.blocks[prev[0]]
        if (tuple(block["end"])!=prev or block["cleanup"] or
                [tuple(q) for q in block["targets"] if not b.blocks[q[0]]["cleanup"]]!=[current]):
            return False
        current=prev
    return False


def cursor_drop(b,n,m,k,to,disc):
    """A while-let exit can head the *next* statement. Require
    the actual switch pattern and an unbroken normal path to the
    destructor of the tested place, then that exact place's store."""
    e=b.events[n]
    j=same_place(b,n)
    if (j is None or b.events[disc].get("input")!=e["place"] or
            not straight(b,(to,0),n) or b.site(n)["macros"] or b.site(j)["macros"]):
        return False
    if m.role!="dot" or not attached(b,n,m) or attached(b,j,m)!=attached(b,n,m):
        return False
    pat=b.sites[loc(b.blocks[k]["end"])]["span"]
    lo,hi=b.site(n)["span"]
    return (any([a,z]==pat and end<=lo for a,z,_,_,_,end,_,_ in b.d.hir["while_pattern"])
            and any(kind=="assign" and who==b.owner and (x,y)==(lo,hi) and line==m.line
                    for _,_,line,_,who,_,x,y,_,_,_,_,_,_,kind in b.d.hir["operation"]))


def series(b,m):
    if m.role!="dot" or not m.binding:
        return
    slots=[]
    for i in b.kind["DropSite"]:
        e=b.events[i]
        if not e["replace"] or e["place"]["local"]!=m.binding.local or not (label:=attached(b,i,m)):
            continue
        j=same_place(b,i)
        if (j is None or attached(b,j,m)!=label or e["place"]!=b.events[j]["place"] or
                b.site(j)["macros"] or b.site(i)["macros"]):
            return
        slots.append((i,j,label))
    if (len(slots)<2 or len({label for _,_,label in slots})!=1 or
            not all(b.events[i]["place"]==b.events[slots[0][0]]["place"] for i,_,_ in slots)):
        return
    rank=lambda t:sum(path(b,w,t[0]) for i,w,_ in slots if i!=t[0])
    result=sorted(slots,key=rank)
    if all(rank(q)==i for i,q in enumerate(result)) and all(
            path(b,j,k) and not path(b,u,i)
            for pos,(i,j,_) in enumerate(result) for k,u,_ in result[pos+1:]):
        return result


def step(b,n,m,head):
    token=timing.fullmatch(head)
    visits=series(b,m)
    if not token or not visits:
        return False
    pos=only(i for i in range(len(visits)) if ord_name(i)==token[2])
    if pos is None:
        return False
    i,j,_=visits[pos]
    if token[1]=="Before":
        return n==i
    if n==j:
        return True
    # A second sentence may give the supplier of the new value.
    # Require a unique move via the RHS temporary into this exact write.
    from rv3_transfers import using, noncopy
    from rv3_arguments import sole
    from rv3_observe import READS
    use=using(b,j)
    start=b.definition(use) if use is not None and noncopy(b.events[use]) else None
    return (start is not None and sole(b,start,READS)==use and using(b,start)==n
            and noncopy(b.events[n]) and path(b,start,i))


def sequence(b,m,words):
    """Recompute drop presence; neither the writing order nor a
    destructor follows from counting sentences in the hover."""
    slots=series(b,m)
    if not slots:
        return False
    expected=[]
    for pos,(i,j,label) in enumerate(slots):
        e=b.events[i]
        if plain_drop(b,i) is not None:
            expected.append(("Before",ord_name(pos),label))
        elif (e["drop_live"] or list(b.peers(e["at"],"RuntimeDrop"))
              or not e["tracked"] or e["place"] not in e["absent"]):
            return False
        expected.append(("After",ord_name(pos),label))
        if e["place"] in e["absent"]:
            expected.append(("Empty",ord_name(pos),label))
    seen=[]
    label=slots[0][2]
    name=re.escape(label)
    for text in clauses(words):
        tag=timing.match(text)
        if not tag:
            if re.fullmatch(r"(?:This write runs no destructor for |No destructor for )"+name+r"\.",text):
                if not seen or seen[-1][0]!="After":
                    return False
                seen.append(("Empty",seen[-1][1],label))
            continue
        content=text[tag.end():]
        if tag[1]=="Before":
            if not re.fullmatch(r"(?:Rust drops the old value in "+name+r"|old value in "+name+r" dropped)\.",content):
                return False
        elif not re.match(name+r" (?:holds|owns|gets|receives) ",content):
            return False
        seen.append((tag[1],tag[2],label))
    return seen==expected


def inspect(d):
    tasks=[]
    for t,m in enumerate(d.marks):
        for style,words in enumerate(m.words):
            if "reassignment, " in words or "reassignment, " in m.words[1-style]:
                tasks.append((t,style,"reassignment order",None))
            for why,place in replacement_issues(words):
                if why=="conflicting destructor":
                    d.flag(m,why,place,style)
                else:
                    tasks.append((t,style,why,place))
    if not tasks:
        return
    targets={t.target:t for t in pointer_targets(d)}
    bodies={}
    for n,style,why,place in tasks:
        m=targets[n].m if n in targets else d.marks[n]
        if not m.binding or m.binding.body not in d.bodies:
            if place is None:d.flag(m,why,"unbound",style)
            continue
        key=m.binding.body
        if key not in bodies:
            bodies[key]=Body(d,d.bodies[key],list(targets.values()))
        b=bodies[key]
        if place is None:
            if not sequence(b,m,m.words[style]):
                d.flag(m,why,"no matching sequence of MIR writes",style)
            else:
                d.stats["ordered reassignments"]+=1
        else:
            # A scope drop immediately after a store on one line can
            # be genuine. Look specifically for a replacement site.
            for i in b.kind["DropSite"]:
                j=same_place(b,i)
                if j is None:
                    continue
                # The assignment also exports the ordered field names.
                # A nested field need not have separate parent columns.
                label=attached(b,i,m)
                if not label and b.site(i)==b.site(j):
                    label=attached(b,j,m)
                if label==place:
                    d.flag(m,why,[place,b.events[i]["at"]],style)
                    break
