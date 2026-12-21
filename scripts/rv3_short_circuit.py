"""Check named results of short-circuit tests from the two pointer texts.

Recover the right operand, its exact comparison assignment and one
selected Boolean edge. Require a selected operation on the mark's row
or a loan ending on the selected edge itself.
"""
from collections import Counter, defaultdict
import re

from rv3_calls import call
from rv3_contact import column
from rv3_departures import routes
from rv3_inventory import loc
from rv3_observe import Body, only, pointer_targets, statement
from rv3_paths import backward, direct_outcome, fits, outcomes, spelling, written_row
from rv3_scope_exits import forced
from rv3_words import clauses


result = re.compile(r"When \((.+)\)(?: on L(\d+))? evaluates to (true|false), ")
returned = re.compile(r"When (.+\))(?: on L(\d+))? returns (true|false), ")
pair = re.compile(r"When (\w+ is (?:true|false)) and (.+), ")
comparison = re.compile(r"(.+) (?:==|!=|<=|>=|<|>) (.+)")
operator = dict(Lt="<",Gt=">",Ge=">=",Le="<=",Eq="==",Ne="!=")


def claims(m, s):
    for prefix, text in map(statement, clauses(m.words[s])):
        # A call result on the selected edge can be unused. Explain
        # also states that the call must return. Compare the outer
        # Boolean test in both styles and keep the result clause
        # attached to this specific destination.
        if (not s and m.role == "dot" and m.binding and prefix.endswith("if the call returns, ")
                and text == f"the function never uses the reference it puts in {m.binding.name}."):
            outer = prefix.removesuffix("if the call returns, ")
            if returned.fullmatch(outer):
                yield outer, text
                continue
        if "evaluates to " in prefix or returned.fullmatch(prefix):
            yield prefix, text
        elif (parts:=pair.fullmatch(prefix)) and comparison.fullmatch(parts[2]):
            yield prefix, text


def in_lane(b, m, paths, anchor, case, end):
    if paths.lane(m,anchor):
        return True
    # A later operand in a chain may be on the condition line.
    # Resolve it inside this very HIR condition. The false edge
    # can instead end a binding at the shared closing brace.
    _,val,k,_,_=case
    a,z=anchor
    x,y=b.sites[loc(b.blocks[k]["end"])]["span"]
    if not m.lane or not paths.lane(m,None):
        return False
    for label in m.lane.split("/"):
        leg=paths.scopes.get(label)
        if not leg:
            return False
        if leg[0]<=a<z<=leg[1]:
            continue
        if not leg[8]<=x<y<=leg[9]:
            return False
        if leg[12]=="if" and leg[8]<=a<z<=leg[9] and a>=y:
            continue
        if (not val and end and leg[12]=="else" and m.line==leg[2]
                and any(s[4:10]==leg[4:10] and s[12]=="if" and s[1]==z
                        for s in paths.scopes.values())):
            continue
        return False
    return True


def at_join(b, m, i, case, word):
    # A partial move can be explained at the join of the enclosing
    # match. Require this guard and this move within the same match.
    if not m.binding or m.role!="dot" or not word.startswith(("moving ", "the ")):
        return False
    e=b.events[i]
    if e["k"]!="Move" or not e.get("move_out") or e["place"]["local"]!=m.binding.local:
        return False
    a,z=b.site(i)["callsite"]
    x,y=b.sites[loc(b.blocks[case[2]]["end"])]["span"]
    return any(lo<=x<y<=hi and lo<=a<z<=hi and last==m.line
        and any(g[4]==b.body and lo<=g[0]<=x<y<=g[1]<=hi for g in b.d.hir["guard"])
        for lo,hi,_,last in b.d.hir["match"])


