"""Read conditions on one iteration in the actual caller graph.

Use only emitted text and geometry, HIR intervals, rustc statements,
switches and normal successors. In particular the physical closing
brace and the start of the next pass need not have the same arrivals.
"""
from rv3_calls import call
from rv3_inventory import loc
from rv3_observe import only
from rv3_paths import (backward, cycle, direct_outcome, fits, loop_result,
                       outcomes, spelling, written_row)
from rv3_scope_exits import forced
import re


def span(b, k):
    return tuple(b.sites[loc(b.blocks[k]["end"])]["span"])


def lazy(b, parts):
    x, z = parts
    for h in b.d.hir["operation"]:
        if h[4] != b.owner or h[-1] != "binary" or h[:2] != (x,z):
            continue
        a, c = h[6:8], h[10:12]
        token = b.d.source[a[1]:c[0]].strip()
        if (x <= a[0] < a[1] < c[0] < c[1] <= z and token in (b"&&", b"||")
                and any(q[4] == b.owner and q[-1] == "if" and q[11:13] == h[:2]
                        for q in b.d.hir["leg"])):
            yield a, c, token


def lazy_exit(b, goal, parts, yes):
    """Both positive edges for && or both negative edges for ||.
    With the opposite result the first switch can skip the second."""
    route = outcomes(b,goal)
    matches = set()
    for first, second, token in lazy(b,parts):
        if yes != (token == b"&&"):
            continue
        tests = [only(q for q in route if q[:2] == ("bool",yes) and span(b,q[2]) == extent)
                 for extent in (first,second)]
        a, c = tests
        if (a and c and a in outcomes(b,c[2]) and forced(b,a[3],c[2])
                and forced(b,c[3],goal) and a[2] != c[2]):
            matches.add(c)
    return only(matches)


def while_body(b, case, goal, site=None):
    """The selecting pattern, or a Boolean tested by the outer if
    of a while. Require the loop itself to be the HIR owner of the if."""
    kind, result, k, to, _ = case
    if (kind == "bool" and not result or kind not in ("bool","variant")
            or not cycle(b,k) or backward(b,goal,k) != to):
        return False
    test = span(b,k)
    # A block returning to the header has the whole loop for its
    # terminator span. Use the occurrence within the block if known.
    here = (site or b.sites[loc(b.blocks[goal]["end"])])["callsite"]
    for loop in b.d.hir["cycle"]:
        if loop[4] != b.owner or not loop[0] <= test[0] < test[1] < here[1] <= loop[1]:
            continue
        if kind == "variant":
            if not any(t[:2] == test and t[4:6] == loop[:2] for t in b.d.hir["while_pattern"]):
                continue
        if any(t[4] == b.owner and t[-1] == "if" and t[7:9] == loop[:2]
               and t[11] <= test[0] < test[1] <= t[12] and t[0] <= here[0] < here[1] <= t[1]
               for t in b.d.hir["leg"]):
            return True
    return False


def pattern_entry(b, case):
    """The artificial pattern guard can have a borrow-check-only
    edge to the exit of this very while let. Prove both edges."""
    _, _, test, start, _ = case
    guard = b.blocks[start]
    switch = b.blocks[test]
    other = only(t for t in switch["targets"] if t != [start,0])
    real = only(guard["targets"])
    if (case[0]=="variant" and other and real and real[1] == 0 and real != other
            and guard["end"]==[start,0] and guard["real"] and not guard["cleanup"]
            and same_pattern(b, start, test) and guard.get("checked")
            and switch["checked_targets"]==switch["targets"]
            and guard["checked_targets"]==[real,other]
            and b.pred[real[0],0]=={(start,0)}):
        return real[0]


def same_pattern(b, start, test):
    return (span(b,start)==span(b,test)
            and b.pred[start,0]=={tuple(b.blocks[test]["end"])}
            and any(q[:2]==span(b,test) for q in b.d.hir["while_pattern"]))


def invoked(b, c, result):
    # A written variable such as stop() can be an Fn parameter.
    # Prove the implicit receiver points to this HIR declaration.
    from rv3_contact import resolved_use
    if not result["callable"]:
        return c.function in set(c.names())
    if (result["callable"]!="Fn" or result["callee"]!="std::ops::Fn::call"
            or c.block["callee"]!=result["callee"] or c.written[-2:]!=(0,"call")
            or set(c.args)!={1,2} or c.target() not in set(c.names())):
        return False
    receiver=b.definition(c.args[1])
    if receiver is None:
        return False
    ref=only(b.events[i] for i in b.at[loc(b.events[receiver]["at"])] if b.events[i]["k"]=="Borrow")
    return bool(ref and ref["kind"]=="Shared" and ref["store"]==b.events[c.args[1]]["place"]
                and not ref["place"]["projection"]
                and resolved_use(b,ref["place"]["local"],list(c.written[6:8]),True))


