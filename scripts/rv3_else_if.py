"""Read a repeated method test on an else-if followed by a payload move.

No chosen branch comes from the drawing. Resolve both HIR calls to distinct
MIR results, then require all three tested edges before the move. Accept the
shorter heading only for the same nested else-if structure. See ruling 77.
"""
from rv3_observe import Body, only
from rv3_calls import call
from rv3_borrows import issue_store,edge_matches
from rv3_paths import backward, outcomes
from rv3_words import clauses

def candidate(s):
    return s.startswith("In the else-if branch, when ") or (
        s.startswith("When ") and "() on L" in s and " matches " in s)

def receiver(b, app, source):
    op = only(n for n in b.kind["CallResult"] if tuple(b.site(n)["span"])==app[:2])
    if op is None or b.site(op)["macros"]:
        return
    c = call(b,op)
    if (not c or c.written!=app or c.written[-1]!="method" or c.written[-2]!=1
            or c.result!=op or c.target()!=c.function or not c.block.get("method")):
        return
    arg = c.argument(0)
    if not arg or not any(t[:4]==arg[:4] and t[4]==b.owner and
            t[5:7]==(source.start,source.stop) and t[-1]==source.name for t in b.d.hir["use"]):
        return
    site = b.events[op]["at"]
    sent = only(n for n in b.peers(site,("Move","Copy")) if b.events[n]["ordinal"]==1)
    if sent is None:
        return
    place = b.events[sent]["place"]
    origin = only(n for n in b.defs[place["local"]] if b.events[n]["place"]==place)
    if origin is None:
        return
    borrows = [n for n in b.peers(b.events[origin]["at"],"Borrow")
               if b.events[n]["place"]=={"local":source.local,"projection":[]}]
    if (len(borrows)!=1 or issue_store(b,borrows[0])!=origin or
        b.events[borrows[0]]["kind"]!="Shared" or not b.reaches(origin,sent)):
        return
    return c,borrows[0],sent

def trial(b, case, source):
    kind,value,block,target,_=case
    if kind!="bool":
        return
    arg = b.blocks[block]["tested"]
    op = only(n for n in b.defs[arg["local"]] if b.events[n]["place"]==arg)
    if op is None or b.events[op]["k"]!="CallResult" or b.events[op]["successor"]!=[block,0]:
        return
    app=only(k for k in b.d.hir["application"] if k[:2]==tuple(b.site(op)["span"]) and k[4]==b.owner)
    if not app or app[2]!=app[3]:
        return
    read=receiver(b,app,source)
    if not read:return
    c,borrow,sent=read
    if c.function!="is_some" or not c.block["callee"].startswith("std::option::Option"):
        return
    arm=only(g for g in b.d.hir["leg"] if g[4]==b.owner and g[11:15]==app[:4]
             and g[-1]==("if" if value else "else"))
    if not arm:return
    return (app,arm,block,target,op,borrow,sent)

def second_success(b, cases, here):
    """Check two distinct MIR results of the same written method.

    A loan may end on the second success edge itself. Its successor
    can be shared, so use the selected edge when one is supplied.
    """
    def tests(options, value):
        for kind, truth, block, target, _ in options:
            if kind != "bool" or truth != value:
                continue
            arg = b.blocks[block]["tested"]
            result = only(n for n in b.defs[arg["local"]] if b.events[n]["place"] == arg)
            if result is None:
                continue
            e = b.events[result]
            if e["k"] != "CallResult" or e["successor"] != [block, 0]:
                continue
            span = tuple(b.site(result)["span"])
            app = only(k for k in b.d.hir["application"]
                       if k[:2] == span and k[4] == b.owner and k[-1] == "method")
            if not app or app[2] != app[3] or b.site(result)["macros"]:
                continue
            arm = only(g for g in b.d.hir["leg"] if g[4] == b.owner and g[11:15] == app[:4]
                       and g[-1] == ("if" if value else "else"))
            if arm:
                yield block, target, app, arm, e.get("callee")
    for i, u, a, outer, method in tests(cases, False):
        for j, _, z, inner, again in tests(here, True):
            if (method and method == again and i != j and backward(b, j, i) == u
                    and outer[:4] == inner[7:11] and a[2] < z[2]
                    and b.d.source[slice(*a[:2])] == b.d.source[slice(*z[:2])]):
                return True
    return False


