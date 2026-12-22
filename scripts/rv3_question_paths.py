"""Recover the particular ? whose outcome a pointer caption names.

Only use HIR, raw normal edges and operands, code tokens and viewer
observations. In particular the producer's arm, route, cue, records
and certificate offsets are not inputs.
"""
from bisect import bisect_right
from collections import Counter, defaultdict
from dataclasses import dataclass, replace
import re

from rv3_calls import call
from rv3_contact import column, resolved_use
from rv3_departures import routes
from rv3_inventory import loc
from rv3_observe import Body, only, pointer_targets, statement
from rv3_paths import backward, direct_outcome, outcomes, written_row
from rv3_scope_exits import forced
from rv3_transfers import using, noncopy
from rv3_words import clauses


@dataclass(frozen=True)
class Branch:
    call: int
    split: int
    leg: int
    success: bool
    span: tuple
    row: int


local = re.compile(r"When ([\w.:*()?&<>, \x22]{0,40}[\w)?]\?(?: on L\d+)?) (succeeds|fails), ")
counts = ("one", "two", "three", "four", "five")
success = re.compile(r"After (two|three|four|five) \? operations succeed, ")
failure = re.compile(r"When (two|three|four) \? operations succeed and the next fails, ")


def decode(b, case):
    """Resolve the result slot, its sole test and both switch legs."""
    from rv3_link_branch_ends import decision
    kind, val, k, to, disc = case
    if kind != "variant" or val not in ("Continue", "Break"):
        return
    checked = decision(b, k, to)
    if not checked or checked[0] != case:
        return
    read, j = checked[1]
    op = b.events[j]
    src = op["input"]
    if (disc != j or op["k"] != "Assignment" or src["projection"]
            or sorted((v["name"],v["tag"],v["index"],v["arity"]) for v in op["variants"])
            != [("Break","1",1,1), ("Continue","0",0,1)]):
        return
    switch = b.blocks[k]
    disp = dict(switch["switch"])
    if (len(switch["switch"]) != len(disp) or set(disp) != {"0","1"} or disp["0"] == disp["1"]
            or any([target,0] not in switch["targets"] or target in switch.get("invalid", ())
                   or b.blocks[target]["cleanup"] for target in disp.values())):
        return
    l = src["local"]
    q = only(b.defs[l])
    if q is None or not b.scratch(l) or not b.reaches(q,j):
        return
    result = b.events[q]
    c = call(b,q)
    if (not c or c.result != q or c.block.get("lang") != "TryBranch"
            or c.block["callee"] != "std::ops::Try::branch" or not c.block["method"]
            or result["place"] != src or result["fields"] or set(c.args) != {1}
            or result["arity"] != 1 or result["successor"] != [k,0]
            or not result["type"].startswith("std::ops::ControlFlow<")
            or op["at"][0] != k or op["at"][1] >= switch["end"][1]):
        return
    site = c.site
    if any(b.site(n)["span"] != site["span"] or b.site(n)["callsite"] != site["span"]
           or "Desugaring(QuestionMark)" not in b.site(n)["lowering"] or b.site(n)["macros"]
           for n in (q, j, read)):
        return
    a,z = site["span"]
    line = site["line"]
    arg = c.block["arguments"][0]
    x,y = arg["callsite"]
    if (not 0 <= a < z <= len(b.d.source) or b.d.source[z-1:z] != b"?"
            or not a <= x < y < z or bisect_right(b.d.offs,a) != line):
        return
    extent = (a,z,line,bisect_right(b.d.offs,z-1),b.owner)
    if only(t for t in b.d.hir["question"] if t[:2] == (a,z) and t[4] == b.owner) != extent:
        return
    return Branch(q,k,to,val=="Continue",(a,z),line)