def predicate(b, case, text):
    if case[0] != "bool":
        return False
    k = case[2]
    switch = b.blocks[k]
    slot = switch["tested"]
    if slot["projection"] or b.v[slot["local"]]["ty"] != "bool":
        return False
    n = only(i for i in b.defs[slot["local"]] if b.events[i]["place"] == slot)
    if n is None:
        return False
    result = b.events[n]
    c = call(b,n)
    return bool(c and c.written and invoked(b,c,result)
                and c.block.get("call_source") == "Normal"
                and result["type"] == "bool" and result["k"] == "CallResult"
                and c.written[:2] == tuple(b.site(n)["span"]) == span(b,k)
                and b.source(n) == text and not b.site(n)["macros"]
                and result["successor"] == switch["end"] == [k,0]
                and b.pred[k,0] == {tuple(result["at"])}
                and direct_outcome(b,k,case[3]) == case)


def failed_tests(b, m, prefix, word):
    """The two outcomes lead to one physical end. They do not
    both have to run. Each selects the same scope on its own."""
    from rv3_jump_ends import alternatives
    pair = re.fullmatch(r"When (.+) or (.+), ",prefix)
    if not pair or not m.binding:
        return
    for i in b.kind["ScopeEnd"]:
        e = b.events[i]
        l = e["place"]["local"]
        name = b.root(l)
        if (not name or m.role != "dot" or m.binding != b.binding(m,m.handle)
                or m.column != name or m.binding.name != name
                or not any(t.m == m for t in b.participants[l])
                or m.endpoints != (m.handle,None) or b.d.columns.get(m.handle) != name
                or m.line != m.end or m.line != written_row(b,i)
                or b.site(i).get("ends_slot") != l or m.lane
                or word not in (name+" goes out of scope.",name+" leaves scope.")):
            continue
        for a,c in alternatives(b,i):
            if fits(b,pair[1],a) and fits(b,pair[2],c):
                yield b.body,a[2],a[3],c[2],c[3],i


def numbered(b, goal, loops, line, item):
    """The last forced iterator in a sequence. The written line
    must be unique among loops in this body, even for nested calls."""
    if len(loops) < 3 and not item:
        return None
    candidates = []
    for case in loops:
        if case[1] != ("Some" if item else "None"):
            continue
        k, to, j = case[2:5]
        call_id = loop_result(b, case)
        if (call_id is None or backward(b,goal,k) != to or not forced(b,to,goal)
                or not cycle(b,k)):
            continue
        headers = [x for x in b.d.hir["cycle"] if x[4]==b.owner
                   and x[2]==b.d.physical.get(line)]
        header = only(headers)
        sites = (b.site(call_id),b.site(j),b.sites[loc(b.blocks[k]["end"])])
        if header and all("Desugaring(ForLoop)" in site["lowering"] and
                          tuple(site["callsite"])==header[:2] for site in sites):
            candidates.append(case)
    return len(candidates) == 1


def unchanged(b, l, start, stop):
    """No write to this local before this iteration's comparison.
    Inspect the scalar copies, not just source names."""
    todo = [start]
    seen = set()
    while todo:
        k=todo.pop()
        if k in seen:
            continue
        seen.add(k)
        block = b.blocks[k]
        if block["cleanup"] or not block["real"]:
            return False
        for i in b.users[l]:
            event = b.events[i]
            if event["at"][0] == k and event["k"] not in ("Copy","Read","FakeRead"):
                return False
        if k != stop:
            todo.extend(t for t,j in block["targets"] if j == 0 and
                        not b.blocks[t]["cleanup"] and t not in block.get("invalid",()))
    return stop in seen


