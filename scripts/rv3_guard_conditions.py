"""Two failed exits from a guard that repeats a dominating input.

Reconstruct both issues on the printed column and identify the two
different failing switches. An edge into the body is not a failed exit.
"""
from rv3_guard_positions import identity, lender
from rv3_inventory import loc
from rv3_observe import only
from rv3_paths import outcomes, direct_outcome, written_row


def failures(b, issue, guard):
    g = guard
    if g[4] != b.owner or g[2] != g[3] or g[6] != 0:
        return
    op = only(t for t in b.d.hir["operation"] if t[4] == b.owner and t[:2] == g[:2] and t[-1] == "binary")
    if not op or b.d.source[op[7]:op[10]].strip() != b"&&":
        return
    block = b.events[issue]["at"][0]
    lhs = b.blocks[block]
    def site(k):
        return tuple(b.sites[loc(b.blocks[k]["end"])]["span"])
    def use(span):
        return only(t[5:7] for t in b.d.hir["use"] if t[4] == b.owner and t[:2] == span)
    if site(block) != op[6:8] or not lhs.get("switch") or not use(site(block)):
        return
    if not any(kind == "bool" and value and use(site(k)) == use(site(block))
               for kind,value,k,_,_ in outcomes(b, block)):
        return
    def next_on(k, result):
        bb = b.blocks[k]
        if bb.get("invalid") or bb["cleanup"] or not bb["real"] or not bb.get("switch"):
            return
        return only(z for z,j in bb["targets"] if not j and
                    (choice := direct_outcome(b,k,z)) and choice[:2] == ("bool",result))
    fail = next_on(block, False)
    call = next_on(block, True)
    if call is None or fail is None or not b.blocks[call].get("method"):
        return
    target = only(i for i in b.kind["CallResult"] if b.events[i]["at"] == b.blocks[call]["end"]
                  and b.events[i]["type"] == "bool" and b.events[i]["arity"] == 1)
    if target is None:
        return
    right,j = b.events[target]["successor"]
    if j or b.blocks[right].get("tested") != b.events[target]["place"] or not site(call) == site(right):
        return
    x,y = site(right)
    if (not op[10] < x < y == op[11] or b.d.source[op[10]:x].strip() != b"!"
            or not any(v[4]==b.owner and v[:2]==(x,y) and v[-1]=="method" for v in b.d.hir["application"])):
        return
    no = next_on(right, True)
    if no is None or next_on(right, False) is None:
        return
    e=b.events[issue]
    def release(k, dest):
        return only(i for i in b.peers(b.blocks[k]["end"],"LoanEnd",e["place"])
                    if b.events[i]["at"] == b.blocks[k]["end"]
                    and b.events[i]["k"] == "LoanEnd" and b.events[i]["place"] == e["place"]
                    and b.events[i]["loan"] == e["loan"] and not b.events[i]["imaginary"]
                    and b.events[i]["successor"] == [dest,0])
    first,second = release(block,fail),release(right,no)
    if first is not None and second is not None and first != second:
        return first,second,b.d.source[x:y].decode()


def pair(b,m):
    if (not m.hit or m.role!="dot" or m.symbols != (m.column,"") or m.endpoints != (m.handle,None)
            or b.d.columns.get(m.handle)!=m.column or b.binding(m,m.handle)!=m.binding or m.end!=m.line):
        return
    candidate = only(info for n in b.kind["Assignment"] if (info:=identity(b,n))
                     and b.events[info[0]]["place"]["local"] == m.binding.local
                     and lender(b,info[0],n,m)==m.column and written_row(b,info[0]) == m.line)
    if not candidate:
        return
    issue,_,guard,_=candidate
    if m.lane.split("/")[-1]!=f"{guard[5]}.1" or guard[2]!=m.line:
        return
    proof=failures(b,issue,guard)
    if not proof:
        return
    _,_,call=proof
    line=only(i for i,v in b.d.physical.items() if v==m.line)
    if not line:
        return
    for words,tail in zip(m.words,(" here",""),strict=True):
        claim=f"the immutable borrow of {m.column} ends{tail}."
        if words!=f"If the guard fails on L{line}, {claim} When {call} is true, {claim}":
            return
    return proof


def inspect(d, visible):
    from rv3_observe import Body
    checked=set()
    for owner in {g[4] for g in d.hir["guard"] if g[2]==g[3]}:
        if owner not in d.bodies:
            continue
        b=Body(d,d.bodies[owner],visible)
        for j in b.kind["Assignment"]:
            info=identity(b,j)
            if not info:
                continue
            i,_,guard,_=info
            e=b.events[i]
            if not e["place"]["projection"] or not (proof:=failures(b,i,guard)):
                continue
            candidates=[m for m in d.marks if m.binding and m.binding.body==owner
                        and m.binding.local==e["place"]["local"] and m.role=="dot"
                        and m.line==guard[2] and lender(b,i,j,m)==m.column]
            matching=[m for m in candidates if pair(b,m)==proof]
            if len(matching)!=1:
                for m in candidates:
                    d.flag(m,"two guard releases",[i,*proof])
                continue
            m,=matching
            checked.add(m.id)
            d.stats["guard condition releases"]+=1
    return checked
