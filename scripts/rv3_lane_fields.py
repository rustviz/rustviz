"""Check the *incoming* arm, and each named field at the next merge.

Rustc's read and move edits use the HIR extent of an arm, including
when its entire body is a single expression. They run inside that arm,
after its result has been evaluated. A successful edit needs a second
HIR run resolving the inserted use to the original local. For an enum,
a read of the whole enum can establish a restriction but cannot identify
the moved field. Resolve the actual downcast/field operands separately.
"""
import re
from collections import defaultdict
from rv3_words import clauses

ordinals = "first second third fourth fifth sixth seventh eighth ninth tenth".split()


def inside(span, bounds):
    return bounds[0] <= span[0] < span[1] <= bounds[1]


def selected(span, leg):
    # A by-value match binding is evaluated before the arm's body.
    return (not leg or inside(span,leg) or
            (leg[-1]=="match" and inside(span,leg[8:10])))


def says(t, name):
    return re.search(r"(?<![\w.])"+re.escape(name)+r"(?!\w|\.\w)",t)


def describe(text):
    pieces=clauses(text)
    missing=" ".join(s for s in pieces if "moved out" in s or "ossible move of" in s)
    readable=" ".join(s for s in pieces if "can still read" in s or "still usable" in s)
    return missing,readable


def finishes(d,m):
    if m.role=="branch_line":
        leg=d.leg(m)
        if (not leg or leg[-1] not in ("match","if","else") or m.line<leg[2] or m.line+1<leg[3]):
            return
        yield leg,leg[4:6]
    elif m.role=="line" and not m.lane:
        # The matching HIR branch closes at the first row of the stroke.
        seen=set()
        for (owner,_),leg in d.legs.items():
            if (owner==m.binding.body and leg[-1] in ("match","if","else")
                    and leg[7]==m.line and leg[4:6] not in seen):
                seen.add(leg[4:6])
                yield None,leg[4:6]


def variant_slots(d,b,moves):
    variants={}
    for e in d.bodies[b.body]["events"]:
        place=e.get("input") or {}
        if (e.get("op")=="Discriminant" and place.get("local")==b.local and
                place["projection"] in ([], ["deref"])):
            for v in e.get("variants") or ():
                variants[tuple(place["projection"]),v["index"]]=v
    for op in moves:
        path=op["place"]["projection"]
        base=()
        if path[:1]==["deref"]:
            base=("deref",)
            path=path[1:]
        if len(path)!=2 or "downcast" not in path[0] or "field" not in path[1]:
            continue
        part=path[1]["field"]
        v=variants.get((base,path[0]["downcast"]))
        if not v or not 0<=part<v["arity"]:
            continue
        if base and op["place"] not in (v.get("parts") or []):
            continue
        yield op, v["name"],part,v["arity"]


def continued(body,op):
    seen=set()
    work=[op["at"][0]]
    while work:
        x=work.pop()
        q=body["blocks"][x]
        if x in seen or q["cleanup"] or not q["real"]:
            continue
        seen.add(x)
        work.extend(target[0] for target in q["targets"])
    return seen


def common_exit(d,b,slots,span):
    """There must be a normal continuation common to the moved
    operands. A returning arm or a new value defeats this check."""
    body=d.bodies[b.body]
    for op in d.events(b,("Assignment", "StorageDead", "StorageLive", "Move")):
        if op["k"]=="Move" and op["place"]["projection"]:
            continue
        if inside(d.site(b,op)["callsite"],span):
            return False
    common=None
    for op,*_ in slots:
        seen=continued(body,op)
        common=seen if common is None else seen & common
    return bool(common)


def consumes(d,b,leg,ops):
    # The whole arm is a call. A non-Copy argument moves at the
    # call or earlier in that block, at the precise argument span.
    if not leg or len(ops)!=1:
        return False
    op=ops[0]
    bb,idx=op["at"]
    block=d.bodies[b.body]["blocks"][bb]
    site=d.site(b,op)["callsite"]
    if (idx>block["end"][1] or block.get("callee")!="std::mem::drop" or
            [a["callsite"] for a in block.get("arguments",[])]!=[site] or
            tuple(d.bodies[b.body]["sites"][f'bb{bb}[{block["end"][1]}]']["callsite"])!=leg[:2]):
        return False
    return any(a==leg[0] and z==leg[1] and owner==b.body
               for a,z,_,_,owner,*rest in d.hir["application"])