def excluded(b, q, name, value):
    if q[0] != "bool" or not value.isdecimal():
        return
    k = q[2]
    end = b.blocks[k]["end"]
    slot = b.blocks[k]["tested"]
    op = only(i for i in b.defs[slot["local"]] if b.events[i]["place"]==slot)
    if op is None or slot["projection"]:
        return
    event = b.events[op]
    operator = "Ne" if q[1] else "Eq"
    h = only(h for h in b.d.hir["operation"] if h[4] == b.owner
             and h[-1] == "binary" and h[:2] == span(b,k))
    if (not h or b.blocks[k]["cleanup"] or event["at"] != [k,end[1]-1]
            or event.get("operator") != operator or event["op"] != "Operator"
            or event["type"] != "bool" or tuple(b.site(op)["span"]) != h[:2]
            or b.d.source[h[6]:h[7]].decode() != name
            or b.d.source[h[10]:h[11]].decode().replace("_","") != value
            or not any(x[4] == b.owner and x[:2] == h[10:12] for x in b.d.hir["literal"])
            or b.d.source[h[7]:h[10]].strip() != (b"!=" if q[1] else b"==")):
        return
    arg = only(j for j in b.at[loc(event["at"])] if b.events[j].get("ordinal")==0
               and b.events[j]["k"] in ("Copy","Move"))
    if arg is None:
        return
    x=b.events[arg]
    if x["k"]=="Move" and b.scratch(x["place"]["local"]):
        source=b.definition(arg)
        if source is None or b.events[source]["op"]!="Use":
            return
        i=only(j for j in b.at[loc(b.events[source]["at"])] if b.events[j]["k"]=="Copy"
               and b.events[j].get("ordinal")==0)
        if i is None or tuple(b.site(i)["span"])!=h[6:8]:
            return
        x=b.events[i]
    l=x["place"]["local"]
    if (not x["place"]["projection"] and x["k"]=="Copy" and b.root(l)==name
            and re.fullmatch(r"[iu](?:size|8|16|32|64|128)",b.v[l]["ty"])):
        return l


def different(b, goal, cases, name, lo, hi, site=None):
    if lo == hi:
        return False
    for head in cases:
        if not while_body(b,head,goal,site):
            continue
        for first in cases:
            l=excluded(b,first,name,lo)
            if (l is None or first == head or head not in outcomes(b,first[2])
                    or not forced(b,head[3],first[2])
                    or not unchanged(b,l,head[3],first[2])):
                continue
            for second in cases:
                if (first != second and excluded(b,second,name,hi) == l
                        and first in outcomes(b,second[2]) and forced(b,first[3],second[2])
                        and unchanged(b,l,first[3],second[2]) and forced(b,second[3],goal)):
                    return True
    return False


def received(b, i, call_name):
    """Which result actually went into this assignment? A drop of
    the old contents or another call on this row doesn't suffice."""
    store=b.events[i]
    if store["op"]!="Use":
        return False
    arg=only(j for j in b.at[loc(store["at"])] if b.events[j]["k"] in ("Move","Copy")
             and b.events[j].get("ordinal")==0)
    if arg is None or b.events[arg]["place"]["projection"]:
        return False
    q=b.definition(arg)
    if q is None or b.events[q]["k"]!="CallResult":
        return False
    result=b.events[q]
    c=call(b,q)
    return bool(c and c.written and call_name in c.names() and c.function in set(c.names())
                and c.block["call_source"]=="Normal" and result["place"]==b.events[arg]["place"]
                and result["type"]==store["type"] and result["successor"]
                and forced(b,result["successor"][0],store["at"][0]))


def handoff(b, i, prefix):
    """A completed if in a loop is permitted. A continue that skips
    the assignment needs its own condition, even if it rejoins too."""
    goal=b.events[i]["at"][0]
    switches=outcomes(b,goal)
    if not (p:=re.fullmatch(r"On each pass(?: where (.+))?, ",prefix)):
        return False
    for header in switches:
        if not ((header[1]=="Some" and loop_result(b,header) is not None)
                or while_body(b,header,goal,b.site(i))):
            continue
        start=header[3]
        if not p[1]:
            if forced(b,start,goal):
                return True
            continue
        terms=p[1].split(" and ")
        for split in switches:
            if (split[0]!="bool" or header not in outcomes(b,split[2])
                    or not fits(b,terms[-1],split) or not forced(b,split[3],goal)):
                continue
            if len(terms)==1 and forced(b,start,split[2]):
                return True
            if len(terms)==2:
                for prior in switches:
                    if (prior!=header and prior in outcomes(b,split[2])
                            and fits(b,terms[0],prior) and forced(b,start,prior[2])
                            and forced(b,prior[3],split[2])):
                        return True
    return False