def at_else(b, m, i, case):
    # An end on a false edge inside the condition can be drawn at
    # the entry of this else lane, past the skipped body.
    e=b.events[i]
    _,val,k,leg,_=case
    if (val or m.role!="dot" or not m.binding or not m.lane
            or e["k"]!="LoanEnd" or e.get("loan") is None
            or e["place"]["local"]!=m.binding.local or e["at"]!=b.blocks[k]["end"]
            or e.get("successor")!=[leg,0]):
        return False
    target=routes(b.d,b.raw).scopes.get(m.lane.split("/")[-1])
    x,y=b.sites[loc(e["at"])]["span"]
    if not target or target[12]!="else" or target[2]!=m.line or not target[8]<=x<y<=target[9]:
        return False
    # Walk outwards when a failed comparison skips a further
    # operand. The condition must own the entire nested expression.
    return owns_test(b,target,(x,y)) and paths_match(b,target,leg)


def owns_test(b, target, inside, *, conjunction=False):
    seen=set()
    while inside!=target[8:10]:
        if inside in seen:
            return False
        seen.add(inside)
        parents={h[:2] for h in b.d.hir["operation"] if h[4]==b.body and h[-1]=="binary"
                 and inside in (h[6:8],h[10:12]) and target[8]<=h[0]<h[1]<=target[9]
                 and (not conjunction or b.d.source[h[7]:h[10]].strip()==b"&&")}
        if len(parents)!=1:
            return False
        inside,=parents
    return True


def paths_match(b, target, leg, *, pattern=False):
    # No intervening decision may move the effect to a different arm.
    visited=set()
    while leg not in visited:
        visited.add(leg)
        for j in range(b.blocks[leg]["end"][1]+1):
            a,z=b.sites[loc([leg,j])]["callsite"]
            if pattern:
                if j==b.blocks[leg]["end"][1] and tuple(target)==(a,z):
                    return True
                continue
            if target[0]<=a<z<=target[1]:
                return True
        succ=[k for k,j in b.blocks[leg]["targets"] if not j and not b.blocks[k]["cleanup"]]
        if len(succ)!=1:
            return False
        leg=succ[0]
    return False


def at_break(b, m, case, drop):
    """A break writes the loop result, then reaches a shared drop."""
    _,_,split,leg,_=case
    for n in b.kind["Assignment"]:
        op=b.events[n]
        k=op["at"][0]
        if (op["place"]["projection"] or b.rows[n]["lane"]!="normal" or
                backward(b,k,split)!=leg or not forced(b,leg,k) or not forced(b,k,drop)):
            continue
        for x,y,line,_,owner,_,dest,kind in b.d.hir["jump"]:
            if (owner==b.body and kind=="break" and line==m.line
                    and tuple(b.site(n)["span"])==(x,y)
                    and any(q[4:6]==(owner,dest) and q[0]<=x<y<=q[1] for q in b.d.hir["cycle"])
                    and routes(b.d,b.raw).lane(m,(x,y))):
                return True
    return False


def shared_origin(b,m,case,word):
    """A shared name may lack a HIR token on a brace or in a macro.
    Resolve it through the selected raw effect on one declared local."""
    if b.d.chosen.get(m.handle) or len(b.d.declared.get(m.handle,()))<2:
        return
    _,_,split,leg,_=case
    kinds=()
    if word.startswith((m.column+" leaves scope.",m.column+" goes out of scope.")):
        kinds=("ScopeEnd",)
    elif "borrows " + m.column in word:
        kinds=("Borrow",)
    elif "borrow of " + m.column + " ends" in word:
        kinds=("LoanEnd",)
    hits=set()
    for binding in b.d.declared[m.handle]:
        if (binding.body!=b.body or binding.name!=m.column or b.root(binding.local)!=binding.name
                or not any(q["source"]["callsite"]==[binding.start,binding.stop] for q in b.v[binding.local]["names"])):
            continue
        for i,e in enumerate(b.events):
            if (e["k"] in kinds and e["place"]["local"]==binding.local
                    and b.rows[i]["lane"]=="normal" and written_row(b,i)==m.line
                    and backward(b,e["at"][0],split)==leg and forced(b,leg,e["at"][0])):
                hits.add(binding)
    if len(hits)==1:
        return next(iter(hits))


