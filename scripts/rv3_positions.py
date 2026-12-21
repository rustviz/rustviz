"""Verify the written position in a method call, including earlier
calls named when a reborrow ends. Consume the two pointer texts, the
linked binding, raw operands, and the independent HIR walk only."""
from collections import defaultdict
import re

from rv3_borrows import issue_store
from rv3_calls import call
from rv3_contact import column, resolved_use
from rv3_link_call_ends import continuous
from rv3_results import result_names
from rv3_inventory import loc
from rv3_departures import routes
from rv3_observe import Body, LEND, READS, only
from rv3_transfers import using


position = re.compile(r"\b(?:[Aa]rgument (\d+)|receiver) of ((?:\w+::)*\w+)\b")
constructed = re.compile(r"\b(\w+) receives (\w+)(?:\(…\)| \{ … \})(?: as argument (\d+))?")
saved = re.compile(r"\b(\w+) uses the mutable reference (?:prepared earlier )?from (\S+) for argument (\d+)\.")
producer = re.compile(r"\b(?:[Rr]esult of ((?:\w+::)*\w+\b!?)|((?:\w+::)*\w+!?)(?:’s)? result(?! of\b)\b)")
in_macro = re.compile(r"\ba call in (\w+!)(?:’s result)?")


def inputs(c):
    """Order actual subexpressions by their disjoint source spans.
    Compare against both the HIR argument table and MIR call slots.
    The token of the callee lies between receiver and arguments only
    in method syntax, including for a multiline call."""
    app = c.written
    args = c.block["arguments"]
    if (not app or app[-2]!=len(args) or app[-1] not in ("call","method")
            or c.function not in set(c.names()) or not c.block.get("method")):
        return
    source = [a for a in c.body.d.hir["argument"] if a[4:6]==app[4:6]]
    if len(source)!=len(args):
        return
    result = {}
    expansions = set()
    last = app[0]
    for slot,(arg,operand) in enumerate(zip(sorted(source),args,strict=True)):
        if arg[6]!=slot or not last<=arg[0]<arg[1]<=app[1]:
            return
        if operand["macros"]:
            exp, name = operand["macros"][-1]
            if (not name or exp in expansions or tuple(operand["callsite"])!=arg[:2]
                    or operand["span"]==operand["callsite"]):
                return
            expansions.add(exp)
        elif tuple(operand["span"])!=arg[:2]:
            return
        last=arg[1]
        before=arg[1]<=app[6]
        if before!=(app[-1]=="method" and slot==0) or not before and arg[0]<app[7]:
            return
        n=c.args.get(slot+1)
        if n is not None:
            result[n]=(None if before else slot if app[-1]=="method" else slot+1, arg)
    return result


def chain(b,n,seen):
    """Find producers of this exact operand, following only proven
    scratch definitions. Stop at the student's own place."""
    if n in seen:
        return
    seen.add(n)
    p=b.events[n]["place"]
    l=p["local"]
    if not b.scratch(l):
        yield n
        return
    j=only(b.defs[l])
    if (j is None or b.events[j]["place"]["projection"] or not b.reaches(j,n)
            or p["projection"] not in ([],["deref"])):
        return
    e=b.events[j]
    if e["k"]=="CallResult":
        source=call(b,j)
        if not source or source.result!=j:
            return
    elif (e["k"]!="Assignment" or e.get("op") not in ("Use","Ref","Aggregate")
          or e["op"]=="Use" and using(b,j) is None
          or e["op"]=="Ref" and not any(issue_store(b,q)==j for q in b.peers(e["at"],LEND))):
        return
    yield j
    for i in b.peers(e["at"],READS|LEND):
        yield from chain(b,i,seen)


def located(c,m,arg,path,sentence):
    """A move and a borrow start belong to the call. An end can
    instead name the earlier input whose reborrow just ended."""
    b=c.body
    if m.line!=m.end or m.role not in ("dot","call","fn","arrow"):
        return False
    if m.role=="fn" and (c.written[6:8] not in b.d.tokens.get(m.handle,())
                         or not {c.target(),c.function}.intersection(m.symbols)):
        return False
    if m.role in ("dot","call") and (m.endpoints!=(m.handle,None)
            or b.d.columns.get(m.handle)!=m.column):
        return False
    if m.role=="arrow" and not any(m.endpoints):
        return False
    if (m.line==c.written[8] or arg[2]<=m.line<=arg[3]):
        return routes(b.d,b.d.bodies[b.owner]).lane(m,c.written[:2])
    if not re.search(r"\bends?\b",sentence) or m.line<c.written[2]:
        return False
    for i in path:
        p=b.events[i]
        if p["k"] not in LEND:
            continue
        for j in b.kind["LoanEnd"]:
            e=b.events[j]
            if (e["loan"]!=p["loan"] or e["loan"] is None and
                    (e.get("issue")!=p["at"] or e.get("region")!=p.get("region"))
                    or e["place"]!=p["place"] or e.get("imaginary")
                    or b.rows[j]["lane"]!="normal"
                    or e["successor"] not in b.blocks[e["at"][0]]["targets"]):
                continue
            for point in (e["at"],e["successor"]):
                site=b.sites[loc(point)]
                if site["line"]==m.line and routes(b.d,b.d.bodies[b.owner]).lane(m,site["callsite"]):
                    return True
    return False


