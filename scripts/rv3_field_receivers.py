"""A method on a field of a fresh, unnamed call result.

Verify the exact HIR field chain, the projected MIR place and borrow
region. Two indistinguishable temporary columns are tested as a group
for a bijection, never used as individual placement evidence.
"""
from collections import defaultdict
import re

from rv3_arguments import sole
from rv3_borrows import edge_matches, issue_store
from rv3_calls import call
from rv3_contact import on_site, qualifier
from rv3_observe import Body, LEND, only, pointer_targets, quote
from rv3_receivers import origin
from rv3_results import result_names


def component(b,maker,n):
    p=b.events[n]
    fields=p.get("fields")
    steps=p["place"]["projection"]
    if (not fields or len(steps)!=len(fields) or any(not isinstance(x,dict)
            or "field" not in x for x in steps)):
        return
    span=tuple(b.site(n)["span"])
    if b.site(n)["macros"] or not maker.written:
        return
    for field in reversed(fields):
        edge=only(r for r in b.d.hir["field"] if r[4]==b.owner and r[:2]==span)
        if not edge or not field or str(edge[-1])!=field:
            return
        span=edge[6:8]
    if span!=maker.written[:2] or list(span)!=maker.site["span"]:
        return
    if len(fields)==1 and not fields[0].isdecimal():
        return f"this temporary’s {fields[0]} field"
    name="this temporary"
    for f,step in zip(fields,steps):
        if f.isdecimal():
            k=int(f)
            if k!=step["field"]:
                return
            if k<3:
                name="the "+("first","second","third")[k]+" field of "+name
            else:
                name=f"field number {k+1} in "+name
        else:
            name=f"field {f} of "+name
    return name


def candidates(b):
    for i in b.kind["CallResult"]:
        src=b.events[i]
        l=src["place"]["local"]
        if b.v[l]["ref"] or b.v[l].get("static") or not b.scratch(l):
            continue
        n=sole(b,i,LEND)
        if n is None or b.events[n]["loan"] is None:
            continue
        loan=b.events[n]
        maker=call(b,i)
        if not maker or maker.site["macros"] or not (name:=component(b,maker,n)):
            continue
        store=issue_store(b,n)
        if store is None:
            continue
        arg=sole(b,store,{"Move"})
        if (arg is None or b.definition(arg)!=store or not b.events[arg]["move_out"]
                or b.events[arg]["place"]!=loan["store"]):
            continue
        use=call(b,arg)
        if (not use or not use.written or use.written[-1]!="method"
                or use.written[2]!=use.written[3] or use.site["macros"]
                or use.target()!=use.function or use.block.get("call_source")!="Normal"
                or not use.block.get("method") or use.args.get(1)!=arg
                or not use.argument(0) or list(use.argument(0)[:2])!=b.site(n)["span"]
                or use.block["arguments"][0]["span"]!=b.site(n)["span"]):
            continue
        result=b.events[use.result]
        end=only(j for j in b.peers(result["at"],"LoanEnd",loan["place"])
                 if b.events[j]["successor"]==result["successor"] and edge_matches(b,n,j))
        if end is None:
            continue
        phase=b.raw["loans"][loan["loan"]].get("activate")
        activations=[j for j in b.kind["Activation"] if b.events[j]["loan"]==loan["loan"]]
        if (loan["k"]=="Reservation" and loan["kind"]=="Mut { kind: TwoPhaseBorrow }"
                and phase==result["at"] and len(activations)==1
                and b.events[activations[0]]["at"]==phase
                and b.events[activations[0]]["place"]==loan["place"]):
            how="mutably"
        elif loan["k"]=="Borrow" and loan["kind"]=="Shared" and not phase and not activations:
            how="immutably"
        else:
            continue
        words = use.function+" borrows "+name+" "+how
        for t in b.lines[b.site(i)["line"]]:
            m=t.m
            if m.role!="arrow" or len(m.endpoints)!=2 or m.end!=m.line:
                continue
            handle=m.endpoints[1]
            if ((b.body,l) not in b.d.temp_options.get(handle,()) or not origin(b,maker,m)
                    or m.symbols[0] not in maker.names() or not on_site(b,i,m)
                    or not on_site(b,n,m) or not on_site(b,arg,m)):
                continue
            hit=None
            valid=set()
            for fn in result_names(b,maker):
                forms=(["[Tt]his temporary receives the value returned by "+quote(fn+"."),
                        quote(words+" until the call returns.")],
                       ["[Tt]his temporary holds "+quote(fn+"’s result."),
                        quote(words+" for the call.")])
                check=qualifier(b,i)
                hit=t.match(*forms,context=check)
                if hit:
                    valid={0,1}
                    break
                for j,(seq,pair) in enumerate(zip(t.words,forms,strict=True)):
                    if any(re.fullmatch(pair[0],seq[k][1]) and re.fullmatch(pair[1],seq[k+1][1])
                           and check(m,seq,k,2) for k in range(len(seq)-1)):
                        valid.add(j)
            yield t,(b.body,l),hit,[i,n,store,*activations,arg,end],use.result,valid


def fields(b):
    for t,key,hit,indices,result,_ in candidates(b):
        if not hit:
            continue
        binding=b.binding(t.m,t.m.endpoints[1])
        if binding and (binding.body,binding.local)==key:
            b.record(indices,[hit],"method borrows a field of a temporary until return",via=[result])


def matching(choices):
    """Find a complete pairing without using column order."""
    taken={}
    def place(k,seen):
        for addr in choices[k]:
            if addr in seen:
                continue
            seen.add(addr)
            if addr not in taken or place(taken[addr],seen):
                taken[addr]=k
                return True
        return False
    return all(place(k,set()) for k in choices)


def inspect(d):
    if not any(t.startswith("(temporary") for t in d.columns.values()) or not d.hir["field"]:
        return
    targets=list(pointer_targets(d))
    evidence=defaultdict(set)
    available=defaultdict(set)
    valid=defaultdict(set)
    named={i for i,m in enumerate(d.marks) if any(" borrows " in w and "field" in w and
           ("this temporary" in w or "temporary’s" in w) for w in m.words)}
    for raw in d.bodies.values():
        if not any(q["k"] in LEND and q.get("fields") for q in raw["events"]):
            continue
        b=Body(d,raw,targets)
        for t,key,hit,_,_,styles in candidates(b):
            available[t.target].add(key)
            valid[t.target].update(styles)
            if hit:
                evidence[t.target].add(key)
    for k,options in available.items():
        handle=d.marks[k].endpoints[1]
        if handle in d.temp_bindings or options==d.temp_options[handle]:
            named.add(k)
    for k in named:
        if not evidence[k]:
            for style in {0,1}-valid[k] or {0,1}:
                d.flag(d.marks[k],"field receiver","receipt, projection, loan or end",style)
    if not matching({k:v for k,v in evidence.items() if v}):
        for k in named:
            if evidence[k]:
                d.flag(d.marks[k],"field receiver","two parts use the same result")
    else:
        d.stats["temporary field receivers"]+=sum(bool(v) for v in evidence.values())