def alternatives(d,m,groups,slots,missing,span,style):
    # Reject a conjunctive move of two fields when no execution
    # that moves either can even reach the other's MoveOut.
    if " and " not in missing:
        return
    b=m.binding
    pairs=[(k,m.column+"."+slots[k]) for k in groups if k in slots]
    for k,name in pairs:
        for j,other in pairs:
            if k>=j or not all(says(missing,n) for n in (name,other)):
                continue
            if not any(says(clause,name) and says(clause,other) and " and " in clause
                       and " or " not in clause for clause in clauses(missing)):
                continue
            ops=groups[k]+groups[j]
            if not common_exit(d,b,[(op,) for op in ops],span):
                continue
            d.stats["joint field histories"]+=1
            if all(y["at"][0] not in continued(d.bodies[b.body],x)
                   for a,z in [(k,j),(j,k)] for x in groups[a] for y in groups[z]):
                d.flag(m,"alternative moves stated together",[name,other,[op["at"] for op in ops]],style)


def enum_claims(d,m,leg,moves,span,whole):
    slots=list(variant_slots(d,m.binding,moves))
    if not slots:
        return
    local={(v,k)for e,v,k,_ in slots if selected(d.site(m.binding,e)["callsite"],leg)}
    if not local:
        return
    names={v for _,v,_,_ in slots}
    joined=(not leg and whole=="E0382" and len(local)>1
            and common_exit(d,m.binding,slots,span))
    for style,words in enumerate(m.words):
        missing,_=describe(words)
        if not missing:
            continue
        from rv3_component_histories import variant
        missing=variant(d,m,slots,missing,style) or missing
        for v in sorted(names):
            field=re.search(r"\b((?:(?:\w+)(?:,? (?:and |or )?))+?)fields? of "+re.escape(v)+r"\(…\)",missing)
            mentioned=field or re.search(r"\b"+re.escape(v)+r" (?:part(?: of|,)|variant of)",missing)
            if joined and len(names)>1 and not mentioned:
                d.flag(m,"missing variant at merge",[v,sorted(local)],style)
            if not mentioned:
                continue
            which={k for q,k in local if q==v}
            d.stats["variant arm checks"]+=1
            if not which:
                d.flag(m,"field from another variant", [v,sorted(local)],style)
            named=set(re.findall(r"\b(\w+) in the "+re.escape(v)+r" variant\b",missing))
            actual={e["fields"][0] for e,q,k,_ in slots
                    if q==v and k in which and len(e.get("fields") or [])==1
                    and not e["fields"][0].isdigit()}
            if named and actual:
                if named-actual:
                    d.flag(m,"unknown moved variant field",[v,sorted(named),sorted(actual)],style)
                if joined and actual-named:
                    d.flag(m,"missing variant field at merge",[v,sorted(named),sorted(actual)],style)
            if field:
                labels={k for k,s in enumerate(ordinals) if says(field[1].lower(),s)}
                if labels-which:
                    d.flag(m,"field from another arm",[v,sorted(labels),sorted(which)],style)
                if joined and which-labels:
                    d.flag(m,"missing variant field at merge",[v,sorted(labels),sorted(which)],style)


