"""What reaches each argument, from source access to the call terminator."""
from rv3_calls import call
from rv3_contact import anchors, on_site, qualifier, access_name, column
from rv3_observe import only, quote, READS, LEND
from rv3_results import parameter
from rv3_transfers import noncopy, using, operand, arrow_phrase, consequence


def sole(b,start,kinds=READS|LEND):
    p = b.events[start]["place"]
    l = p["local"]
    if p["projection"] or not b.scratch(l) or only(b.defs[l])!=start:
        return
    n = only(j for j in b.users[l] if b.events[j]["k"] in READS|LEND)
    if n is not None and b.events[n]["k"] in kinds and b.reaches(start,n):
        return n


def operator(b,c):
    if c.block.get("call_source")!="OverloadedOperator" or not c.block.get("method"):
        return
    app = only(row for row in b.d.hir["operation"] if row[4]==b.owner and
               row[-1]=="binary" and list(row[:2])==c.site["span"])
    if not app or len(c.block["arguments"])!=2:
        return
    if any(arg["span"]!=list(app[p:p+2]) for arg,p in zip(c.block["arguments"],(6,10))):
        return
    symbol = b.d.source[app[7]:app[10]].strip().decode()
    if symbol=="+" and c.block["callee"]!="std::ops::Add::add":
        return
    if symbol==dict(add="+",sub="-",mul="*",div="/",rem="%",bitand="&",bitor="|",bitxor="^",
                    shl="<<",shr=">>",eq="==",ne="!=",gt=">",ge=">=",lt="<",le="<=").get(c.function):
        return symbol


def operator_glyph(b,c,t):
    """Match one visible result arrow and glyph to the operator token."""
    m=t.m
    op=operator(b,c)
    if (not op or m.role!="arrow" or m.symbols[0]!=op or m.endpoints[0]
            or m.binding or not on_site(b,c.result,m)):
        return
    row=[x for x in b.lines[m.line] if x.m.symbols==m.symbols
         and x.m.endpoints==m.endpoints and x.m.lane==m.lane]
    label=only(x.m for x in row if x.m.role=="fn")
    if (not label or label.words!=[op,op]
            or only(x.target for x in row if x.m.role=="arrow")!=t.target):
        return
    left,right=c.block["arguments"]
    a,z=left["span"][1],right["span"][0]
    token=only((x,y) for x,y in b.d.tokens.get(label.handle,())
               if a<=x<y<=z and b.d.source[x:y].decode()==op)
    if token:
        return op


def targets(b,c,slot,i):
    """(object named on arrow, function named on source dot, expected other endpoint)"""
    span = b.site(i)["span"]
    if not 1<=slot<=len(c.block["arguments"]) or c.block["arguments"][slot-1]["span"]!=span:
        return
    if (c.block.get("lang")=="IntoIterator" and "Desugaring(ForLoop)" in c.site["lowering"]
            and c.function=="into_iter" and slot==1):
        yield "the for loop",None,"loop"
        return
    family = b.events[c.result].get("callable")
    if family:
        if (family=="FnOnce" and slot==1 and c.written and list(c.written[6:8])==span and
                c.target()==b.root(b.events[i]["place"]["local"])):
            yield "the closure call",None,"self"
        return
    symbol = operator(b,c)
    if symbol:
        yield symbol if symbol=="+" else c.function,symbol,None
        return
    pos = c.argument(slot-1)
    if not pos or list(pos[:2])!=span:
        return
    arg = parameter(c,slot)
    for maker in c.names():
        if arg:
            yield arg+" in "+maker,maker,None
        if (c.block["callee"].startswith("std::collections::HashMap::<") and c.function=="insert"
                and len(c.block["arguments"])==3 and slot in (2,3)):
            yield ("the key" if slot==2 else "the value")+" in "+maker,maker,None
        yield maker,maker,None


def condition_join(b,i,m):
    # The call can be nested in an if-let chain's condition. The joined
    # source dot is on the if header, not inside the selected body.
    if ("branch_join" not in m.id or not m.lane or
            not on_site(b,i,m,anchor=False)):
        return False
    a,z = b.site(i)["callsite"]
    leg = b.d.legs.get((b.owner,m.lane.split("/")[-1]))
    return bool(leg and leg[12]=="if" and leg[8]<=a<z<=leg[9] and
                leg[10]<=m.line<=leg[11] and m.lane.endswith(".0"))


def missing_condition_lane(b, i, m):
    """An operand of && on a split if header cannot lose its true lane."""
    if m.lane:
        return False
    x, y = b.site(i)["callsite"]
    for h in b.d.hir["leg"]:
        if (h[4] != b.owner or h[-1] != "if" or h[6] != 0 or not h[13] <= m.line <= h[14]
                or not h[11] <= x < y <= h[12]):
            continue
        if (any(op[4] == b.owner and op[-1] == "binary" and h[11] <= op[0] < op[1] <= h[12]
                and op[10] <= x < y <= op[11] and b.d.source[op[7]:op[10]].strip() == b"&&"
                for op in b.d.hir["operation"])
                and any(s.handle == m.handle and s.role == "branch_line" and s.line <= m.line <= s.end
                        and s.lane == f"{h[5]}.0" for s, _ in b.d.strokes)):
            return True
    return False