def on_failed_edge(b, m, paths, case, word):
    """One dot can be at a branch entrance, outside the arm's
    statements. Follow the actual false edge to an implicit else
    or to the next match pattern. Require the stroke at this dot,
    an effect for this operand on this very edge and the enclosing
    HIR scopes, including any surrounding branches."""
    kind,val,k,dest,_=case
    if (kind!="bool" or val or not m.binding or m.role!="dot" or not m.lane
            or b.d.stroke_lanes.get(m.id)!=m.lane or m.symbols!=(m.column,"")):
        return False
    split=b.blocks[k]["end"]
    x,y=b.sites[loc(split)]["span"]
    def exact(i):
        e=b.events[i]
        if (e["at"]!=split or e.get("successor")!=[dest,0] or e.get("imaginary")
                or b.rows[i]["lane"]!="normal" or written_row(b,i)!=m.line
                or e["place"]["local"]!=m.binding.local):
            return False
        suffix=[]
        for f in e["place"]["projection"]:
            if not isinstance(f,dict) or set(f)!={"field"}:
                return False
            suffix.append(str(f["field"]))
        if ".".join([m.binding.name]+suffix)!=m.column:
            return False
        if e["k"]=="LoanEnd":
            return e.get("loan") is not None and word.startswith(
                ("the immutable borrow of "+m.column+" ends", "the mutable borrow of "+m.column+" ends"))
        return e["k"]=="CallerBoundary" and word.startswith((
            "no further direct use of "+m.column+".",
            "no further direct use of the reference parameter "+m.column+" "))
    if not any(exact(i) for kind in ("LoanEnd","CallerBoundary") for i in b.kind[kind]):
        return False
    *outer,label=m.lane.split("/")
    if any(not (parent:=paths.scopes.get(s)) or not parent[0]<=x<y<=parent[1]
           for s in outer):
        return False
    if label not in paths.scopes:
        raw,sep,slot=label.partition(".")
        arm=paths.scopes.get(raw+".0")
        return bool(sep and slot=="1" and arm and arm[12]=="if" and arm[4:8] in b.d.hir["if"]
                    and arm[1]==arm[5] and arm[8]<=x<y<=arm[9] and arm[10]<=m.line<=arm[11]
                    and arm[8:10]!=(x,y) and owns_test(b,arm,(x,y),conjunction=True))
    arm=paths.scopes[label]
    guard=only(g for g in b.d.hir["guard"] if g[4]==b.body and g[0]<=x<y<=g[1]
               and g[2]<=m.line<=g[3] and f"{g[5]}.{g[6]+1}"==label)
    if not guard or arm[12]!="match":
        return False
    prev=paths.scopes.get(f"{guard[5]}.{guard[6]}")
    # The pattern itself can take several switches (e.g. a range).
    # Validate each Boolean result feeding one of those switches.
    for n in b.kind["Assignment"]:
        event=b.events[n]
        block,index=event["at"]
        sw=b.blocks[block]
        a,z=b.site(n)["span"]
        if (sw.get("switch") and sw["end"]==[block,index+1]
                and event.get("type")=="bool" and guard[7]<=a<z<=guard[8]
                and sw.get("tested")!=event["place"]):
            return False
    return bool(prev and prev[4:8]==arm[4:8] and prev[8:10]==guard[7:9]
                and paths_match(b,arm[8:10],dest,pattern=True))


