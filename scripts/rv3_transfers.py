"""Movements between named places, pattern components and loop items."""
import re

from rv3_observe import only, quote, READS
from rv3_contact import access_name, anchors, column, companion, qualifier, lane, ref_kind
from rv3_paths import outcomes, loop_result, written_row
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


def pair_pattern(b, key, dot, spans):
    """Bind the two written names to an actual use of this tuple.

    For a match arm the pattern is on the leg and the HIR use is the
    scrutinee. Require a direct scrutinee and a single arm.
    """
    (a, z), (x, y), (u, v) = spans
    source = b.d.source
    if (not a < x < y < u < v < z or source[a:x].strip() != b"("
            or source[y:u].strip() != b"," or source[v:z].strip() != b")"):
        return
    forms = [(kind, h) for kind, index in (("initializer", 10), ("test", 6), ("leg", 11))
             for h in b.d.hir[kind] if h[4] == b.owner and h[index:index+2] == (a, z)]
    if len(forms) != 1:
        return
    kind, h = forms[0]
    if kind == "leg":
        if (h[-1] != "match" or h[6] != 0
                or only(t for t in b.d.hir["leg"] if t[4] == b.owner and t[7:9] == h[7:9]) != h):
            return
        use = only(t for t in b.d.hir["use"] if t[4] == b.owner and h[7] < t[0] < t[1] < a)
        if (not use or source[h[7]:use[0]].strip() != b"match" or source[use[1]:a].strip() != b"{"
                or source[z:h[0]].strip() != b"=>"):
            return
    else:
        rhs = h[:2] if kind == "initializer" else h[10:12]
        use = only(t for t in b.d.hir["use"] if t[4] == b.owner and t[:2] == rhs)
        if not use or source[z:use[0]].strip() != b"=":
            return
    return (use[5:7] == (key.start, key.stop) and use[-1] == key.name
            and source[use[0]:use[1]] == key.name.encode() and use[:2] in b.d.tokens[dot.handle])