def lost(b,i,src,name):
    read = b.events[i]
    place = read["place"]
    if place["projection"]:
        return consequence(b,i,src,name,b.site(i)["line"])
    l = place["local"]
    if not name:
        return consequence(b,i,src,"",b.site(i)["line"])
    ty = "resource" if read["repr"]["glue"] else "value"
    for t,label in anchors(b,l):
        if label!=src or missing_condition_lane(b, i, t.m):
            continue
        joined = not on_site(b,i,t.m)
        if joined and not condition_join(b,i,t.m):
            continue
        if name in ("+","-","*","/","%","^","&","|","<<",">>"):
            stem = src+" moves into "+name+"."
        else:
            stem = src+"’s "+ty+" has moved into "+name+"."
        for qualifier1,qualifier2 in (("",""),(" until you assign it a new value"," until reassigned"),
                                      (" until reassignment"," until reassigned")):
            if qualifier1 == " until reassignment":
                from rv3_borrows import mut_required
                if not t.m.binding or not mut_required(b,t.m,place):
                    continue
            hit = t.match([quote(stem),quote("You can’t use "+src+qualifier1+".")],
                          [quote(src+" moved into "+name+"."),quote("Unusable"+qualifier2+".")],
                          context=qualifier(b,i,distinguish=joined))
            if hit:
                return hit


def forwarded(b,i,stage,n):
    read = b.events[i]
    arg = b.events[n]
    if (arg["copy_type"]!=read["copy_type"] or
            (not read["copy_type"] and not (noncopy(read) and noncopy(arg)))):
        return
    c = call(b,n)
    slot = arg["ordinal"]
    if not c or c.args.get(slot)!=n:
        return
    l = read["place"]["local"]
    for dst,verb,other in targets(b,c,slot,i):
        if other == "loop" and noncopy(read):
            from rv3_link_for_operands import for_operand
            for_operand(b, c, i, stage, n)
        if other=="loop" and read["k"]=="Copy" and read["copy_type"]:
            from rv3_link_loop_copies import copied_reference, loop_delivery
            if loop_delivery(b, c, i, stage, n):
                return
            receipt = copied_reference(b, c, i, stage, n)
            if receipt:
                # Only the source Copy is spoken. A later argument is
                # a different operation even on a single-use slot.
                b.record([i],[receipt],"copy for implicit IntoIterator",via=(stage,n))
                return
        for t in b.overlays[0,l]:
            if t.m.role!="arrow" or not on_site(b,i,t.m):
                continue
            if dst=="+" and t.m.symbols[1]!="+":
                continue
            h = t.m.endpoints[1]
            if (other is None and h is not None or other=="self" and h!=t.m.endpoints[0]):
                continue
            if other=="loop" and h is not None and h not in b.d.temp_bindings:
                continue
            src = operand(b,i,t.m,0)
            if not src:
                continue
            receipt = t.match(*arrow_phrase(b,i,src,dst),context=qualifier(b,i))
            if not receipt:
                continue
            if read["k"]=="Copy" and read["copy_type"]:
                b.record([i,stage,n],[receipt],"copy passed in call slot "+str(slot))
                return
            if noncopy(read):
                effect = lost(b,i,src,verb)
                if effect:
                    if other == "loop" and h in getattr(b.d, "joined_iterators", {}):
                        from rv3_link_iterators import input_move
                        input_move(b,c,i,stage,n,t,receipt,effect)
                        continue
                    b.record([i,stage,n],[receipt,effect],"move passed in call slot "+str(slot))
                    return
                # A plain source dot may give the loss of ownership
                # without repeating the arrow's recipient. Require the
                # actual function endpoint and slot as well as the
                # unusable state on this very path.
                if (verb and other is None and verb in c.names()
                        and t.m.symbols[1] == verb and not read["place"]["projection"]
                        and read["type"] == arg["type"] and on_site(b,n,t.m)):
                    effect = consequence(b,i,src,dst,t.m.line)
                    if effect:
                        b.record([i,stage,n],[receipt,effect],
                                 "call argument with separate move consequence")
                        return


def arguments(b):
    for stage in b.kind["Assignment"]:
        l = b.events[stage]["place"]["local"]
        if not b.scratch(l):
            continue
        i = using(b,stage)
        if i is None or not b.root(b.events[i]["place"]["local"]):
            continue
        n = sole(b,stage,READS)
        if n is not None and b.events[n]["op"]=="Call" and b.definition(n)==stage:
            forwarded(b,i,stage,n)