def fallback(b, i, m, inside):
    """Follow an otherwise edge to the argument of a macro. Check
    both where the user wrote the argument and the enclosing call."""
    event=b.events[i]
    a,z=b.site(i)["span"]
    lo,hi=b.site(i)["callsite"]
    if not b.site(i)["macros"]:
        return False
    if event["k"]=="LoanEnd":
        # The call returning can point inside the formatting macro
        # definition. Tie the exact loan to the written operand.
        j=only(n for n in b.kind["Borrow"] if event["loan"] is not None
               and b.events[n]["loan"]==event["loan"] and b.events[n]["place"]==event["place"])
        if (j is None or event["imaginary"] or b.site(j)["callsite"]!=[lo,hi]
                or not forced(b,b.events[j]["at"][0],event["at"][0])):
            return False
        a,z=b.site(j)["span"]
    if not lo<=a<z<=hi:
        return False
    for kind,_,k,to,_ in outcomes(b,event["at"][0]):
        block=b.blocks[k]
        if (kind!="test" or block["otherwise"]!=to or not forced(b,to,event["at"][0])
                or any(v==to for _,v in block["switch"])):
            continue
        x,y=span(b,k)
        for (owner,leg),arm in b.d.legs.items():
            if (owner!=b.owner or arm[-1]!="match" or m.lane and leg not in m.lane.split("/")
                    or not arm[4]<=x<y<=arm[8]
                    or b.d.source[arm[8]:arm[9]]!=b"_"):
                continue
            if inside:
                if not arm[0]<=lo<hi<=arm[1]:
                    continue
            else:
                at,end=b.sites[loc((to,0))]["callsite"]
                if not arm[0]<=at<end<=arm[1]<=arm[5]<=lo:
                    continue
            # The wildcard is unguarded, with a distinct arm for
            # every constant listed by this scalar switch.
            peers=[h for h in b.d.hir["leg"] if h[4]==owner and h[7:9]==arm[4:6]
                   and h[-1]=="match"]
            if (any(g[4]==owner and g[5]==h[5] for g in b.d.hir["guard"] for h in peers)
                    or not all(h[:2]==arm[:2] or hi<=h[0] or h[1]<=lo for h in peers)):
                continue
            written=[v.strip() for h in peers for v in b.d.source[h[11]:h[12]].decode().split("|")]
            if sorted(written)==sorted(["_"]+[s for s,_ in block["switch"]]):
                return True
    return False


def call_chain(b, goal, prefix):
    """A complete nested if test, or the right side of a let chain.
    These can look like an ordinary pair of lazy Boolean operands."""
    from rv3_paths import joint
    if not (p:=re.fullmatch(r"(When|On each pass where) (.+), ",prefix)):
        return False
    *prior,last=p[2].split(" and ")
    if not prior:
        return False
    name=last.removesuffix(" is true")
    cases=outcomes(b,goal)
    if p[1].startswith("On ") and not any(loop_result(b,c) is not None and c[1]=="Some"
                                          or while_body(b,c,goal) for c in cases):
        return False
    for test in cases:
        if (test[:2]!=("bool",True) or not predicate(b,test,name)
                or not forced(b,test[3],goal)):
            continue
        extent=span(b,test[2])
        for q in b.d.hir["leg"]:
            if q[4]!=b.owner or q[-1]!="if":
                continue
            steps=[c for c in cases if c in outcomes(b,test[2])]
            if not joint(b,steps,prior):
                continue
            if q[11:13]==extent:
                return True
            for a,c,op in lazy(b,q[11:13]):
                if (op==b"&&" and extent==c and any(s[0]=="variant" and
                    a[0]<=span(b,s[2])[0]<span(b,s[2])[1]<=a[1] and fits(b,prior[0],s)
                    for s in steps)):
                    return True
    return False


def conjunction(b, goal, prefix):
    """One while-let pattern and both lazy operands, or the current
    item and both operands. Validate the two switches in order."""
    for leg in b.d.hir["leg"]:
        if leg[4]!=b.owner or leg[-1]!="if":
            continue
        for a,c,op in lazy(b,leg[11:13]):
            yes=op==b"&&"
            second=lazy_exit(b,goal,leg[11:13],yes)
            if not second:
                continue
            left=only(q for q in outcomes(b,second[2]) if q[:2]==("bool",yes) and span(b,q[2])==a)
            if not left:
                continue
            right=spelling(b,second[2])
            if not right or not predicate(b,second,right):
                continue
            for head in outcomes(b,left[2]):
                if head[0]!="variant" or head not in outcomes(b,goal):
                    continue
                if head[1]=="Some" and loop_result(b,head) is not None:
                    start=head[3]
                    parts=re.fullmatch(r"On each pass where (.+) and (.+) is true, ",prefix) if yes else None
                else:
                    if not while_body(b,head,goal):
                        continue
                    start=pattern_entry(b,head)
                    if yes:
                        parts=re.fullmatch(r"When matching (\w+) and (.+) and (.+), ",prefix)
                    else:
                        parts=re.fullmatch(r"When (\w+) matches but (\w+) and (.+) are false, ",prefix)
                    if not parts or head[1]!=parts[1]:
                        continue
                if (not parts or start is None or not forced(b,start,left[2])
                        or parts.groups()[-1]!=right):
                    continue
                term=parts.groups()[-2]
                if fits(b,term if yes else term+" is false",left):
                    return True
    return call_chain(b,goal,prefix)