def spelling(b, test):
    """If the expression repeats, require a unique source line too."""
    source = b.d.source
    text = source[slice(*test.span)]
    others = [item for item in b.d.hir["question"]
              if item[4] == b.owner and source[slice(*item[:2])] == text]
    if len(others) == 1:
        return text.decode()
    if only(item for item in others if item[2] == test.row):
        inverse = only(i for i,p in b.d.physical.items() if p == test.row)
        if inverse is not None:
            return text.decode() + " on L" + str(inverse)


def chain(b, last):
    """Work back from the last switch to the previous unique
    outcome, then replay forwards. Reject a bypass, a cycle or a
    repeated use of a single test as two distinct successes."""
    tests = [last]
    while True:
        here = b.events[tests[-1].call]["at"][0]
        if forced(b,0,here):
            return tests[::-1]
        earlier = only(t for c in outcomes(b,here) if (t:=decode(b,c))
                       and t.success and forced(b,t.leg,here))
        if not earlier or earlier in tests:
            return
        tests.append(earlier)


ordered = {
    "When matching Some and the first ? succeeds, ": (0, True),
    "When matching Some and the first ? fails, ": (0, False),
    "When matching Some, the first ? succeeds and the second ? fails, ": (1, False),
    "When matching Some and both ? operators succeed, ": (1, True),
}


def ordinal(b, t, prefix):
    """One Some arm, two calls on this row, in source and execution order."""
    position, success_value = ordered[prefix]
    if t.success != success_value:
        return False
    spans = sorted(q[:2] for q in b.d.hir["question"]
                   if q[4] == b.owner and q[2] == t.row)
    if len(spans) != 2 or spans[0][1] >= spans[1][0] or spans[position] != t.span:
        return False
    pair = [only(q for q in branches(b) if q.success and q.span == span)
            for span in spans]
    a, z = pair
    if not a or not z or a.call == z.call or pair[position].call != t.call:
        return False
    left, right = (b.events[v.call]["at"][0] for v in pair)
    path = outcomes(b, left)
    if len(path) != 1 or path[0][:2] != ("variant", "Some"):
        return False
    _, _, start, arm, _ = path[0]
    following = outcomes(b, right)
    return (len(following) == 2 and path[0] in following
            and only(decode(b, c) for c in following if c != path[0]) == a
            and backward(b, left, start) == arm and forced(b, arm, left)
            and backward(b, right, a.split) == a.leg and forced(b, a.leg, right))


def agrees(b, t, prefix):
    if prefix in ordered:
        return ordinal(b,t,prefix)
    if m := local.fullmatch(prefix):
        return t.success == (m[2] == "succeeds") and spelling(b,t) == m[1]
    if m := (success if t.success else failure).fullmatch(prefix):
        series = chain(b,t)
        return bool(series and len(series) == counts.index(m[1]) + 1 + (not t.success))
    return False


def tested(b, prefix, cases, at, edge):
    return any(t and (edge is not None and t.leg == edge or
                      edge is None and forced(b,t.leg,at))
               and agrees(b,t,prefix) for t in (decode(b,c) for c in cases))


early = re.compile(r"When ([\w.:*()?&<>, \x22]{0,40}[\w)?]\?) returns early on L(\d+), ")
jump = re.compile(r"On the (break|continue) at L(\d+), (when .*)")


def split(prefix):
    if m := jump.fullmatch(prefix):
        return "W" + m[3][1:], (m[1], int(m[2]))
    return prefix, None


def branches(b):
    for k, block in enumerate(b.blocks):
        if block.get("tested"):
            for leg,_ in block["targets"]:
                case = direct_outcome(b,k,leg)
                if case and (t := decode(b,case)):
                    yield t


def copied(b,t,m,style,text):
    from rv3_link_try import operator, alternatives
    if (not t.success or m.line!=t.row or m.role!="dot" or m.endpoints!=(m.handle,None)
            or not m.binding or not routes(b.d,b.raw).lane(m,t.span)):
        return False
    data=operator(b,t.call)
    if not data:
        return False
    c, _, i = data
    arms = alternatives(b,c)
    n = using(b,i)
    if not arms or n is None:
        return False
    l = b.events[n]["place"]["local"]
    if (m.binding.local != l or not column(b,l,m) or b.events[n]["place"]["projection"]
            or not resolved_use(b,l,b.site(n)["span"], True) or b.site(n)["line"] != t.row):
        return False
    _,read = arms[0]
    return (b.events[read]["k"] == "Copy" and b.events[read]["copy_type"]
            and backward(b,b.events[read]["at"][0],t.split)==t.leg
            and text == ("this copies the success value from ?.",
                         "copy from the success value from ?.")[style])