def projected_move(d,m):
    """Read a field's own claim where a written match arm finishes.

    Reaching moves propagate forwards, including writes which kill the
    move. Check them on edges leaving this arm, before a later join
    can mix in another pattern. Never borrow the parent's wording.
    """
    if (m.role!="branch_line" or not m.binding or not m.line or m.line>=m.end
            or "." not in m.column or not all(m.words)
            or not any(describe(s)[0] for s in m.words)):
        return
    b=m.binding
    leg=d.leg(m)
    if not leg or leg[-1]!="match" or leg[3]!=m.line:
        return
    suffix=m.column.partition(".")[2]
    fields=[k for k,v in d.members[b].items() if v==suffix]
    if len(fields)!=1:
        return
    prefix=[{"field":i} for i in fields[0]]
    paths={}
    for e in d.events(b,("Move",)):
        path=e["place"]["projection"]
        if (not e.get("move_out") or e.get("copy_type") or len(path)<=len(prefix)
                or path[:len(prefix)]!=prefix or not inside(d.site(b,e)["callsite"],leg[8:10])):
            continue
        tail=path[len(prefix):]
        if all(isinstance(k,dict) and "field" in k for k in tail):
            labels=d.members[b].get(tuple(k["field"] for k in path))
            if not labels:
                return
            name=m.column.partition(".")[0]+"."+labels
        elif (len(tail)==2 and isinstance(tail[0],dict) and "downcast" in tail[0]
                and isinstance(tail[1],dict) and "field" in tail[1]):
            name=m.column
        else:
            return
        paths.setdefault(str(path),(path,name,set()))[2].add(tuple(e["at"]))
    if len(paths)!=1:
        return
    path,name,sites=next(iter(paths.values()))
    body=d.bodies[b.body]
    # Seek the last point in the body of the selected arm. A guard
    # failure can also cause storage cleanup at the arm's first byte.
    # Require a normal transition to a common continuation, with no
    # call or effect at the transition.
    exits=set()
    span=lambda q: body["sites"]["bb%d[%d]"%tuple(q)]["callsite"]
    preds=defaultdict(set)
    for block in body["blocks"]:
        if block["cleanup"] or not block["real"]:
            continue
        for bb,offset in block["targets"]:
            if not body["blocks"][bb]["cleanup"]:
                preds[bb,offset].add(tuple(block["end"]))
    for target,entries in preds.items():
        if len(entries)<2 or inside(span(target),leg):
            continue
        for q in entries:
            if not inside(span(q),leg):
                continue
            block=body["blocks"][q[0]]
            if len(block["targets"])!=1 or any(e["at"]==list(q) for e in body["events"]):
                return
            exits.add(q)
    if not exits:
        return
    reaching=d.move_data(b,path)
    sources=set().union(*(reaching[q] for q in exits))
    if not sources or None in sources or not sources<=sites or not all(reaching[q] for q in exits):
        return
    d.stats["definite field on match exit"]+=1
    evidence=dict(moved=name,operand=path,arm=leg,exits=sorted(exits),sources=sorted(sources))
    for style,words in enumerate(m.words):
        missing,readable=describe(words)
        subject=missing.partition(" moved out")[0]
        if (not says(subject,name) or says(readable,name)
                or re.search(r"\b(?:may|possible|possibly|either)\b",missing,re.I)):
            d.flag(m,"field move on selected arm",evidence,style)
    return evidence


def whole_at_outer_exit(d, mark, span, parts, field):
    """An inner match and its enclosing if may close on the same row.
    The next common stroke is reached from the opposite arm as well.
    Verify an actual whole move there and a common continuation. Neither
    a field move alone nor two unrelated final braces suffice."""
    b = mark.binding
    body = d.bodies[b.body]
    if mark.lane or mark.role != "line" or not parts or mark.words != [
            f"{b.name} may have been moved out on an earlier path, so you can’t read it here.",
            f"{b.name} may have moved. No read here."]:
        return False
    for (owner, _), leg in d.legs.items():
        if (owner != b.body or leg[-1] != "else" or leg[7] != mark.line or not inside(span, leg)
                or leg[4:6] == span or not any(x[:2] == leg[4:6] for x in d.hir["tail"])):
            continue
        other = [q for (k,_),q in d.legs.items() if k==owner and q[-1]=="if" and q[4:6]==leg[4:6]]
        if len(other)!=1:
            continue
        moves = [q for q in d.events(b, ("Move",)) if q.get("move_out") and not q["copy_type"]
                 and not q["place"]["projection"] and inside(d.site(b,q)["callsite"],other[0])
                 and body["blocks"][q["at"][0]]["real"] and not body["blocks"][q["at"][0]]["cleanup"]]
        if len(moves)!=1 or any(inside(d.site(b,q)["callsite"],leg[4:6])
                                for q in d.events(b,("Assignment","StorageDead","StorageLive"))):
            continue
        whole,=moves
        common=continued(body,whole)
        for op in parts:
            route=continued(body,op)
            if op["at"][0] in continued(body,whole) or whole["at"][0] in route:
                return False
            common &= route
        if common and all(d.probe(mark,b,name,mode)=="E0382"
                          for name in (b.name, field) for mode in ("read","move")):
            return True
    return False