def pair_consequence(b, n, t, name, src, goal, arrow):
    """A shared loss caption backs only the transfer on this arrow."""
    from rv3_link_o_projections import binding
    l = b.events[n]["place"]["local"]
    m = t.m
    key = m.binding
    types = tuple_fields(b.v[l]["ty"])
    if (not types or b.v[l].get("product_fields") != 2 or not binding(b, key, l)
            or not b.v[l]["user"] or b.v[l]["copy_type"] or b.v[l]["guard_ref"]
            or m.column != name or name != b.root(l) or m.line != m.end or m.lane
            or (key.start, key.stop) not in b.d.tokens.get(m.handle, ())
            or m.symbols != (name, "") or m.column != b.d.columns.get(m.handle)
            or m.endpoints != (m.handle, None) or not b.d.on_branch(m)
            or arrow.line != arrow.end or arrow.line != m.line or arrow.lane
            or arrow.symbols != (src, goal) or not b.d.on_branch(arrow)
            or b.binding(arrow, arrow.endpoints[0]) != key):
        return
    modes = [flag for x, y, _, _, flag in b.d.hir["editable"] if (x, y) == (key.start, key.stop)]
    if modes != [0]:
        return
    pair = []
    for idx in range(2):
        part = dict(local=l, projection=[dict(field=idx)])
        j = only(j for j in b.kind["Move"] if b.events[j]["place"] == part)
        if j is None:
            return
        f = b.events[j]
        pos = only(b.peers(f["at"], "Assignment"))
        block = b.blocks[f["at"][0]]
        if (not noncopy(f) or f.get("fields") != [str(idx)]
                or not block["real"] or not block["checked"] or block["cleanup"]
                or block["targets"] != block["checked_targets"]
                or pos is None or using(b, pos) != j or b.site(pos) != b.site(j)
                or b.rows[j]["lane"] != "normal" or b.rows[pos]["lane"] != "normal"):
            return
        w = b.events[pos]
        target = w["place"]
        v = target["local"]
        dest = b.root(v)
        pat = b.v[v].get("pattern")
        span = tuple(b.site(pos)["span"])
        ident = b.d.by_definition.get((b.body, *span))
        if (target["projection"] or w["fields"] or w["successor"] is not None or v == l
                or not b.v[v]["user"] or b.v[v]["copy_type"] or b.v[v]["guard_ref"] or not dest
                or not binding(b, ident, v) or only(b.defs[v]) != pos or types[idx] != b.v[v]["ty"]
                or loop_type(f["type"]) != types[idx] or loop_type(w["type"]) != types[idx]
                or not pat or pat["macros"] or pat["callsite"] != pat["span"]
                or not pat["span"][0] <= ident.start < ident.stop <= pat["span"][1]
                or b.d.source[slice(*span)] != dest.encode()
                or written_row(b, j) != m.line or written_row(b, pos) != m.line
                or (j == n and (src != f"{name}.{idx}" or goal != dest
                                or b.binding(arrow, arrow.endpoints[1]) != ident
                                or span not in b.d.tokens.get(arrow.endpoints[1], ())))):
            return
        pair.append((j, pos, f["at"], dest, tuple(pat["span"]), span))
    (first, a, x, left, pat, one), (last, z, y, right, other, two) = pair
    if (n not in (first, last) or x[0] != y[0] or x[1] >= y[1] or left == right or pat != other
            or any(x[1] < b.events[k]["at"][1] < y[1] and b.events[k]["at"][0] == x[0]
                   for k in b.users[l] + b.defs[l])
            or not pair_pattern(b, key, m, (pat, one, two))):
        return
    long = [f"Both fields moved out: {name}.0 to {left}, {name}.1 to {right}.",
            f"You can’t use {name} or either field after this."]
    short = [f"{name}.0 and {name}.1 moved out.", f"{name} and its fields can’t be used."]
    if tuple(m.words) == (" ".join(long), " ".join(short)):
        hit = t.match(list(map(quote, long)), list(map(quote, short)), context=qualifier(b, n))
        if hit:
            return hit, [j for j in (first, a, last, z) if j != n]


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
            via = []
            if not effect and len(e["place"]["projection"]) == 1:
                pair = only(hit for dot, name in anchors(b, orig)
                            if dot.m.line == line and dot.m.words[0].startswith("Both fields moved out: ")
                            and (hit := pair_consequence(b, n, dot, name, src, dst, t.m)))
                if pair:
                    effect, via = pair
            if effect:
                b.record([n],[action,effect],"transfer and source no longer usable", via=via,
                         rows={line:"end of let-else pattern"})
        return


def loop_type(ty):
    """Match the erased type spelling in rustc's local declarations."""
    from rv3_borrows import erased
    # The borrowck operand spells out the object lifetime even on a
    # bare trait in Box<dyn T>. Keep the entire trait path.
    return re.sub(r"<\(dyn ((?:\w+::)*\w+) \+ '_\)>",r"<dyn \1>",erased(ty))


def tuple_fields(ty):
    """Split rustc's printed type at the outer tuple comma only."""
    if not ty.startswith("(") or not ty.endswith(")"):
        return
    stack=[]
    commas=[]
    for i,c in enumerate(ty[1:-1],1):
        if c in "(<[":
            stack.append(c)
        elif c in ")>]":
            if not stack or stack.pop()!={")":"(",">":"<","]":"["}[c]:
                return
        elif c==",":
            if not stack:
                commas.append(i)
        elif not (c.isalnum() or c in " &'_:;"):
            return
    if not stack and len(commas)==1:
        k,=commas
        if ty[1:k] and ty[k+1:k+2]==" " and ty[k+2:-1]:
            return ty[1:k],ty[k+2:-1]


def part_read(b,i,n,ty):
    """Require both ends of this exact tuple path, including the
    dereference if it is the pointee the pattern takes a copy of."""
    w,e=b.events[i],b.events[n]
    dst=w["place"]["local"]
    place=e["place"]
    path=place["projection"][2:]
    if not path or w["place"]["projection"] or dst==place["local"]:
        return
    fields=[]
    for step in path:
        if step=="deref":
            if len(fields)!=len(path)-1 or e["k"]!="Copy" or not ty.startswith("&"):
                return
            ty=ty[1:].removeprefix("mut ")
            break
        pair=tuple_fields(ty)
        if not pair or step not in ({"field":0},{"field":1}):
            return
        index=step["field"]
        fields.append(index)
        ty=pair[index]
    v=b.v[dst]
    if (ty!=v["ty"] or loop_type(w["type"])!=ty or loop_type(e["type"])!=ty
            or v["ref"]!=ty.startswith("&") or v["immutable_ref"]!=(ty.startswith("&") and not ty.startswith("&mut "))
            or e["copy_type"]!=v["copy_type"] or
            not (e["k"]=="Copy" and e["copy_type"] or noncopy(e))):
        return
    return fields,ty