def selected(b, m, case, word):
    _,_,split,leg,_ = case
    if (m.role not in ("dot","call","arrow","fn") or m.line!=m.end
            or m.binding and m.binding.body != b.body or not b.d.on_branch(m)
            or not any(lo<=m.line<=hi and owner==b.body for _,_,lo,hi,owner in b.d.hir["body"])):
        return False
    bound=m.binding
    if m.role=="dot":
        if m.endpoints != (m.handle,None) or b.d.columns.get(m.handle)!=m.column:
            return False
        if not m.binding:
            bound=shared_origin(b,m,case,word)
            if not bound and not m.column.startswith("(temporary"):
                return False
        elif not (column(b,m.binding.local,m,field=True)
                  or m.binding in b.d.declared[m.handle] and b.root(m.binding.local)==m.binding.name):
            return False
    if m.role in ("arrow","fn"):
        for h,symbol in zip(m.endpoints, m.symbols, strict=True):
            if h is not None and (h not in b.d.columns
                    or h in b.d.chosen and b.d.chosen[h].body!=b.body):
                return False
            if h is None and symbol not in ("caller","return","") and not any(
                    sw.get("callee") and sw["callee"].split("::")[-1]==symbol.split("::")[-1]
                    and b.sites[loc(sw["end"])]["line"]==m.line for sw in b.blocks):
                return False
    paths=routes(b.d,b.raw)
    if m.id in b.d.stroke_lanes and m.lane!=b.d.stroke_lanes[m.id]:
        return False
    if not paths.lane(m,None):
        return on_failed_edge(b,m,paths,case,word)
    # A loan released at a short-circuited guard test can be on
    # the pattern's own lane before the arm body is entered.
    x,y=b.sites[loc(b.blocks[split]["end"])]["span"]
    if m.lane and any(h[4]==b.body and h[0]<=x<y<=h[1] for h in b.d.hir["guard"]):
        if not any(h[4]==b.body and h[0]<=x<y<=h[1] and f"{h[5]}.{h[6]}" in m.lane.split("/")
                   for h in b.d.hir["guard"]):
            return False
    end = bound and word.startswith((m.column+" leaves scope.",m.column+" goes out of scope."))
    for i,e in enumerate(b.events):
        if b.rows[i]["lane"]!="normal":
            continue
        if end and (e["place"]["local"]!=bound.local or e["k"] not in ("ScopeEnd","DropSite")):
            continue
        # A return and a fall-through end can share the span of
        # one closing brace. A plain scope sentence there cannot
        # stand in for the end reached only by a different return.
        if end and all(q and q.line!=m.line for q in paths.origins(e["at"])):
            continue
        k=e["at"][0]
        if written_row(b,i)!=m.line and not at_join(b,m,i,case,word) and not at_else(b,m,i,case):
            if end and at_break(b,m,case,k):
                return True
            if end and any(q and q.line==m.line and paths.lane(m,q.span)
                    and backward(b,q.write[0],split)==leg and forced(b,leg,q.write[0])
                    and forced(b,q.write[0],k) for q in paths.origins(e["at"])):
                return True
            continue
        if k==split and e.get("successor")==[leg,0] and e["at"]==b.blocks[k]["end"]:
            return True
        if (backward(b,k,split)==leg and forced(b,leg,k)
                and in_lane(b,m,paths,b.site(i)["callsite"],case,end)):
            return True
    return False


def first(b,prior,test):
    for t in outcomes(b,test):
        if not forced(b,t[3],test):
            continue
        if fits(b,prior,t):
            return True
        if t[0]=="bool":
            src=b.blocks[t[2]]["tested"]
            name=b.root(src["local"])
            if (not src["projection"] and name and b.v[src["local"]]["ty"]=="bool"
                    and prior==f"{name} is {str(t[1]).lower()}"):
                return True
    return False


def located(b, text, sites, span, line):
    matches={a[:2] for a in sites if b.d.source[slice(*a[:2])].decode()==text
             and (not line or b.d.physical.get(int(line))==a[2])}
    return matches=={span}