def passed_span(d,outer,inner):
    if outer==inner:
        return True
    # A complete block expression evaluates to its tail. Resolve
    # the nearest enclosing block, never a statement inside the block.
    return (inner in {v[:2] for v in d.hir["tail"]}
            and only(x[:2] for x in d.hir["block"] if outer[0]<=x[0]<inner[0]
                     and inner[1]<x[1]<=outer[1])==outer)


def reservation(c,n,path):
    """A reference prepared earlier and activated at this method, even
    if the variable used to obtain it has since been reassigned."""
    b=c.body
    r=only(b.events[j] for j in path if b.events[j]["k"]=="Reservation")
    if (not r or r["loan"] is None or r["store"]!=b.events[n]["place"]
            or b.events[n]["k"]!="Move"):
        return
    activation=only(b.events[j] for j in b.kind["Activation"] if b.events[j]["loan"]==r["loan"])
    if (not activation or activation["at"]!=b.events[n]["at"]
            or activation["place"]!=r["place"]):
        return
    loan=only(v for v in b.raw["loans"] if v["loan"]==r["loan"])
    if (loan and loan["activate"]==activation["at"] and
            all(loan[k]==r[k] for k in ("place","store","at","kind"))):
        return r["place"]


def receiver(c):
    """A named receiver, adjusted to &mut for this very method."""
    b=c.body
    n=c.args.get(1)
    arg=c.argument(0)
    if n is None or not arg or c.written[-1]!="method":
        return
    path=list(chain(b,n,set()))
    p=reservation(c,n,path)
    if (p and not p["projection"] and resolved_use(b,p["local"],list(arg[:2]),True)):
        return only(i for i in path if b.events[i]["k"]=="Reservation"
                    and issue_store(b,i) in path)


def end_carrier(c,m,recv,origin,carrier):
    """The far end of a later arrow needs its own witness. Require
    a real flow from the first receiver into an input of a subsequent
    method on this carrier. Both roots must have live borrows ending
    on the indicated edge. No inference about a callee's internals."""
    b=c.body
    initial=b.events[recv]["place"]
    for n in b.kind["LoanEnd"]:
        end=b.events[n]
        if (not continuous(b,origin,n) or b.rows[n]["lane"]!="normal"
                or not any(b.sites[loc(p)]["line"]==m.line and
                           routes(b.d,b.d.bodies[b.owner]).lane(m,b.sites[loc(p)]["callsite"])
                           for p in (end["at"],end["successor"]))):
            continue
        for j in b.peers(end["at"],"LoanEnd",dict(local=carrier,projection=[])):
            if b.events[j]["successor"]!=end["successor"]:
                continue
            last=only(i for i in b.kind["Borrow"] if continuous(b,i,j))
            if last is None or issue_store(b,last) is None:
                continue
            for r in b.kind["CallResult"]:
                later=call(b,r)
                if not later or not inputs(later):
                    continue
                fresh=receiver(later)
                if (fresh is None or b.events[fresh]["place"]!=b.events[last]["place"]
                        or not b.reaches(fresh,last)):
                    continue
                for pos,q in later.args.items():
                    if pos==1:
                        continue
                    path=list(chain(b,q,set()))
                    if any(b.events[i]["k"]=="Borrow" and b.events[i]["place"]==initial
                           and issue_store(b,i) in path and b.reaches(recv,i) for i in path):
                        return True
    return False