def statements(prefix, text):
    """Path claims to reread. Do not give an otherwise-unobserved
    operation credit merely because the path is correct."""
    if "starts at neither " in prefix:
        return "entry comparisons"
    if prefix.startswith("When the loop on L") and "gets an item" in prefix:
        return "numbered item"
    if (prefix.startswith("When the loop on L") and "runs out of items" in prefix
            and (re.fullmatch(r"\w+ (goes out of|leaves) scope\.",text)
                 or text.startswith("the immutable borrow of "))):
        return "numbered end"
    if ((prefix.startswith("When matching ") or prefix.startswith("On each pass where "))
            and re.search(r" and [\w.]+\([\w.]*\)(?: is true)?, $",prefix)
            or " matches but " in prefix and prefix.endswith(" are false, ")):
        return "lazy operands"
    if (prefix.startswith("When ") and " or " in prefix
            and re.search(r" returns (true|false), $",prefix)):
        return "either test"
    if prefix.startswith("On each pass") and delivery(text):
        return "loop assignment"
    if (prefix in ("In the _ arm, ","When the _ arm runs, ") and "!" in text
            and (" borrows " in text or text.startswith("the immutable borrow of "))):
        return "otherwise"


def delivery(text):
    for rx in (r"(\w+) receives the result of ([\w:]+)\.",
               r"store the result of ([\w:]+) in (\w+)\."):
        if found:=re.fullmatch(rx, text):
            a,b=found.groups()
            return (b,a) if text.startswith("store ") else (a,b)


def effect(m, text):
    x=re.escape(m.column)
    if re.fullmatch(x+r" (goes out of|leaves) scope\.", text):
        return "ScopeEnd"
    if re.match(r"Rust drops the old value in "+x+r" |old value in "+x+r" dropped\.",text):
        return "DropSite"
    if re.match(x+r"(?:’s resource has moved| moved)\b",text):
        return "Move"
    if re.match(x+r" (?:now holds|now owns|holds|owns|gets) ",text) or delivery(text):
        return "Assignment"
    if (re.search(r" borrows "+x+r" (?:im)?mutably\b",text)
            or re.match(r"(?:im)?mutable borrow of "+x+r" for ",text)):
        return "Borrow"
    if re.match(r"the immutable borrow of "+x+r" ends",text):
        return "LoanEnd"
    if re.match(r"(?:this is the )?last direct use of (?:the reference in )?"+x+r"\.",text):
        return "ReferenceLastUse"


def item_binding(b, m, prefix):
    """The same handle can denote the loop item now and a later
    declaration after the loop. Require a pattern linked to this
    column, this HIR loop, and the particular item under the pointer."""
    if not m.binding or m.binding!=b.binding(m,m.handle):
        return
    match=re.fullmatch(r"When the loop on L(\d+) gets an item, ",prefix)
    if not match:
        return m.binding
    line=b.d.physical.get(int(match[1]))
    item=b.d.loop_declarations.get((m.handle,line))
    if not item or item==m.binding:
        return m.binding
    pattern=b.v[item.local].get("pattern") if item.body==b.body else None
    if (not pattern or "Desugaring(ForLoop)" not in pattern["lowering"]
            or item.name!=m.column or b.d.columns.get(m.handle)!=m.column):
        return
    loop=only(h for h in b.d.hir["cycle"] if h[4]==b.owner and h[2]==line
              and h[:2]==tuple(pattern["callsite"]))
    if (not loop or not loop[2]<=m.line<=loop[3]
            or not loop[0]<=item.start<item.stop<=loop[1]):
        return
    if m.line not in (line,loop[3]) and not any(
            u[4]==b.owner and u[5:7]==(item.start,item.stop) and u[:2] in b.d.tokens[m.handle]
            and u[2]==m.line==u[3] for u in b.d.hir["use"]):
        return
    return item


