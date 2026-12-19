"""Check a displayed + on its own arrow, result and borrowing marks.
The HIR operator and MIR trait call must agree. The hidden adjustments
can have different consumers from the reference given to the operator.
"""
import re
from collections import defaultdict

from rv3_arguments import operator, sole
from rv3_borrows import edge_matches, issue_store
from rv3_calls import call
from rv3_contact import access_name, column, on_site, qualifier, lane
from rv3_lending import receiver_chain, fresh
from rv3_observe import Body, READS, pointer_targets, quote
from rv3_paths import written_row
from rv3_results import addition_phrases
from rv3_sums import through_store, relayed, adjusted_inputs
from rv3_transfers import using, noncopy, operand, arrow_phrase


def value_input(b,c,position):
    n=c.args.get(position)
    if n is None:
        return
    place=b.events[n]["place"]
    if b.scratch(place["local"]):
        stage=b.definition(n)
        if stage is None or sole(b,stage,READS)!=n:
            return
        i=using(b,stage)
        if i is None or b.events[n]["copy_type"]!=b.events[i]["copy_type"]:
            return
    else:
        i=n
    if b.site(i)["span"]!=c.block["arguments"][position-1]["span"]:
        return
    e=b.events[i]
    if not noncopy(e) and not (e["k"]=="Copy" and e["copy_type"]):
        return
    return i


def receipts(b,t,c):
    m=t.m
    j=c.result
    dst=b.events[j]["place"]
    if m.role=="arrow" and m.symbols[0]=="+" and not m.endpoints[0] and on_site(b,j,m):
        if not dst["local"] and not dst["projection"] and m.symbols[1]=="caller" and not m.endpoints[1]:
            who="closure" if b.raw["kind"]=="Closure" else "function"
            s="[Tt]he "+who+r" returns the result of \+\."
            yield "result",j,s,s
        elif name:=access_name(b,j,m,1):
            for a,z,_ in addition_phrases(b,c,m,name):
                yield "result",j,a,z
    operand1=value_input(b,c,1)
    yield from through_store(b,c,m,operand1)
    yield from relayed(b,c,m,operand1)
    yield from adjusted_inputs(b,c,m)
    for pos in (1,2):
        i=value_input(b,c,pos)
        if i is None:
            continue
        if m.role=="arrow" and m.symbols[1]=="+" and not m.endpoints[1] and on_site(b,i,m):
            if src:=operand(b,i,m,0):
                yield "input",i,*arrow_phrase(b,i,src,"+")
        e=b.events[i]
        if (m.role in ("line","branch_line") and noncopy(e) and not e["place"]["projection"]
                and (x:=column(b,e["place"]["local"],m)) and lane(b,i,m)
                and m.end==written_row(b,i)):
            ty=b.v[e["place"]["local"]]["ty"].partition("<")[0].split("::")[-1]
            start=quote(x+" owns its "+ty)
            finish=quote(" into + on L"+str(m.end)+".")
            yield "stroke",i,start+" here, until it moves"+finish,start+" until the move"+finish
        if m.role!="dot" or not on_site(b,i,m) or not (x:=access_name(b,i,m)):
            continue
        for target in b.overlays[0,e["place"]["local"]]:
            a=target.m
            if (a.role=="arrow" and a.endpoints==(m.handle,None) and a.symbols[1]=="+"
                    and on_site(b,i,a) and operand(b,i,a,0)==x
                    and target.match(*arrow_phrase(b,i,x,"+"),context=qualifier(b,i))):
                yield "input",i,*arrow_phrase(b,i,x,"+")
        if b.events[i]["k"]=="Copy":
            if any(b.events[k]["place"]==b.events[i]["place"] for k in b.peers(b.events[i]["at"],"ReferenceLastUse")):
                yield ("last",i,"[Tt]he copy passed to "+quote("+ is the last direct use of "+x+"."),
                       "[Ll]ast direct use of "+quote(x+" for +."))
        else:
            yield "move",i,quote(x+" moves into +."),quote(x+" moved into +.")
    if m.role not in ("call","dot") or not m.binding:
        return
    for issue in b.kind["Borrow"]:
        e=b.events[issue]
        if e["place"]["local"]!=m.binding.local or e["kind"]!="Shared":
            continue
        store=issue_store(b,issue)
        path=receiver_chain(b,issue,store) if store is not None else None
        if store is None or not (x:=access_name(b,issue,m)):
            continue
        if path and path[0].result==j and on_site(b,issue,m):
            for a,z in fresh(b,issue,x,*path):
                yield "reborrow",issue,a,z
        # An earlier borrow can end here even when a later aggregate
        # or a different reborrow supplies the actual argument.
        if on_site(b,j,m):
            for n in b.peers(b.events[j]["at"],"LoanEnd",e["place"]):
                if b.events[n]["successor"]==b.events[j]["successor"] and edge_matches(b,issue,n):
                    stem="[Tt]he immutable borrow of "+quote(x+" ends ")
                    yield "end",n,stem+r"when the addition finishes\.",stem+r"after the addition\."