def arrow(c,m,n,path,sentence):
    """Return the only endpoint allowed to name the input."""
    b=c.body
    if len(m.endpoints)!=2 or len(m.symbols)!=2:
        return
    for side,h in enumerate(m.endpoints):
        labels={e.get("data-hash") for e in b.d.panel.iter()
                if e.get("data-rv-kind")=="header" and e.get("data-rv-var")==m.symbols[side]}
        if labels!=({h} if h else set()):
            return
    first,last=m.endpoints
    if not first or first==last:
        return
    left=b.binding(m,first)
    if not left or not column(b,left.local,m,0):
        return
    if not last:
        if (m.symbols[1] in {c.target(),c.function} and b.events[n]["k"]=="Move"
                and any(b.events[i]["k"]=="Move" and
                        b.events[i]["place"]==dict(local=left.local,projection=[]) for i in path)
                and all(b.events[i].get("op")=="Use" for i in path if i!=n)):
            return first
        return
    right=b.binding(m,last)
    recv=receiver(c)
    if not right or not column(b,right.local,m,1) or recv is None:
        return
    ending=bool(re.search(r"\bends?\b",sentence))
    src=right if ending else left
    origin=only(i for i in path if b.events[i]["k"]=="Borrow"
                and b.events[i]["place"]==dict(local=src.local,projection=[])
                and issue_store(b,i) in path)
    if origin is None:
        return
    if ending:
        if end_carrier(c,m,recv,origin,left.local):
            return last
    elif b.events[recv]["place"]["local"]==right.local:
        return first


indexed = re.compile(r"(?:Rust copies|Copy of) (.+) for argument ([0-9]+) of (\w+)\.")


def indexed_copy(c, m, n, arg, element):
    """The same binding can supply both a receiver and a copied value.
    Require the unique indexed Copy that produced this operand, even
    if the sentence elides the key. Never select by the printed number."""
    from rv3_arguments import sole
    from rv3_link_index import subscript
    from rv3_link_index_copies import selected
    from rv3_link_issuance import subject
    from rv3_link_patterns import path_to

    b = c.body
    stage = b.definition(n)
    if (stage is None or b.events[n]["k"] != "Move" or not b.events[n]["move_out"]
            or sole(b, stage) != n or not path_to(b, stage, n)
            or b.events[stage]["k"] != "Assignment" or not b.scratch(b.events[stage]["place"]["local"])
            or b.events[n]["place"] != b.events[stage]["place"]
            or b.events[n]["type"] != b.events[stage]["type"]):
        return False
    read = using(b, stage)
    if read is None or b.events[read]["k"] != "Copy":
        return False
    origin = only(b.defs[b.events[read]["place"]["local"]])
    if origin is None or b.events[origin]["k"] != "CallResult":
        return False
    q = subscript(b, origin)
    if (not q or q.mutable or q.op[:2] != arg[:2] or not path_to(b, origin, read)
            or selected(b, q) != (stage, read, b.events[n]["place"]["local"])
            or not subject(b, q.loan, m, roles=("dot", "call"))):
        return False
    return element in {q.text, b.root(b.events[q.loan]["place"]["local"]) + "[…]", "the selected value"}


def tied(c,m,n,arg,build,via,sentence):
    b=c.body
    path=list(chain(b,n,set()))
    if not located(c,m,arg,path,sentence):
        return False
    copied = indexed.fullmatch(sentence)
    if copied and not build and not via:
        return indexed_copy(c, m, n, arg, copied[1])
    endpoints=m.endpoints
    if m.role=="arrow":
        match=arrow(c,m,n,path,sentence)
        if not match:
            return False
        endpoints=(match,)
    if build:
        j=b.definition(n)
        return (j is not None and j in path and not b.site(j)["macros"]
                and passed_span(b.d,arg[:2],tuple(b.site(j)["span"]))
                and b.events[j].get("op")=="Aggregate"
                and (b.events[j].get("aggregate") or {}).get("name")==build)
    if via:
        j=b.definition(n)
        if j is None or j not in path or b.events[j]["k"]!="CallResult":
            return False
        inner=call(b,j)
        if not inner:
            return False
        if via.endswith("!"):
            operand=c.block["arguments"][arg[6]]
            if (not operand["macros"] or not inner.site["macros"]
                    or operand["macros"][-1]!=inner.site["macros"][-1]
                    or tuple(inner.site["callsite"])!=arg[:2]
                    or via not in set(result_names(b,inner))):
                return False
        elif (not inner.written or not passed_span(b.d,arg[:2],inner.written[:2])
                or via not in set(inner.names())):
            return False
        if m.role=="fn":
            return c.target() in m.symbols or c.function in m.symbols
    earlier=saved.search(sentence)
    for handle in endpoints:
        key=b.binding(m,handle)
        at=m
        if m.role=="call" and m.binding is None:
            # A repeated axis can have a physical dot and a method
            # glyph at one point. Require the resolved participant
            # on that exact dot and the same two captions and links.
            dot=getattr(b.d,"method_overlays",{}).get(m.id)
            if (dot and dot.role=="dot" and dot.handle==handle==m.handle
                    and (not key or key==dot.binding)
                    and dot.words==m.words and dot.symbols==m.symbols
                    and dot.endpoints==m.endpoints and dot.column==m.column
                    and (dot.line,dot.end,dot.lane)==(m.line,m.end,m.lane)):
                key=b.binding(dot,handle)
                at=dot
        if key and not re.search(r"(?<!\w)"+re.escape(key.name)+r"(?!\w)",sentence):
            continue
        if not key or key.local not in {b.events[j]["place"]["local"] for j in path
                                        if b.events[j]["k"] in READS|LEND}:
            continue
        if m.role in ("dot","call") and (at.binding!=key or m.handle!=handle
                or b.d.columns.get(handle)!=m.column
                or not re.search(r"(?<!\w)"+re.escape(m.column)+r"(?!\w)",sentence)):
            continue
        if earlier:
            source=reservation(c,n,path)
            if (not source or source["local"]!=key.local
                    or source["projection"]!=["deref"] or earlier[2]!="*"+m.column):
                continue
        if any(u[4:7]==(b.owner,key.start,key.stop) and arg[0]<=u[0]<u[1]<=arg[1]
               for u in b.d.hir["use"]):
            return True
    return False