def resolve(b,move):
    d=b.d
    e=b.events[move]
    origin=e["place"]
    if not (e.get("move_out") and origin["projection"]==[{"downcast":1},{"field":0}]):
        return
    src=only(v for v in d.chosen.values() if v.body==b.body and v.local==origin["local"])
    if not src or not b.v[src.local]["ty"].startswith("std::option::Option<"):return
    stored=only(b.peers(e["at"],"Assignment"))
    if stored is None:return
    to=b.events[stored]["place"]
    dst=only(v for v in d.chosen.values() if v.body==b.body and v.local==to["local"])
    if not dst or to["projection"] or b.v[dst.local]["ty"]!="std::string::String":return
    pat=only(a for a in d.hir["test"] if a[4]==b.owner and a[6]<=dst.start<dst.stop<=a[7]
        and any(h[4]==b.owner and h[:4]==a[10:14] and h[5:7]==(src.start,src.stop) for h in d.hir["use"]))
    if not pat or pat[2]!=pat[3] or pat[2]!=dst.line:return
    path=outcomes(b,e["at"][0])
    sel=only(x for x in path if x[:2]==("variant","Some"))
    if not sel:return
    _,_,bb,t,disc=sel
    if b.events[disc].get("input")!={"local":src.local,"projection":[]}:
        return
    calls=[(v[1],proof) for v in path if v[0]=="bool" and (proof:=trial(b,v,src))]
    first=only(z for ok,z in calls if not ok)
    second=only(z for ok,z in calls if ok)
    if not first or not second:return
    a,outer,i,u,*_=first
    z,inner,j,v,*_=second
    if (outer[:4]!=inner[7:11] or not inner[0]<=pat[0]<pat[1]<=inner[1]
        or not a[2]<z[2]<pat[2] or i==j or backward(b,j,i)!=u or backward(b,bb,j)!=v
        or d.source[slice(*a[:2])]!=d.source[slice(*z[:2])]):
        return
    invoke=d.source[slice(*a[:2])].decode()
    full=(f"When {invoke} on L{a[2]} is false, {invoke} on L{z[2]} is true "
          f"and {src.name} matches Some, ")
    short=f"In the else-if branch, when {src.name} matches Some, "
    return src,dst,full,short,(i,u,j,v,bb,t),first,second

def interpretations(d,m):
    if m.role not in ("dot","call","arrow"):return
    for raw in d.bodies.values():
        if not any(t[2]==t[3]==m.line and t[4]==raw["body"] for t in d.hir["test"]):continue
        b=Body(d,raw,[])
        for move in b.kind["Move"]:
            proof=resolve(b,move)
            if not proof:continue
            src,dst,full,short,path,*_=proof
            if dst.line!=m.line or m.line!=m.end:continue
            plural={}
            x,o=dst.name,src.name
            if m.role=="arrow" and tuple(b.binding(m,h) for h in m.endpoints)==(src,dst):
                plural[full+f"move from the String in {o} to {x}."]="move"
            if m.role=="dot" and m.binding==src:
                plural[short+f"moving the String in {o} out means you can’t use {o} as a whole."]="move"
                plural[short+f"the String in {o} moved out."]="move"
            if m.role=="dot" and m.binding==dst:
                plural[short+f"{x} now holds a String moved from the String in {o}."]="move"
                plural[short+f"{x} gets a String moved from the String in {o}."]="move"
            if m.role in ("dot","call") and m.binding==dst:
                for app in d.hir["application"]:
                    if app[2]!=m.line or app[4]!=b.owner or app[0]<dst.stop:continue
                    access=receiver(b,app,dst)
                    if not access:continue
                    c,q,sent=access
                    stored=only(b.peers(b.events[move]["at"],"Assignment"))
                    if stored is None or not b.reaches(stored,q):continue
                    ends=[p for p in b.kind["LoanEnd"] if edge_matches(b,q,p)]
                    if len(ends)!=1 or b.events[ends[0]]["at"]!=b.events[c.result]["at"]:continue
                    k=c.function
                    if m.role=="call":
                        plural[full+f"{k} borrows {x} immutably."]="borrow"
                        plural[full+f"immutable borrow of {x} for {k}."]="borrow"
                    if m.role=="dot":
                        plural[full+f"the immutable borrow of {x} ends when {k} returns."]="release"
                        plural[full+f"the immutable borrow of {x} ends on return from {k}."]="release"
            if plural:yield plural,path,move,proof

def read(s,m,d):
    if not candidate(s) or not any(s in clauses(w) for w in m.words):return
    return only(p[s] for p,*_ in interpretations(d,m) if s in p)