def inspect(d):
    expected=defaultdict(set)
    forms={"input":r"(?:[Mm]ove|[Cc]opy) from .+ to \+\.|[Tt]he result of .+ moves to \+\.",
           "result":r"(?:gets|returns) the result of \+|[Ss]tring from \+ moves to|[Tt]he result of \+ moves to",
           "store":r" (?:owns|gets) (?:the replacement|a(?: new)?) String (?:moved from the result of|from) \+",
           "relay":r"(?:the|The) result of \+ with ",
           "consumer":r"(?:with|move) the result of \+ (?:moved into|to) ",
           "slice":r"\+ reborrows the resulting slice|the resulting slice for \+\.",
           "move":r"(?<!result) move(?:s|d) into \+\.",
           "stroke":r" into \+ on L\d+\.",
           "last":r"(?:copy passed to \+ is the last|direct use of \S+ for \+\.)",
           "reborrow":r"(?:\+ receives a reborrow|as &str for \+\.)",
           "end":r"ends (?:when the addition finishes|after the addition)\."}
    for k,m in enumerate(d.marks):
        if not m.hit:
            continue
        if m.role=="arrow" and "+" in m.symbols:
            expected[k].add("result" if m.symbols[0]=="+" else "input")
        if not any("+" in s or "addition" in s for s in m.words):
            continue
        for key,expr in forms.items():
            if any(re.search(expr,s) for s in m.words):
                expected[k].add(key)
    if not expected:
        return
    targets=list(pointer_targets(d))
    seen=defaultdict(set)
    valid=defaultdict(set)
    for body in d.bodies.values():
        if not any(q.get("callee")=="std::ops::Add::add" for q in body["blocks"]):
            continue
        b=Body(d,body,targets)
        for j in b.kind["CallResult"]:
            c=call(b,j)
            if not c or operator(b,c)!="+":
                continue
            for k in expected:
                t=b.by_target.get(k)
                if not t:
                    continue
                for key,i,a,z in receipts(b,t,c):
                    if key not in expected[k]:
                        continue
                    check=qualifier(b,i)
                    if t.match(a,z,context=check):
                        seen[k].add(key)
                        continue
                    for style,pattern in enumerate((a,z)):
                        seq=t.words[style]
                        parts=[pattern] if isinstance(pattern,str) else pattern
                        for j in range(len(seq)-len(parts)+1):
                            if (check(t.m,seq,j,len(parts)) and
                                    all(re.fullmatch(x,seq[j+h][1]) for h,x in enumerate(parts))):
                                valid[k,key].add(style)
                                break
    for k,keys in expected.items():
        for key in sorted(keys-seen[k]):
            for style in sorted({0,1}-valid[k,key] or {0,1}):
                d.flag(d.marks[k],"addition",key,style)
        d.stats["verified addition clauses"]+=len(seen[k])