def source(b,n):
    """A unique definition even for a compiler-generated pattern local."""
    e=b.events[n]
    i=only(b.defs[e["place"]["local"]])
    if (i is not None and noncopy(e) and not b.events[i]["place"]["projection"]
            and b.reaches(i,n)):
        return i


def assignments(b, m, name):
    """Final write <- saved value <- destructured component <-
    aggregate operand <- payload of this particular Try::branch."""
    from rv3_literals import written, projected
    from rv3_unpack import reaches_member
    if (not m.binding or m.role!="dot" or m.endpoints!=(m.handle,None)
            or column(b,m.binding.local,m)!=name):
        return
    for put in b.defs[m.binding.local]:
        span = b.site(put)["span"]
        if (written_row(b,put)!=m.line or b.events[put]["place"]["projection"]
                or not resolved_use(b,m.binding.local,span,True)
                or not routes(b.d,b.raw).lane(m,span)):
            continue
        now=put
        for _ in range(2):
            move=using(b,now)
            if move is None or b.events[move]["place"]["projection"]:
                break
            now=source(b,move)
            if now is None or b.site(now)["span"]!=span:
                break
        else:
            field=using(b,now)
            if field is None or not noncopy(b.events[field]):
                continue
            address=b.events[field]["place"]
            pair=only(b.defs[address["local"]])
            p=address["projection"]
            if pair is None or len(p)!=1 or not isinstance(p[0],dict):
                continue
            group=written(b,pair)
            pos=p[0].get("field")
            if (not group or pos not in group.operands or not reaches_member(b,group,field,pos)
                    or not projected(b,group,field,group.noun)):
                continue
            item=source(b,group.operands[pos])
            if item is None or b.site(item)["span"]!=group.members[pos]:
                continue
            read=using(b,item)
            if read is None or (saved:=source(b,read)) is None:
                continue
            origin=using(b,saved)
            if origin is None or (q:=source(b,origin)) is None:
                continue
            e=b.events[origin]
            if (e["place"]["projection"] != [dict(downcast=0),dict(field=0)]
                    or e["type"]!=b.events[put]["type"]):
                continue
            yield put,q