def condition_call(b, choice, prefix):
    match=returned.fullmatch(prefix)
    if not match or choice[0]!="bool" or str(choice[1]).lower()!=match[3]:
        return False
    k=choice[2]
    test=b.blocks[k]
    slot=test["tested"]
    span=tuple(b.sites[loc(test["end"])]["span"])
    n=only(i for i in b.defs[slot["local"]] if b.events[i]["place"]==slot)
    if n is None or slot["projection"] or b.v[slot["local"]]["ty"]!="bool":
        return False
    result=b.events[n]
    c=call(b,n)
    if (not c or not c.written or result["type"]!="bool" or result["k"]!="CallResult"
            or c.written[:2]!=span or tuple(b.site(n)["span"])!=span
            or c.function not in set(c.names()) or c.block.get("call_source")!="Normal"
            or result["successor"]!=test["end"] or test["end"]!=[k,0]
            or b.pred[k,0]!={tuple(result["at"])}):
        return False
    tests={h[11:13] for h in b.d.hir["leg"] if h[4]==b.body and h[-1]=="if"}
    sites=[a for a in b.d.hir["application"] if a[4]==b.body and a[:2] in tests]
    return located(b,match[1],sites,span,match[2])


def nested_test(b, m, prior, term, word):
    """A Boolean, an integer match, then a method on the chosen arm.
    Read each edge in order. In particular the comparison must belong
    to the intervening switch, not be part of a longer expression
    guessed from its text.
    """
    middle, sep, last = term.partition(" and ")
    if not sep or not comparison.fullmatch(middle) or not last.endswith(")"):
        return
    for k, sw in enumerate(b.blocks):
        if not sw.get("switch") or not sw.get("tested") or not sw["real"] or sw["cleanup"]:
            continue
        for dest, offset in sw["targets"]:
            choice = direct_outcome(b, k, dest)
            if (offset or not choice or choice[:2] != ("bool", True)
                    or not condition_call(b, choice, f"When {last} returns true, ")):
                continue
            matches = [case for case in outcomes(b, k) if case[0] == "test" and fits(b, middle, case)
                       and forced(b, case[3], k)]
            if len(matches) != 1:
                continue
            split = matches[0][2]
            outer = [c for c in outcomes(b, split) if c[0] == "bool"
                     and fits(b, prior, c) and forced(b, c[3], split)]
            if len(outer) == 1 and selected(b, m, choice, word):
                yield b.body, k, dest


def candidates(b, m, prefix, word):
    if " or " in prefix and returned.fullmatch(prefix):
        from rv3_passes import failed_tests
        yield from failed_tests(b, m, prefix, word)
        return
    predicate=returned.fullmatch(prefix)
    compare=result.fullmatch(prefix)
    if predicate:
        term,prior=None,None
    elif compare:
        term,prior=f"({compare[1]}) evaluates to {compare[3]}",None
    elif a:=pair.fullmatch(prefix):
        term,prior=a[2],a[1]
        yield from nested_test(b, m, prior, term, word)
    else:
        return
    for k,sw in enumerate(b.blocks):
        if not sw.get("switch") or not sw.get("tested") or not sw["real"] or sw["cleanup"]:
            continue
        if predicate:
            for dest,j in sw["targets"]:
                choice=direct_outcome(b,k,dest)
                if not j and choice and condition_call(b,choice,prefix) and selected(b,m,choice,word):
                    yield b.body,k,dest
            continue
        if prior and not first(b,prior,k):
            continue
        # A constant match pattern may use a direct integral
        # switch without first computing a temporary Boolean.
        if prior:
            for dest,j in sw["targets"]:
                case=direct_outcome(b,k,dest)
                if not j and case and case[0]=="test" and fits(b,term,case) and selected(b,m,case,word):
                    yield b.body,k,dest
        expr = spelling(b,k)
        if not expr or expr not in term or not comparison.fullmatch(expr):
            continue
        span=tuple(b.sites[loc(sw["end"])]["span"])
        binary=[h for h in b.d.hir["operation"] if h[4]==b.body and h[-1]=="binary"]
        if not any(h[:2]==span for h in binary):
            continue
        if compare and (not located(b,compare[1],binary,span,compare[2]) or
                not any(h[10:12]==span and b.d.source[h[7]:h[10]].strip() in (b"&&",b"||")
                        for h in binary)):
            continue
        slot=sw["tested"]
        ids=[i for i in b.defs[slot["local"]] if b.events[i]["place"]==slot]
        if len(ids)!=1 or slot["projection"]:
            continue
        op=b.events[ids[0]]
        token=operator.get(op.get("operator"))
        if (not token or f" {token} " not in expr or op["op"]!="Operator"
                or op["at"]!=[k,sw["end"][1]-1] or op["type"]!="bool"
                or tuple(b.site(ids[0])["span"])!=span):
            continue
        for dest,j in sw["targets"]:
            case=direct_outcome(b,k,dest)
            if not j and case and case[0]=="bool" and fits(b,term,case) and selected(b,m,case,word):
                yield b.body,k,dest