def loop_call(b, m, prefix):
    """A for binding need not have a tspan on the pattern. A call
    can instead have one on its single resolved use of the loop item.
    Require that token on the actual MIR borrow, not just on the row.
    """
    from rv3_contact import on_site
    key=m.binding
    h=m.handle
    if (m.role!="call" or not key or key.body!=b.body or h in b.d.chosen
            or b.binding(m,h) is not None or m.endpoints!=(h,None)
            or not m.hit or not b.d.on_branch(m) or m.line!=m.end
            or b.d.columns.get(h)!=key.name or m.column!=key.name or b.root(key.local)!=key.name
            or (key.start,key.stop) in b.d.tokens[h]):
        return
    numbered=re.fullmatch(r"When the loop on L(\d+) gets an item, ",prefix)
    pos=(b.owner,key.start,key.stop)
    if (not numbered or b.d.physical.get(int(numbered[1]))!=key.line
            or b.d.loop_declarations.get((h,key.line))!=key
            or b.d.by_definition.get(pos)!=key or b.d.equivalent[pos]!=[key]):
        return
    pat=b.v[key.local].get("pattern")
    if (not pat or pat["macros"] or "Desugaring(ForLoop)" not in pat["lowering"]
            or pat["span"]!=[key.start,key.stop]):
        return
    loop=only(q for q in b.d.hir["cycle"] if q[4]==b.owner and q[2]==key.line
              and q[:2]==tuple(pat["callsite"]))
    token=only(r for r in b.d.hir["use"] if r[2]==r[3]==m.line and r[:2] in b.d.tokens[h])
    if (not loop or not token or token[4:7]!=pos or token[-1]!=key.name
            or not loop[0]<=key.start<key.stop<=token[0]<token[1]<=loop[1]
            or not key.line<m.line<loop[3]):
        return
    definition=only(b.defs[key.local])
    issue=only(i for i in b.kind["Borrow"] if tuple(b.site(i)["span"])==token[:2]
               and b.events[i]["place"]==dict(local=key.local,projection=[]))
    if (definition is not None and issue is not None and b.events[issue]["loan"] is not None
            and b.site(definition)["span"]==pat["span"] and b.reaches(definition,issue)
            and on_site(b,issue,m)):
        return issue


def exact_field(b,i,m):
    from rv3_contact import access_name
    e=b.events[i]
    if e["k"]!="LoanEnd":
        return False
    # A loan end does not carry field spellings. Trace the loan
    # back to the statement that issued it, including regions for
    # reborrows without a borrow_set index.
    origin=only(j for j in b.kind["Borrow"] if b.events[j]["place"]==e["place"]
                and (e["loan"] is not None and b.events[j]["loan"]==e["loan"]
                     or e["loan"] is None and e.get("issue")==b.events[j]["at"]
                     and b.events[j].get("region")==e.get("region")))
    return origin is not None and access_name(b,origin,m)==m.column


def returned_field(b, i, m):
    """A break can write the return place directly, bypassing any
    let initializer. Tie the displayed jump to the field moved into
    the result and follow the remaining drop to this storage end."""
    from rv3_jump_ends import clean, jumps, visible_exit
    from rv3_link_jumps import break_value, destination, normal
    end=b.events[i]
    slot=end["place"]
    if (end["k"]!="ScopeEnd" or end["at"][1] or slot["projection"]
            or not m.binding or m.binding.local!=slot["local"]
            or b.site(i)["macros"] or not clean(b,end["at"][0])):
        return False
    jump=only(j for j,loop in jumps(b).items() if j[-1]=="break"
              and j[2]==m.line and destination(b,i,j)==loop and visible_exit(b,i,j,m))
    if not jump:
        return False
    write=break_value(b,i,jump)
    if write is None:
        return False
    result=b.events[write]
    k,pos=result["at"]
    if (result["k"]!="Assignment" or result["place"]!={"local":0,"projection":[]}
            or result["op"]!="Aggregate" or (result.get("aggregate") or {}).get("arity")!=1
            or not pos or not clean(b,k)):
        return False
    arg=only(b.peers([k,pos],"Move"))
    source=only(b.peers([k,pos-1],"Move"))
    if arg is None or source is None:
        return False
    temp=b.events[arg]["place"]
    part=b.events[source]
    if (temp["projection"] or b.v[temp["local"]]["user"]
            or part["place"]["local"]!=slot["local"] or not part["place"]["projection"]
            or part["copy_type"] or not part["move_out"] or part["op"]!="Use"
            or only(b.peers([k,pos-1],"Assignment",temp)) is None):
        return False
    site=b.site(source)
    call=only(c for c in b.d.hir["application"] if c[4]==b.owner
              and c[:2]==tuple(b.site(write)["span"]) and c[-2:]==(1,"call"))
    field=only(f for f in b.d.hir["field"] if f[4]==b.owner and f[:2]==tuple(site["span"]))
    if (not call or not field or site["macros"] or site["lowering"]
            or site["callsite"]!=site["span"] or part["fields"]!=[field[-1]]
            or not any(a[:2]==field[:2] and a[4:]==(b.owner,call[5],0)
                       for a in b.d.hir["argument"])
            or not any(u[:2]==field[6:8] and u[4:7]==(b.owner,m.binding.start,m.binding.stop)
                       for u in b.d.hir["use"])):
        return False
    # Require unique normal edges in both directions. A merge at the
    # cleanup of another exit cannot supply the condition for this one.
    mid=only(normal(b,k))
    if (not mid or mid[1] or not clean(b,mid[0])
            or b.pred.get(tuple(mid))!={tuple(b.blocks[k]["end"])}
            or normal(b,mid[0])!=[end["at"]]
            or b.pred.get(tuple(end["at"]))!={tuple(b.blocks[mid[0]]["end"])}):
        return False
    drop=only(b.peers(b.blocks[mid[0]]["end"],"DropSite",slot))
    return (drop is not None and b.events[drop]["normal"]==end["at"]
            and b.events[drop]["drop_live"] and part["place"] in b.events[drop]["absent"])


