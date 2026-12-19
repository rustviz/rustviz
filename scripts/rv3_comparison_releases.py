"""A conditional release distinguishes two string tests. Resolve
the HIR alternatives before looking for either hover. Neither the
outer path nor "eq" alone determines the release being described."""
import re
from rv3_borrows import edge_matches
from rv3_calls import call
from rv3_guard_transfers import dots, judge
from rv3_link_branch_ends import decision
from rv3_link_literal_comparisons import receiver, tests, comparison
from rv3_observe import Body, only, pointer_targets
from rv3_paths import outcomes, written_row


def context(b, n):
    cases = outcomes(b, b.events[n]["at"][0])
    if not cases:
        # A match nested inside another arm can have two different
        # successful edges to the outer arm. Its enclosing HIR range
        # still fixes the required lane even without a Boolean prefix.
        a,z = b.site(n)["span"]
        arms = sorted(t for t in b.d.hir["leg"] if t[4] == b.owner
                      and t[0] <= a < z <= t[1])
        return "/".join(f"{t[5]}.{t[6]}" for t in arms), ""
    case = only(cases)
    if case is None or case[0] != "bool":
        return
    d = decision(b, *case[2:4])
    if not d or d[0] != case or len(d[1]) != 2:
        return
    origin = d[1][1]
    e = b.events[origin]
    copy = only(b.peers(e["at"], ("Copy",)))
    if copy is None or e["k"] != "Assignment" or e["type"] != "bool":
        return
    p = b.events[copy]["place"]
    name = b.root(p["local"])
    a, z = b.site(origin)["span"]
    if not name or p["projection"] or b.d.source[a:z] != name.encode():
        return
    arm = only(t for t in b.d.hir["leg"] if t[4] == b.owner and t[-1] == "if"
               and t[6] == int(not case[1]) and t[11:13] == (a,z)
               and t[0] <= b.site(n)["span"][0] < b.site(n)["span"][1] <= t[1])
    if arm:
        return f"{arm[5]}.{arm[6]}", f"{name} is {str(case[1]).lower()}"


def pair(b,n):
    p = b.events[n]["place"]
    l = p["local"]
    if (p["projection"] or not b.scratch(l) or not b.v[l]["immutable_ref"]
            or b.v[l]["ty"] != "&str" or only(b.defs[l]) != n):
        return
    c = call(b,n)
    if not c or not (origin := receiver(b,c)) or not (outer := context(b,n)):
        return
    start, *_ = origin
    place = b.events[start]["place"]
    source = place["local"]
    name = b.root(source)
    # receiver() established either String or exactly one dereference
    # of a reference to String or Box<String> for this particular call.
    if name and place["projection"] == ["deref"]:
        name = "*" + name
    uses = sorted(b.users[l],key=lambda i: b.site(i)["span"])
    if not name or len(uses)!=2 or any(b.events[i]["k"]!="Borrow" for i in uses):
        return
    spans = tests(b,c,uses)
    if not spans or len(spans)!=2:
        return
    a,z = spans[0][0],spans[1][1]
    first, second = [b.d.source[j:k].decode() for j,k in spans]
    if first==second or not all(re.fullmatch(r'"[a-zA-Z0-9_]{0,24}"',x) for x in (first,second)):
        return
    left, right = [comparison(b,n,q) for q in uses]
    if not left or not right or left[4] != right[4]:
        return
    switch = b.events[left[3]]["at"]
    other = b.events[uses[1]]["at"]
    call2 = b.events[right[2]]
    if (other[1] or call2["at"] != [other[0],1]
            or ("bool",False,switch[0],other[0],None) not in outcomes(b,other[0])):
        return
    lanes = only(t for t in b.d.hir["leg"] if t[4]==b.owner and t[-1]=="match"
                 and t[6]==0 and t[11:13]==(a,z))
    row = written_row(b,uses[0])
    if not lanes or row != written_row(b,uses[1]):
        return
    def death(at,to):
        return only(j for j in b.kind["LoanEnd"] if b.events[j]["at"]==at
                    and b.events[j]["successor"]==to and edge_matches(b,start,j))
    yes = death(switch,[left[4],0])
    ret = death(call2["at"],call2["successor"])
    if yes is None or ret is None or death(switch,other) is not None:
        return
    lane, cond = outer
    branch = (lane+"/" if lane else "")+f"{lanes[5]}.0"
    prefix = f"When {cond}, " if cond else ""
    retry = "When "+(cond+" and " if cond else "")+first+" does not match, "
    subject = f"immutable borrow of {name} ends"
    initial = (("the " if prefix else "The ")+subject+f" if {first} matches and "
               f"continues to the comparison with {second} otherwise.")
    final = f"the {subject} when the comparison with {second} returns."
    for style in range(2):
        def present(leg,lead,rest):
            return only(t for t in dots(b,source) if t.m.lane==leg and t.m.line==row
                        and t.words[style]==[(lead,rest)])
        judge(b,source,style,"string comparison releases",[start, n, uses, left, right, yes, ret],
              present(branch,prefix,initial) and present(lane,retry,final))


def inspect(d):
    if not d.hir["or_part"] or b"as_str" not in d.source:
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        b = Body(d,raw,targets)
        for n in b.kind["CallResult"]:
            if b.events[n]["callee"]=="std::string::String::as_str":
                pair(b,n)