def call_heading(d, m, binding, sentence):
    prefix,body=statement(sentence)
    match=returned.fullmatch(prefix)
    if match and match[2]:
        b=Body(d,d.bodies[binding.body],list(pointer_targets(d)))
        if only(candidates(b,m,prefix,body)):
            d.stats["exit with checked predicate line"]+=1
            return body
    return sentence


def guard_test(d):
    # An individual comparison may be skipped by the first operand
    # of a guard. A caption naming just that comparison is material:
    # it can attribute a move to an arm the reader never entered.
    guards={(a,z,owner) for a,z,_,_,owner,*_ in d.hir["guard"]}
    for h in d.hir["operation"]:
        if (h[-1]=="binary" and (h[0],h[1],h[4]) in guards
                and d.source[h[7]:h[10]].strip() in (b"&&",b"||")):
            right=d.source[h[10]:h[11]].decode()
            if comparison.fullmatch(right):
                yield h[4], h[6:8], h[10:12], right


def shortened(b, m, p, word, guard):
    body,left,right,text=guard
    if body!=b.body:
        return False
    for k,sw in enumerate(b.blocks):
        if (not sw.get("tested") or not sw.get("switch") or not sw["real"] or sw["cleanup"]
                or tuple(b.sites[loc(sw["end"])]["span"])!=right):
            continue
        prior=[t for t in outcomes(b,k) if t[0]=="bool" and forced(b,t[3],k)
               and tuple(b.sites[loc(b.blocks[t[2]]["end"])]["span"])==left]
        if len(prior)!=1:
            continue
        for dest,j in sw["targets"]:
            case=direct_outcome(b,k,dest)
            if not j and case and case[0]=="bool" and selected(b,m,case,word):
                return True
    return False


def inspect(d):
    todo = [(m,s,p,word) for m in d.marks if m.hit for s in [0,1]
            if any(t in m.words[s] for t in ("evaluates to"," and "," returns false"," returns true"))
            for p,word in claims(m,s)]
    missing=[]
    for guard in guard_test(d):
        text=guard[3]
        labels={f"When {text}, ",f"When ({text}) is false, ",
                *(f"When ({text}) evaluates to {t}, " for t in ("true","false"))}
        missing.extend((m,s,p,word,guard) for m in d.marks if m.hit for s in [0,1]
            if text in m.words[s] for p,word in map(statement,clauses(m.words[s])) if p in labels)
    if not todo and not missing:
        return
    targets=list(pointer_targets(d))
    bodies=[Body(d,raw,targets) for raw in d.bodies.values()]
    for m,s,p,word,guard in missing:
        if any(shortened(b,m,p,word,guard) for b in bodies):
            d.flag(m,"omitted guard test",[p,word,guard[:3]],s)
    receipts=[]
    uses=defaultdict(Counter)
    for m,s,p,word in todo:
        found = [edge for b in bodies for edge in candidates(b,m,p,word)]
        if len(found)!=1:
            d.flag(m,"short-circuit result",[p,word,str(found)],s)
            continue
        receipts.append((m.id,s,p,"test",*found[0],word))
        uses[m.id][s,found[0],p]+=1
        d.stats["short-circuit test"]+=1
    for m,s,p,word in todo:
        seen=uses[m.id]
        for (mode,edge,caption),n in seen.items():
            if (mode,caption)==(s,p) and seen[1-s,edge,p]!=n:
                d.flag(m,"test result differs between styles",[p,word,str(edge)],1-s)
    return receipts