def return_site(b,t,m,style,word):
    """Follow the residual to _0 and the dual success to the
    painted endpoint. Neither side alone identifies a call glyph."""
    from rv3_link_try import operator, alternatives
    from rv3_link_success import forward
    from rv3_link_try_inputs import leaves
    from rv3_patterns import residual
    if (t.success or t.row!=m.line or m.line!=m.end or not b.d.on_branch(m)
            or not routes(b.d,b.raw).lane(m,t.span)
            or word != ("? returns None to the caller.","? returns None.")[style]):
        return False
    data=operator(b,t.call)
    if not data:
        return False
    c,sent,i=data
    both=alternatives(b,c)
    if not both or not b.events[sent]["type"].startswith("std::option::Option<"):
        return False
    good,bad,_=both
    out=residual(b,bad[0],c,"None")
    delivery=forward(b,c,good)
    if not out or not delivery:
        return False
    _,_,_,read,ret=out
    k=b.events[ret]["at"][0]
    if (not leaves(b,c,ret,m) or b.site(ret)!=c.site
            or not b.events[read]["move_out"] or b.events[read]["k"]!="Move"
            or not b.events[ret]["type"].startswith("std::option::Option<")
            or not forced(b,t.leg,k) or backward(b,k,t.split)!=t.leg):
        return False
    inner=call(b,i)
    if m.role=="fn":
        if (not inner or not inner.written or inner.result!=i or m.binding
                or inner.target() not in inner.names()
                or inner.written[:2]!=(t.span[0],t.span[1]-1)):
            return False
        if m.endpoints[0] is not None:
            # A call on an arrow from the operand has the opposite
            # orientation. Trace the written argument into this call.
            if m.endpoints[1] is not None or inner.target()!=m.symbols[1] or set(inner.args)!={1}:
                return False
            operand=inner.args[1]
            saved=b.definition(operand)
            n=using(b,saved) if saved is not None else None
            if n is None or not noncopy(b.events[n]) or not noncopy(b.events[operand]):
                return False
            addr=b.events[n]["place"]
            v=addr["local"]
            arg=inner.argument(0)
            return bool(arg and list(arg[:2])==b.site(n)["span"]
                        and addr["projection"] in ([],["deref"])
                        and b.events[n]["type"]==b.events[operand]["type"]
                        and column(b,v,m,0)==m.symbols[0].partition("@")[0]
                        and resolved_use(b,v,b.site(n)["span"],False))
        if inner.target()!=m.symbols[0]:
            return False
        local=b.events[delivery[1]]["place"]["local"]
        goal=b.root(local)
        if goal:
            return (column(b,local,m,1)==goal and m.symbols[1].partition("@")[0]==goal
                    and b.events[delivery[1]]["place"]["projection"]==[])
        if not m.symbols[1]:
            return m.endpoints[1] is None
        # An irrefutable pattern can receive a saved success
        # on its own row after a match scrutinee.
        n=only(j for j in b.users[local] if b.events[j]["k"] in ("Move","Copy"))
        if n is None or not b.reaches(delivery[1],n):
            return False
        put=only(i for i in b.peers(b.events[n]["at"],"Assignment") if using(b,i)==n)
        dest=b.events[put]["place"] if put is not None else None
        return bool(dest and not dest["projection"] and
                    column(b,dest["local"],m,1)==m.symbols[1].partition("@")[0]
                    and b.v[dest["local"]]["pattern"]["span"]==b.site(n)["span"])
    if m.role not in ("dot","call") or not m.binding or m.endpoints!=(m.handle,None):
        return False
    l=m.binding.local
    if not column(b,l,m,field=True):
        return False
    if inner and inner.written:
        receiver=inner.argument(0)
        return bool(receiver and inner.written[-1]=="method" and inner.block.get("method")
                    and resolved_use(b,l,receiver[:2],False))
    n=using(b,i)
    return (n is not None and b.events[n]["place"]["local"]==l
            and resolved_use(b,l,b.site(n)["span"],False))



def returned(b, t, prefix):
    m = early.fullmatch(prefix)
    if (not m or t.success or b.d.source[slice(*t.span)].decode()!=m[1]
            or b.d.physical.get(int(m[2])) != t.row):
        return False
    paths = routes(b.d,b.raw)
    return any(exit and exit.residual and exit.span==t.span and exit.line==t.row
               and forced(b,t.leg,k) and backward(b,k,t.split)==t.leg
               for (k,_),exit in paths.sources.items())


def effect(m, word):
    if m.role=="dot" and m.binding:
        if word.startswith((m.column+" goes out of scope.",m.column+" leaves scope.")):
            return "end"
        if word.startswith((m.column+"’s resource has moved",m.column+" moved.",m.column+" moved into ",m.column+" moved to ")):
            return "move"