def item_field(b,i,n,origin,name):
    """Trace the exact Some.0 component back to the normal next result.
    When a preceding move invalidates the tuple, recheck each read as
    a transfer of a different coordinate to its own binding."""
    e=b.events[n]
    p=e["place"]
    l=p["local"]
    ty=b.v[l]["ty"]
    if (not ty.startswith("std::option::Option<") or not ty.endswith(">")
            or loop_type(b.events[origin]["type"])!=ty):
        return
    item=ty[len("std::option::Option<"):-1]
    part=part_read(b,i,n,item)
    if not part:
        return
    fields,ty=part
    def sibling(j):
        q=b.events[j]
        path=q["place"]["projection"]
        if (q["k"] not in READS or path[:2]!=p["projection"][:2]
                or "deref" in path or q["op"]!="Use"):
            return False
        a=only(b.peers(q["at"],"Assignment"))
        if a is None or using(b,a)!=j:
            return False
        dst=b.events[a]["place"]["local"]
        # Writing through a received reference does not rebind it.
        definitions=[k for k in b.defs[dst] if b.events[k]["place"]["projection"][:1]!=["deref"]]
        if (not b.root(dst) or dst==b.events[i]["place"]["local"]
                or definitions!=[a] or not b.v[dst]["user"]):
            return False
        other=part_read(b,a,j,item)
        return bool(other and any(x!=y for x,y in zip(fields,other[0])))

    if not b._reaches(origin,n,sibling=sibling):
        return
    # Derive the description independently from the sequence of
    # indices, retaining both if the selected product was nested.
    what=None
    for k,field in enumerate(fields):
        nth=("first","second")[field]
        what=("the pair’s "+nth+" field" if not k else "the "+nth+" field of "+what)
    far=p["projection"][-1]=="deref"
    if far:
        if what:
            what="the value "+what+" points to"
        else:
            what="the value behind the iterator’s next reference"
    copy=e["k"]=="Copy"
    kind=ref_kind(b.v[b.events[i]["place"]["local"]])
    if kind:
        if (kind=="immutable")!=copy:
            return
        noun="the "+kind+" reference "+("copied" if copy else "moved")+" from "+what
    elif copy and fields and far:
        return name+" gets a copy of "+what+".","copy "+what+" into "+name+"."
    else:
        label=type_label(ty)
        if not label:
            return
        if copy and far:
            noun="the "+label+" copied through the iterator’s next reference"
        elif copy:
            noun="the "+label+" copied from "+what
        elif ty=="std::string::String":
            noun="the String moved from "+what+"."
            return name+" now owns "+noun,name+" gets "+noun
        else:
            noun="the "+label+" moved from "+what
    return name+" now holds "+noun+".",name+" gets "+noun+"."


def type_label(ty):
    if ty.startswith("(") and ty.endswith(")"):
        return "unit value" if ty=="()" else "tuple"
    if ty.startswith("[") and ty.endswith("]"):
        return "array"
    if re.fullmatch(r"(?:\w+::)*\w+(?:<.*>)?",ty):
        return ty.partition("<")[0].split("::")[-1]



def loop_phrase(b,i,n,origin):
    """The type under Some, the actual read and its recipient must agree."""
    e,w=b.events[n],b.events[i]
    dest=b.v[w["place"]["local"]]
    ty=dest["ty"]
    src=b.events[origin]
    copy=e["k"]=="Copy" and e["copy_type"]
    if (loop_type(w["type"])!=ty or loop_type(e["type"])!=ty or dest["copy_type"]!=copy
            or b.v[src["place"]["local"]]["ty"]!="std::option::Option<"+ty+">"
            or (not copy and not noncopy(e))):
        return
    if kind:=ref_kind(dest):
        if (kind=="immutable")!=copy:
            return
        noun="the "+kind+" reference "+("copied" if copy else "moved")
    elif not copy and ty=="std::string::String":
        noun="the String moved from the iterator’s next item."
        return " now owns "+noun," gets "+noun
    elif copy:
        label=type_label(ty)
        if not label:
            return
        noun="a copy of the iterator’s next "+label+"."
        return " now holds "+noun," gets "+noun
    else:
        noun="the value moved"
    suffix=noun+" from the iterator’s next item."
    return " now holds "+suffix," gets "+suffix


