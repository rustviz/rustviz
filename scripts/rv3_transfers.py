"""Movements between named places, pattern components and loop items."""
import re

from rv3_observe import only, quote, READS
from rv3_contact import access_name, anchors, column, qualifier, lane, ref_kind
from rv3_paths import outcomes, lowered, written_row
from rv3_receipts import binding_end


def using(b,i):
    e = b.events[i]
    if e.get("op") != "Use" or e.get("constant"):
        return
    n = only(b.peers(e["at"],READS))
    if n is not None and b.events[n].get("ordinal")==0 and b.events[n]["op"]=="Use":
        return n


def noncopy(e):
    return e["k"]=="Move" and e["move_out"] and not e["copy_type"]


def payload(b,n):
    """Check a downcast against the selected variant of this exact place."""
    e = b.events[n]
    p = e["place"]
    steps = p["projection"]
    for pos,step in enumerate(steps):
        if not isinstance(step,dict) or "downcast" not in step or pos+1>=len(steps):
            continue
        field = steps[pos+1]
        if not isinstance(field,dict) or "field" not in field:
            continue
        for case in outcomes(b,e["at"][0]):
            kind,title,k,to,j = case
            if kind!="variant" or b.events[j]["input"]!=dict(local=p["local"],projection=steps[:pos]):
                continue
            for v in b.events[j]["variants"]:
                if (v["index"]==step["downcast"] and v["name"]==title
                        and 0<=field["field"]<v["arity"]):
                    return case,pos,v,field["field"],steps[pos+2:]


def operand(b,n,m,endpoint):
    label = access_name(b,n,m,endpoint)
    if label:
        return label
    e = b.events[n]
    l = e["place"]["local"]
    base = column(b,l,m,endpoint)
    path = e["place"]["projection"]
    if base and len(path)==1 and isinstance(path[0],dict) and "constant_index" in path[0]:
        # Slice patterns have a minimum length, which is not the
        # actual length. Only a fixed array gives us an absolute
        # coordinate for both prefix and suffix projections.
        arr = re.fullmatch(r"\[.+; (\d+)\]",b.v[l]["ty"])
        index = path[0]["constant_index"]
        if arr:
            size = int(arr[1])
            idx = size-index["offset"] if index["from_end"] else index["offset"]
            if 0<=idx<size and index["min_length"]<=size:
                return base+"[%d]"%idx
        return
    item = payload(b,n)
    if not base or not item:
        return
    case,pos,v,field,extra = item
    if pos or extra or v["arity"]!=1:
        return
    if b.v[l]["ty"]=="std::option::Option<std::string::String>" and v["name"]=="Some":
        return "the String in "+base
    return "the "+v["name"]+" part of "+base


def read_phrase(b,n,src):
    e = b.events[n]
    if e["k"]=="Copy" and e["copy_type"]:
        if e["type"].startswith("&"):
            return "a copy of the immutable reference in "+src
        return "a copy of "+src
    if noncopy(e):
        obj = {"std::string::String":"a String"}.get(e["type"],"a value")
        return obj+" moved from "+src


def arrow_phrase(b,n,src,goal):
    e = b.events[n]
    action = "[Mm]ove" if noncopy(e) else "[Cc]opy"
    tail = " from "+quote(src+" to "+goal+".")
    full = tail
    if action=="[Cc]opy" and e["type"].startswith("&"):
        full = " from the immutable reference in "+quote(src+" to "+goal+".")
    return action+full, action+tail


def source_row(b,n,dest):
    bound = binding_end(b,n,dest)
    for x,y,lo,hi,owner,_,a,z,_,end,left,right,*_ in b.d.hir["failure"]:
        if (owner==b.body and a<=left<=dest.start<dest.stop<=right<=x and
                end==bound and left<=b.site(n)["callsite"][0]<right):
            return end
    return written_row(b,n)


def consequence(b,n,src,goal,line):
    """Do not let just a transfer arrow vouch for a moved-out state."""
    e = b.events[n]
    l = e["place"]["local"]
    ty = b.v[l]["ty"].partition("<")[0].split("::")[-1]
    for t,name in anchors(b,l):
        if t.m.line!=line or not lane(b,n,t.m,anchor=False):
            continue
        context = qualifier(b,n)
        if src==name:
            stem = "String" if ty=="String" else "This "+ty+" value"
            stem += " isn’t Copy, so "+name
            hit = t.match([quote(stem+"’s value moves to "+goal+"."),quote("You can’t use "+name+" after this.")],
                          [quote(stem+" moves to "+goal+"."),r"Unusable\."],context=context)
            if hit and e["type"].partition("<")[0].split("::")[-1]==ty:
                return hit
            term = "resource" if e["repr"]["glue"] else "value"
            for tail in (""," to "+goal):
                hit = t.match([quote(name+"’s "+term+" has moved"+tail+"."),quote("You can’t use "+name+".")],
                              [quote(name+" moved"+tail+"."),r"Unusable\."],context=context)
                if hit:
                    return hit
            if not e["place"]["projection"] and t.m.binding and noncopy(e):
                from rv3_borrows import mut_required
                mutable = mut_required(b,t.m,e["place"])
                if goal and " of a temporary " in goal:
                    suffix = " until reassigned" if mutable else ""
                    hit = t.match([quote(name+" moves to "+goal+"."),
                                   quote("You can’t use "+name+suffix+".")],
                                  [quote(name+" moved to "+goal+"."),
                                   quote("Unusable"+suffix+".")],context=context)
                    if hit:
                        return hit
                if mutable:
                    hit = t.match([quote(name+"’s "+term+" has moved."),
                                   quote("You can’t use "+name+" until you assign it a new value.")],
                                  [quote(name+" moved."),quote("Unusable until reassigned.")],context=context)
                    if hit:
                        return hit
        elif e["place"]["projection"]:
            phrase = quote(" can’t use "+name+" as a whole.")
            hit = t.match("[Mm]oving "+quote(src+" out means you")+phrase,
                          [quote(src+" moved out."),"You"+phrase], context=context)
            if hit:
                return hit
            if b.v[l].get("product_fields") and len(e["place"]["projection"])==1:
                # Coverage of each particular transfer comes from the
                # arrow. These words also rule out any still-usable part.
                hit = t.match([r"All fields moved\.",quote("Neither "+name+" nor any of its fields can be used as a value.")],
                              [quote("All fields moved out of "+name+"."),r"No value left to read\."],context=context)
                if hit:
                    return hit