def events(b, m, kind, prefix=""):
    from rv3_contact import column, on_site
    from rv3_departures import routes
    from rv3_jump_ends import departures, visible_exit
    issue=loop_call(b,m,prefix) if kind in ("Borrow","LoanEnd") else None
    binding=m.binding if issue is not None else item_binding(b,m,prefix)
    if not binding:
        return
    l=binding.local
    field=m.column!=b.root(l)
    incoming=b.d.stroke_lanes.get(m.id)
    join=None
    if m.id in b.d.return_lanes:
        # The axis, return connector, written end of the branch and
        # MIR storage end must all agree on the outer scope.
        join=b.d.legs.get((b.owner,incoming))
        if (not join or incoming!=b.d.return_lanes[m.id] or "/" in incoming or m.lane
                or kind!="ScopeEnd" or m.role!="dot" or join[7]>=m.line):
            return
    elif incoming is not None and incoming!=m.lane:
        return
    if (m.role not in ("dot","call") or m.line!=m.end or not m.hit
            or (m.role=="call" and kind not in ("Borrow","ReferenceLastUse","LoanEnd"))
            or m.endpoints!=(m.handle,None) or not b.d.on_branch(m)
            or issue is None and binding==m.binding and column(b,l,m,field=field)!=m.column):
        return
    extra={"Assignment":"CallResult","ScopeEnd":"DropSite"}.get(kind)
    indices=list(b.kind[kind])
    if extra:
        indices.extend(b.kind[extra])
    for i in indices:
        e=b.events[i]
        if issue is not None and (e.get("loan")!=b.events[issue]["loan"]
                                  or kind=="Borrow" and i!=issue
                                  or kind=="LoanEnd" and e["imaginary"]):
            continue
        if (b.rows[i]["lane"]!="normal" or e["place"]["local"]!=l
                or field and not exact_field(b,i,m)
                or e["place"]["projection"] and kind not in ("Borrow","LoanEnd")):
            continue
        if e["k"]=="CallResult" and (not e["successor"] or e["successor"][1]!=0
                or b.blocks[e["successor"][0]]["cleanup"]):
            continue
        if e["k"]=="ScopeEnd" and b.site(i).get("ends_slot")!=l:
            continue
        if join and (e["k"]!="ScopeEnd" or join[5]>b.site(i)["span"][0] or not on_site(b,i,m)):
            continue
        if kind=="ScopeEnd":
            paths=routes(b.d,b.raw)
            arrivals=[a for a in paths.origins(e["at"]) if a and a.line==m.line
                      and paths.lane(m,a.span)]
            if arrivals:
                # A consumed parameter can have just the drop and
                # no StorageDead. Keep a local's own end distinct.
                if len(arrivals)==1 and (e["k"]=="ScopeEnd" or b.v[l]["arg"]):
                    yield i
                continue
            if e["k"]=="DropSite":
                continue
        if on_site(b,i,m):
            yield i
        elif (kind=="LoanEnd" and b.site(i)["lowering"]==["Desugaring(ForLoop)"]
              and not m.lane and not e["imaginary"] and not b.site(i)["macros"]
              and any(a[4]==b.owner and a[:2]==tuple(b.site(i)["span"]) and a[3]==m.line
                      for a in b.d.hir["cycle"])):
            yield i
        elif kind=="ScopeEnd" and any(n==i and m.line==jump[2] and visible_exit(b,n,jump,m)
                                       for n,jump in departures(b)):
            yield i
        elif kind=="ScopeEnd" and returned_field(b,i,m):
            yield i