def point(b, m, t, jmp, word):
    """Find a selected normal operation at this row, or follow
    its explicit departure to the shared lexical end."""
    if (not b.d.on_branch(m) or not m.line or m.line!=m.end
            or m.role not in ("dot","arrow","fn","call")
            or m.binding and m.binding.body!=b.body):
        return False
    if not any(lo<=m.line<=hi and owner==b.body for _,_,lo,hi,owner in b.d.hir["body"]):
        return False
    if m.role in ("dot","call") and (m.handle not in b.d.columns or m.endpoints[0]!=m.handle):
        return False
    if m.binding and m.role=="dot" and m.binding.name and not m.column.startswith("(temporary"):
        if m.endpoints != (m.handle,None) or not column(b,m.binding.local,m,field=True):
            return False
    if m.role in ("arrow","fn"):
        for handle in m.endpoints:
            if handle in b.d.chosen and b.d.chosen[handle].body!=b.body:
                return False
    paths=routes(b.d,b.raw)
    # The HIR span of a desugared Continue arm is just the
    # expression. A selected continuation stroke can extend past it.
    # Its identity still has to be that exact HIR arm, and the
    # raw test below must force the later operation.
    parts=m.lane.split("/") if m.lane else []
    in_try=False
    if parts and (leg:=paths.lowered.get(parts[-1])) and leg[-2]=="question":
        if leg[7:9]!=t.span or leg[-1]!=("Continue" if t.success else "Break"):
            return False
        m=replace(m,lane="/".join(parts[:-1]))
        in_try=True
    if not paths.lane(m,None):
        return False
    what=effect(m,word)
    for i,e in enumerate(b.events):
        if b.rows[i]["lane"]!="normal":
            continue
        k=e["at"][0]
        ending=e["k"] in ("DropSite","ScopeEnd")
        if what and (e["place"]["local"]!=m.binding.local or
                     (not ending if what=="end" else not noncopy(e))):
            continue
        if jmp:
            from rv3_jump_ends import departure_line
            if not ending or not departure_line(b,i,*jmp):
                continue
        elif ending:
            if not t.success and in_try and t.row==m.line:
                # A residual can deliver to a try block rather than
                # to the caller. The selected lane, local drop and
                # ResidualIntoTryType must agree on that occurrence.
                for n in b.kind["CallResult"]:
                    op=b.events[n]
                    a=op["at"][0]
                    if (b.blocks[a].get("lang")=="ResidualIntoTryType"
                            and tuple(b.site(n)["callsite"])==t.span
                            and forced(b,t.leg,a) and backward(b,a,t.split)==t.leg
                            and forced(b,a,k) and backward(b,k,t.split)==t.leg):
                        return True
            # A single drop can have separate captions on several
            # return rows. Only this departure justifies this row.
            for dest in paths.origins(e["at"]):
                if (dest and dest.line==m.line and backward(b,dest.write[0],t.split)==t.leg
                        and forced(b,t.leg,dest.write[0]) and forced(b,dest.write[0],k)
                        and (t.success or dest.residual and dest.span==t.span)):
                    return True
            if m.line!=written_row(b,i) and m.line not in paths.breaking(e):
                continue
        elif m.line!=written_row(b,i):
            continue
        if (forced(b,t.leg,k) and backward(b,k,t.split)==t.leg and
                (ending or paths.lane(m,b.site(i)["callsite"]))):
            return True
    return False


def validate(b, branches, m, style, prefix, words):
    h,jmp=split(prefix)
    if not jmp and " goes out of scope" in words and "?" in h:
        from rv3_scope_exits import matched_operand
        if (which := matched_operand(b,m,h,words)) and which in branches:
            yield which,"condition"
            return
    assigned = re.fullmatch((r"this assignment moves the success value from \? to (\w+)\.",
                             r"move the success value from \? to (\w+)\.")[style],words)
    direct = re.fullmatch((r"(?:this copies the success value from \?|\? returns None to the caller)\.",
                           r"(?:copy from the success value from \?|\? returns None)\.")[style],words)
    for t in branches:
        if not (agrees(b,t,h) or returned(b,t,h)):
            continue
        if assigned:
            if not t.success:
                continue
            for n,q in assignments(b,m,assigned[1]):
                end=b.events[n]["at"][0]
                tests=chain(b,t)
                if (tests and any(prev.call==q for prev in tests)
                        and backward(b,end,t.split)==t.leg and forced(b,t.leg,end)):
                    yield t,"assignment"
            continue
        if direct and words.startswith("? returns None"):
            if return_site(b,t,m,style,words):
                yield t,"return"
            continue
        if direct and m.role=="dot" and m.binding and b.root(m.binding.local):
            if h in ordered:
                if copied(b,t,m,style,words):
                    yield t,"numbered copy"
                continue
            item=only(u for u in branches if u.row==m.line and u.success==t.success
                      and b.d.source[slice(*u.span)].decode()==b.root(m.binding.local)+"?")
            if item:
                if item==t and copied(b,t,m,style,words) and b.d.on_branch(m):
                    yield t,"direct"
                continue
        if point(b,m,t,jmp,words):
            yield t,"branch"