def inspect(d, report=None):
    cases=defaultdict(list)
    for m,n in d.strokes:
        if m.role!="branch_line" or not m.binding or not all(m.words):
            continue
        leg=n.get("data-rv-leg")
        if not leg:
            continue
        labels=[k[2:] for k in n.get("data-rv-mark","").split(";") if k.startswith("g=")]
        if labels and labels!=[leg]:
            d.flag(m,"different arm in stroke handle",[leg,labels])
    for m in d.marks:
        projected_move(d,m)
        if (m.role not in ("line","branch_line") or not m.line or m.line>=m.end or not m.binding
                or "." in m.column or not all(m.words) or "_gray" in m.id):
            continue
        if not any(any(s in w for s in ("moved out","as a whole","ossible move of","o whole use of",
                                          "his line tracks","may have moved")) for w in m.words):
            continue
        for leg,span in finishes(d,m):
            cases[m.binding,m.column,m.line,m.end,m.lane,leg,span].append(m)

    for (b,col,lo,hi,lane,leg,span),marks in cases.items():
        m=next((x for x in marks if x.hit),marks[0])
        if not any(x>b.stop for x,z in d.inserts(m)):
            continue
        body=d.bodies[b.body]
        moves=[op for op in d.events(b,("Move",)) if
               op.get("move_out") and not op.get("copy_type") and
               not body["blocks"][op["at"][0]]["cleanup"] and
               body["blocks"][op["at"][0]]["real"] and inside(d.site(b,op)["callsite"],span)]
        if not any(op["place"]["projection"] for op in moves):
            continue
        d.stats["field arm positions" if leg else "field merge positions"]+=1
        chosen=[op for op in moves if selected(d.site(b,op)["callsite"],leg)]
        def check(suffix):
            name=b.name+suffix
            got=d.probe(m,b,name)
            taken=d.probe(m,b,name,"move")
            d.stats["field reads "+got]+=1
            d.stats["field moves "+taken]+=1
            if report is not None:
                report(d,m,leg,name,got,taken)
            return got,taken

        whole,_=check("")
        slots=d.members.get(b,{})
        operands=defaultdict(list)
        for op in chosen:
            path=op["place"]["projection"]
            if path and all(isinstance(t,dict) and "field" in t for t in path):
                operands[tuple(t["field"] for t in path)].append(op)
        by_slot={}
        seen=set()
        for x in marks:
            if tuple(x.words) in seen:
                continue
            seen.add(tuple(x.words))
            enum_claims(d,x,leg,moves,span,whole)
            for style,text in enumerate(x.words):
                missing,readable=describe(text)
                if leg is None:
                    alternatives(d,x,operands,slots,missing,span,style)
                if whole=="ok" and (missing or "whole use" in text or "as a whole" in text):
                    d.flag(x,"whole still readable",[b.name,leg],style)
                if ("his line tracks" in text and "_uninit" in x.id and whole=="E0382" and chosen):
                    d.flag(x,"unexplained restriction",[b.name,leg],style)
                for key,part in slots.items():
                    name=col+"."+part
                    unavailable=bool(says(missing,name))
                    allowed=bool(says(readable,name))
                    if not (unavailable or allowed or key in operands):
                        continue
                    if key not in by_slot:
                        by_slot[key]=check("."+part)
                    read,moved=by_slot[key]
                    if unavailable and read=="ok":
                        d.flag(x,"moved field readable",[name,read,moved,leg],style)
                    if unavailable and read==moved=="E0382" and consumes(d,b,leg,operands.get(key,())):
                        d.stats["certain arm moves"]+=1
                        if any(says(s,name) and ("may have" in s or "ossible move" in s)
                               for s in clauses(missing)):
                            d.flag(x,"hedged arm move",[name,leg,operands[key][0]["at"]],style)
                    if allowed and read in ("E0382","E0381"):
                        d.flag(x,"readable field missing",[name,read,moved,leg],style)
                    if (key in operands and whole=="E0382" and read=="E0382" and missing
                            and not unavailable and not any(says(missing,col+"."+slots[key[:j]])
                                for j in range(1,len(key)) if key[:j] in slots)
                            and not any(not op["place"]["projection"] for op in chosen)):
                        if leg is None and whole_at_outer_exit(d,x,span,operands[key],name):
                            d.stats["whole move on enclosing alternative"] += 1
                        else:
                            d.flag(x,"moved field not named",[name,read,moved,leg],style)