def evidence(b, m, kind, prefix, text, what):
    from rv3_departures import routes
    for i in events(b,m,kind,prefix):
        goal=b.events[i]["at"][0]
        if kind=="ScopeEnd":
            paths=routes(b.d,b.raw)
            exit=only(a for a in paths.origins(b.events[i]["at"]) if a and a.line==m.line
                      and paths.lane(m,a.span))
            if exit:
                goal=exit.write[0]
        cases=outcomes(b,goal)
        if what=="entry comparisons":
            pair=re.fullmatch(r"On each pass where (\w+) starts at neither (\d+) nor (\d+), ",prefix)
            if pair and different(b,goal,cases,*pair.groups(),site=b.site(i)):
                yield i
        elif what=="loop assignment":
            name,fn=delivery(text)
            if (name==m.column and b.events[i]["k"]=="Assignment"
                    and received(b,i,fn) and handoff(b,i,prefix)):
                yield i
        elif what=="otherwise":
            if fallback(b,i,m,prefix.startswith("In ")):
                yield i
        elif what=="lazy operands":
            if conjunction(b,goal,prefix):
                yield i
        elif what=="either test":
            if any(candidate[-1]==i for candidate in failed_tests(b,m,prefix,text)):
                yield i
        else:
            loops=[q for q in cases if loop_result(b,q) is not None]
            line=re.fullmatch(r"When the loop on L(\d+) (gets an item|runs out of items), ",prefix)
            if line and numbered(b,goal,loops,int(line[1]),line[2]=="gets an item"):
                yield i
            elif line and line[2]=="runs out of items":
                from rv3_paths import nested_iterator
                inside=only(q for q in loops if q[1]=="None" and forced(b,q[3],goal)
                            and (x:=nested_iterator(b,q)) and x[0]=="the loop on L"+line[1])
                if inside:
                    yield i


def inspect(d):
    from rv3_observe import Body, pointer_targets
    # Work only on pointer targets. Physical positions and written
    # loop numbers differ when e.g. a hidden const precedes the loop.
    if not d.hir["cycle"]:
        return []
    trigger=("starts at neither ", "the loop on L", "each pass", " are false, ",
             "When matching ", "In the _ arm, ", "When the _ arm runs, ",
             " returns false, ", " returns true, ")
    if not any(key in s for m in d.marks if m.hit for s in m.words for key in trigger):
        return []
    targets=list(pointer_targets(d))
    bodies={}
    receipts=set()
    for t in targets:
        m=t.m
        if m.role not in ("dot","call") or not m.binding:
            continue
        for style, parts in enumerate(t.words):
            for p,text in parts:
                what=statements(p,text)
                if (not what and effect(m,text)=="ScopeEnd" and
                        any(statements(q,s)=="lazy operands" for q,s in parts)):
                    # A later statement about the same object cannot
                    # inherit a test from an earlier destructor. Check
                    # the exit itself even if its cue has disappeared
                    # or has been changed to the opposite outcome.
                    owner=m.binding.body
                    if owner in d.bodies:
                        if owner not in bodies:
                            bodies[owner]=Body(d,d.bodies[owner],targets)
                        b=bodies[owner]
                        if any(returned_field(b,n,m) for n in b.kind["ScopeEnd"]):
                            d.flag(m,"condition on this pass",["returned field",p,text],style)
                            continue
                kind=effect(m,text) if what else None
                if not kind:
                    continue
                owner=m.binding.body
                if owner not in d.bodies:
                    continue
                if owner not in bodies:
                    bodies[owner]=Body(d,d.bodies[owner],targets)
                b=bodies[owner]
                ids=list(evidence(b,m,kind,p,text,what))
                if len(ids)!=1:
                    d.flag(m,"condition on this pass",[what,p,text,kind,ids],style)
                    continue
                receipts.add((m.id,style,p,what,b.body,ids[0],kind))
    for key,style,p,what,owner,i,k in receipts:
        d.stats["pass condition - "+what]+=1
        if (key,1-style,p,what,owner,i,k) not in receipts:
            d.flag(next(m for m in d.marks if m.id==key),
                   "pass condition differs between styles",[what,p,k,i],1-style)
    return sorted(receipts)