def mentions(m,style):
    for sentence in re.split(r"(?<=\.)\s+|\n+",m.words[style]):
        for token in position.finditer(sentence):
            macro=in_macro.search(sentence[:token.start()])
            via=producer.search(sentence[:token.start()])
            yield (token[2].split("::")[-1], int(token[1]) if token[1] else None,
                   None, macro[1] if macro else (via[1] or via[2]) if via else None,sentence)
        for token in constructed.finditer(sentence):
            yield (token[1],int(token[3]) if token[3] else None,token[2],None,sentence)
        for token in saved.finditer(sentence):
            yield (token[1],int(token[3]),None,None,sentence)


def repeated_copies(m, sentence, proved, candidates):
    """Two index expressions may even have the same spelling. Require
    a single normal order of their separate copies, and the complete
    list of written positions in that order in both styles."""
    from rv3_link_patterns import path_to

    match = indexed.fullmatch(sentence)
    if (not match or len(proved) < 2 or len({p[0] for p in proved}) != 1
            or any(p[3] is None for p in proved)):
        return False
    b = next(c.body for c in candidates if c.body.body == proved[0][0])
    copies = [(b.definition(n), pos) for _, _, n, pos, _ in proved]
    if any(i is None for i, _ in copies):
        return False
    order = sorted(copies, key=lambda pair: sum(path_to(b, j, pair[0]) for j, _ in copies))
    if not all(path_to(b, left[0], right[0]) and not path_to(b, right[0], left[0])
               for left, right in zip(order, order[1:])):
        return False
    for style in range(2):
        slots = [int(term[2]) for _, _, _, _, text in mentions(m, style)
                 if (term := indexed.fullmatch(text)) and (term[1], term[3]) == (match[1], match[3])]
        if slots != [pos for _, pos in order]:
            return False
    return True


def joint_results(pending,m,style,name,via,proved):
    """Repeated results of the same function. Require the complete
    ordered list on one call, or one identical assertion per call
    if *every* candidate has the same argument number. Never assign
    these to individual occurrences in the completeness ledger."""
    if not via or m.role!="fn" or len(proved)<2 or any(q[3] is None for q in proved):
        return False
    calls={q[:2] for q in proved}
    slots=sorted(q[3] for q in proved)
    group=[(k,v) for k,s,(f,v,t,g,_) in pending
           if s==style and (f,t,g)==(name,None,via) and
           (m.role,m.line,m.handle,m.symbols,m.lane)==(k.role,k.line,k.handle,k.symbols,k.lane)]
    if len(calls)==1:
        return (len(set(slots))==len(slots)
                and [v for k,v in group if k.id==m.id]==slots)
    return (len(calls)==len(proved)==len(group)==len({k.id for k,_ in group})
            and len({q[0] for q in proved})==len({q[3:] for q in proved})==1
            and [v for _,v in group]==slots)