def iteration(b,i,n,checked=None):
    item = payload(b,n)
    if not item:
        return
    case,pos,v,field,extra = item
    e = b.events[n]
    l = e["place"]["local"]
    origin = loop_result(b,case)
    if (origin is None or pos or v["name"]!="Some" or v["arity"]!=1
            or b.events[origin]["place"]!=dict(local=l,projection=[])
            or (not extra and not b.reaches(origin,n))):
        return
    dest = b.events[i]["place"]["local"]
    copy = e["k"]=="Copy" and e["copy_type"]
    if not copy and not noncopy(e):
        return
    for t in b.participants[dest]:
        m=t.m
        if m.line!=written_row(b,i) or m.end!=m.line or not lane(b,i,m):
            continue
        # A one-line loop can fold the declaration dot and the call
        # into one caption. Verify both targets, credit just the dot.
        dot=m
        if m.role!="dot":
            if checked is None or m.role!="call":
                continue
            dot=only(v.m for v in b.participants[dest] if v.m.role=="dot"
                     and v.m.binding==m.binding and v.m.handle==m.handle and v.m.endpoints==m.endpoints
                     and v.m.column==m.column and (v.m.line,v.m.end,v.m.lane,v.m.words)==(m.line,m.end,m.lane,m.words))
            if not dot:
                continue
        name=column(b,dest,dot)
        if not name and checked is not None:
            name=companion(b,dot)
        if not name:
            continue
        if extra:
            pair=item_field(b,i,n,origin,name)
            if not pair:
                return
            full,brief=pair
        else:
            pair=loop_phrase(b,i,n,origin)
            if not pair:
                return
            full,brief=(name+s for s in pair)
        if checked is not None:
            # A damaged style must not cause an error to be attributed
            # to its undamaged counterpart.
            path=qualifier(b,i)
            for style,(seq,words) in enumerate(zip(t.words,(full,brief),strict=True)):
                for k,(_,sentence) in enumerate(seq):
                    if re.fullmatch(quote(words),sentence) and path(m,seq,k,1):
                        checked[t.target,style,k].add((b.body,i))
            continue
        receipt = t.match(quote(full),quote(brief),context=qualifier(b,i,distinguish=True))
        if receipt:
            b.record([i,n],[receipt],"loop pattern obtains the selected iterator item")
            return


def inspect(d):
    """Check the binding on the physical marker even without ledger credit."""
    from collections import defaultdict
    from rv3_observe import Body,pointer_targets
    # A possessive on a variable called 'iterator' ("iterator’s
    # value has moved") is not a claim about a yielded item.
    def receipt(words):
        return "the iterator’s " in words or "the pair’s " in words
    if not any(receipt(w) for m in d.marks for w in m.words):
        return
    targets=list(pointer_targets(d))
    checked=defaultdict(set)
    for raw in d.bodies.values():
        b=Body(d,raw,targets)
        for i in b.kind["Assignment"]:
            p=b.events[i]["place"]
            if not p["projection"] and b.root(p["local"]) and (n:=using(b,i)) is not None:
                iteration(b,i,n,checked)
    for t in targets:
        if not any(receipt(w) for w in t.m.words):
            continue
        identities=[]
        for style,seq in enumerate(t.words):
            candidates=[i for i,(_,s) in enumerate(seq) if receipt(s)]
            if not candidates:
                d.flag(t.m,"loop receipt","missing counterpart",style)
            found=[]
            for i in candidates:
                evidence=checked[t.target,style,i]
                if len(evidence)!=1:
                    d.flag(t.m,"loop receipt",[seq[i],sorted(evidence)],style)
                else:
                    found.extend(evidence)
                    d.stats["verified loop item clauses"]+=1
            identities.append(sorted(found))
        if all(identities) and identities[0]!=identities[1]:
            d.flag(t.m,"loop receipt",identities)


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