def inspect(d):
    todo=[]
    vague=[]
    if not d.hir["question"] and not any("?" in w and ("succeed" in w or "fails" in w) for m in d.marks for w in m.words):
        return
    for m in d.marks:
        if not m.hit:
            continue
        for style,w in enumerate(m.words):
            if "?" not in w and "On this path, " not in w:
                continue
            for prefix,word in map(statement, clauses(w)):
                h,_=split(prefix)
                if (local.fullmatch(h) or success.fullmatch(h) or failure.fullmatch(h)
                        or h in ordered and (effect(m,word) or word in (
                            "this copies the success value from ?.", "copy from the success value from ?.",
                            "? returns None to the caller.", "? returns None."))
                        or early.fullmatch(h) or "this assignment moves the success value from ?" in word
                        or re.fullmatch(r"move the success value from \? to \w+\.",word)
                        or h=="On this path, " and word in ("this copies the success value from ?.",
                            "copy from the success value from ?.", "? returns None to the caller.", "? returns None.")):
                    todo.append((m,style,prefix,word))
                elif h=="On this path, " and effect(m,word):
                    vague.append((m,style,word))
    if not todo and not vague:
        return
    targets=list(pointer_targets(d))
    bodies=[]
    for raw in d.bodies.values():
        if any(bl.get("lang")=="TryBranch" for bl in raw["blocks"]):
            b=Body(d,raw,targets)
            bodies.append((b,list(branches(b))))
    for m,style,word in vague:
        for b,tests in bodies:
            if m.binding.body!=b.body:
                continue
            # At a shared lexical end the unnamed sentence can
            # be the ordinary exit. Require an actual selecting
            # success, a departure on this very row, or separate
            # evidence of the unconditional return in the hover.
            heads=[split(statement(z)[0])[0] for z in clauses(m.words[style])]
            ordinary="goes out of scope when the function returns." in m.words[0]
            paired={t.call for t in tests if t.success
                    and any(agrees(b,t,h) for h in heads) and point(b,m,t,None,word)}
            alternatives=[t for t in tests if (t.success or t.row==m.line or ordinary or t.call in paired)
                          and point(b,m,t,None,word)
                          and not any(agrees(b,t,h) or returned(b,t,h) for h in heads)]
            if alternatives:
                d.flag(m,"unnamed question outcome",[word,str(alternatives)],style)
    ends=set()
    matched=defaultdict(Counter)
    for m,style,prefix,word in todo:
        proved=[(b.body,t,kind) for b,tests in bodies
                if not m.binding or m.binding.body==b.body
                for t,kind in validate(b,tests,m,style,prefix,word)]
        if len(proved)!=1:
            d.flag(m,"question outcome",[prefix,word,str(proved)],style)
            continue
        body,t,kind=proved[0]
        if effect(m,word)=="end":
            slot=(m.id,style,body,t)
            if slot in ends:
                d.flag(m,"repeated question outcome for one scope",[prefix,word,str(t)],style)
            ends.add(slot)
        d.stats["question "+kind]+=1
        matched[m.id][style,body,t,prefix]+=1
    for m,style,prefix,word in todo:
        seen = matched[m.id]
        for (s,owner,test,head),count in seen.items():
            if s==style and head==prefix and seen[1-s,owner,test,head]!=count:
                d.flag(m,"different question condition in other style",[head,word],1-s)