def expanded(c,m,via):
    """Method and producer generated by the same macro. Their HIR
    call sites collapse to the invocation. Require each unique HIR
    argument slot and the original nested spans in the raw export."""
    b=c.body
    if (not via or not c.site["macros"] or c.written or not c.block.get("method")
            or m.role!="fn" or m.symbols!=(via,"") or m.endpoints!=(None,None)
            or m.line!=m.end or m.line!=c.site["line"] or via!=c.site["macros"][-1][1]+"!"):
        return
    source=tuple(c.site["callsite"])
    if (not any(source[0]<=a<z<=source[1] and b.d.source[a:z].decode()==via
                for a,z in b.d.tokens.get(m.handle,()))
            or not routes(b.d,b.d.bodies[b.owner]).lane(m,source)):
        return
    def application(call,kind):
        args=call.block["arguments"]
        app=only(a for a in b.d.hir["application"] if a[4]==b.owner and a[:2]==a[6:8]==source
                 and a[-2:]==(len(args),kind))
        if not app:
            return
        slots=sorted((r[6],r[:2]) for r in b.d.hir["argument"] if r[4:6]==app[4:6])
        if slots!=[(k,tuple(op["callsite"])) for k,op in enumerate(args)]:
            return
        return app
    app=application(c,"method")
    if not app:
        return
    for pos,n in c.args.items():
        j=b.definition(n)
        if (pos<=1 or j is None or b.events[n]["k"]!="Move"
                or b.events[j]["k"]!="CallResult"):
            continue
        inner=call(b,j)
        op=c.block["arguments"][pos-1]
        start,stop=c.site["span"]
        if (not inner or inner.written or inner.block.get("method") or not application(inner,"call")
                or not inner.site["macros"]==op["macros"]==c.site["macros"]
                or not inner.site["callsite"]==op["callsite"]==c.site["callsite"]
                or inner.site["span"]!=op["span"]
                or not start<op["span"][0]<op["span"][1]<stop):
            continue
        yield (b.body,c.result,n,pos-1,app[-2])


def inspect(d):
    pending=[(m,style,term) for m in d.marks if m.hit
             for style in range(2) for term in mentions(m,style)]
    if not pending:
        return
    methods=defaultdict(list)
    named={d.source[a[6]:a[7]].decode() for a in d.hir["application"] if a[-1]=="method"}
    other=defaultdict(list)
    for raw in d.bodies.values():
        b=Body(d,raw,[])
        for n in b.kind["CallResult"]:
            k=b.events[n]["at"][0]
            if b.blocks[k].get("method"):
                named.add(b.blocks[k]["callee"].split("::")[-1])
            c=call(b,n)
            if not c:
                continue
            if c.block.get("method"):
                methods[c.function].append(c)
            elif c.written and c.written[-1]=="call":
                other[c.function].append(c)
    for m,style,(name,word,build,via,sentence) in pending:
        if in_macro.search(sentence) and not any(
                slot==word for c in methods[name] for _,_,_,slot,_ in expanded(c,m,via)):
            d.flag(m,"expanded method input",[name,word,via],style)
            continue
        if name not in named:
            # A simultaneous edit of both styles can remove the method
            # name entirely. If no such ordinary call exists, look up
            # the receiving call by the actual operand and carrier.
            if not other[name]:
                bound={c.function for group in methods.values() for c in group
                       for n,(_,arg) in (inputs(c) or {}).items()
                       if tied(c,m,n,arg,build,via,sentence)}
                bound.update(c.function for group in methods.values() for c in group if any(expanded(c,m,via)))
                if bound:
                    d.flag(m,"method input callee",[name,sorted(bound)],style)
            continue
        candidates=methods[name]
        here=[c for c in candidates if c.written and c.written[2]<=m.line<=c.written[3]]
        ordinary=[c for c in other[name] if c.written[2]<=m.line<=c.written[3]]
        if not here and ordinary:
            # A plain call to std::mem::replace is independent of
            # Option::replace. Two spellings of the very same method
            # have to agree on the method declaration.
            if any(a.block["callee"]==b.block["callee"] for a in ordinary for b in candidates):
                d.flag(m,"inconsistent method declaration",[name],style)
            continue
        if not any(term[0]==name for term in mentions(m,1-style)):
            d.flag(m,"different method input in other style",[name],1-style)
        proved=[]
        for c in here or candidates:
            proved.extend(expanded(c,m,via))
            actual=inputs(c)
            if not actual:
                continue
            for n,(slot,arg) in actual.items():
                if tied(c,m,n,arg,build,via,sentence):
                    proved.append((c.body.body,c.result,n,slot,c.written[-2]))
        match=only(proved)
        if repeated_copies(m, sentence, proved, candidates):
            d.stats["ordered copies from indexing"] += 1
        elif joint_results(pending,m,style,name,via,proved):
            d.stats["joint method results"]+=1
        elif (not match or (match[3]!=word and
                not (build and word is None and match[3:]==(1,2)))):
            d.flag(m,"method input position",[name,word,build,via,proved],style)
            continue
        d.stats["checked method input"]+=1