def direct(b,i,n):
    l = b.events[i]["place"]["local"]
    e = b.events[n]
    orig = e["place"]["local"]
    for t in b.overlays[1,l]:
        if t.m.role!="arrow" or not lane(b,n,t.m):
            continue
        dst = column(b,l,t.m,1)
        src = operand(b,n,t.m,0)
        if not src or not dst:
            continue
        end = b.binding(t.m,t.m.endpoints[1])
        line = source_row(b,n,end)
        desc = read_phrase(b,n,src)
        if not desc or t.m.line!=line:
            continue
        action = t.match(*arrow_phrase(b,n,src,dst),context=qualifier(b,n))
        if not action:
            continue
        # Is this source/destination pair unique at this position?
        if any(q!=i and b.events[q]["place"]==b.events[i]["place"] and
               source_row(b,q,end)==line and lane(b,q,t.m) and
               (a:=using(b,q)) is not None and b.events[a]["place"]==e["place"]
               for q in b.defs[l]):
            continue
        for dot,name in anchors(b,l):
            if (name!=dst or dot.m.line!=line or not lane(b,i,dot.m)
                    or dot.m.binding!=end):
                continue
            received = dot.match(quote(name+" now holds "+desc+"."),quote(name+" gets "+desc+"."),
                                 context=qualifier(b,i))
            if received:
                b.record([i],[received],"new contents from transfer",
                         rows={line:"end of let-else pattern"})
                break
        if e["k"]=="Copy":
            b.record([n],[action],"copy between named places",
                         rows={line:"end of let-else pattern"})
        elif noncopy(e):
            effect = consequence(b,n,src,dst,line)
            if effect:
                b.record([n],[action,effect],"transfer and source no longer usable",
                         rows={line:"end of let-else pattern"})
        return


def iteration(b,i,n):
    item = payload(b,n)
    if not item:
        return
    case,pos,v,field,extra = item
    e = b.events[n]
    l = e["place"]["local"]
    origin = only(b.defs[l])
    if (origin is None or pos or v["name"]!="Some" or v["arity"]!=1
            or not lowered(b,case,"ForLoop") or not b.scratch(l)
            or b.blocks[b.events[origin]["at"][0]].get("lang")!="IteratorNext"
            or not b.reaches(origin,n)):
        return
    dest = b.events[i]["place"]["local"]
    copy = e["k"]=="Copy" and e["copy_type"]
    if not copy and not noncopy(e):
        return
    for t,name in anchors(b,dest):
        if t.m.line!=written_row(b,i) or not lane(b,i,t.m):
            continue
        if not extra:
            kind = ref_kind(b.v[dest])
            if kind:
                phrase = "the "+kind+" reference "+("copied" if copy else "moved")
            else:
                phrase = "a copy" if copy else "the value moved"
            suffix = phrase+" from the iterator’s next item."
            full,brief = name+" now holds "+suffix,name+" gets "+suffix
        elif copy and b.v[l]["ty"].startswith("std::option::Option<("):
            if extra==[dict(field=0)]:
                obj = "the pair’s first field"
            elif extra==[dict(field=1),"deref"]:
                obj = "the value the pair’s second field points to"
            else:
                continue
            full,brief = name+" gets a copy of "+obj+".","copy "+obj+" into "+name+"."
        else:
            continue
        receipt = t.match(quote(full),quote(brief),context=qualifier(b,i,distinguish=True))
        if receipt:
            b.record([i,n],[receipt],"loop pattern obtains the selected iterator item")
            return


def transfers(b):
    for i in b.kind["Assignment"]:
        p = b.events[i]["place"]
        if p["projection"] or not b.root(p["local"]) or b.rows[i]["rule"]:
            continue
        n = using(b,i)
        if n is None:
            continue
        if b.root(b.events[n]["place"]["local"]):
            direct(b,i,n)
        else:
            iteration(b,i,n)
