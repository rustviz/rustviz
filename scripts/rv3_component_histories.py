"""Follow selected field moves forward from the normal MIR entry.

Use raw discriminant layouts and origin-resolved HIR spans. None of these
routines takes the producer's interval, grouped operands or explanations
for where one sample ends. Rebuild the normal histories at the edge from
the last source row above the gap to the first row below it.
"""
from collections import defaultdict
import re

# Reader handles just these predicates. The restriction on whole use is
# checked a second time with a real rustc edit by rv3_lane_fields.
BOTH = re.compile(r"Both fields of (\w+)\(…\) or both fields of (\w+)\(…\) (?:were )?moved out")
PLUS = re.compile(r"(\w+)\(…\)’s (first|second) field or (\w+)\(…\)’s (first|second) field moved out, possibly both fields of that variant")
FIELD = r"\w+(?:\.\w+|\[\d+\])+"
PAIRS = re.compile(rf"({FIELD}) and ({FIELD}) or ({FIELD})(?: and ({FIELD}))?")
EITHER = re.compile(rf"({FIELD}) (?:was )?moved out\. Either ({FIELD}) or ({FIELD}) (?:was )?moved out")


def window(d, m, moves):
    """Any underdetermined reinitialization precludes this positive check."""
    if m.line<1 or m.line>=m.end:
        return set()
    # A shifted interval may have the very same facts. Verify both
    # endpoints against the actual stroke, including merged arms.
    handles=[node for mark,node in d.strokes if mark is m]
    if len(handles)!=1:
        return set()
    tags=handles[0].get("data-rv-mark","").split(";")
    for key,value in (("r=",m.line),("e=",m.end),("g=",m.lane)):
        if [x[len(key):]for x in tags if x.startswith(key)]!=[str(value)]:
            return set()
    b=m.binding
    body=d.bodies[b.body]
    effects=defaultdict(set)
    for at,slot in moves:
        effects[tuple(at)].add(slot)
    if not 1<=len(set().union(*effects.values()))<=6:
        return set()
    reset=set()
    for e in d.events(b,("StorageLive","StorageDead","Assignment","Move")):
        q=tuple(e["at"])
        if e["k"]=="Move" and q in effects:
            continue
        if not e["place"]["projection"]:
            reset.add(q)
        elif e["k"]=="Assignment":
            return set()
    leg=d.leg(m)
    if m.role=="branch_line" and (not leg or not leg[2]<=m.line<=leg[3]):
        return set()

    # Forward propagation by actual successor, retaining the union of
    # observed sets, never all combinations of individual possibilities.
    seen=set()
    work=[((0,0),frozenset())]
    cuts=set()
    while work:
        point,s=work.pop()
        if (point,s) in seen:
            continue
        seen.add((point,s))
        i,j=point
        block=body["blocks"][i]
        if block["cleanup"] or not block["real"]:
            continue
        if point in reset:
            s=frozenset()
        completed=s|effects.get(point,frozenset())
        src=body["sites"][f"bb{i}[{j}]"]
        for a,t in (block["targets"] if j==block["end"][1] else [(i,j+1)]):
            if body["blocks"][a]["cleanup"] or not body["blocks"][a]["real"]:
                continue
            dest=body["sites"][f"bb{a}[{t}]"]
            if src["line"]<=m.line<dest["line"]:
                if not leg or leg[0]<=src["callsite"][0]<src["callsite"][1]<=leg[1]:
                    cuts.add(completed)
            work.append(((a,t),completed))
    return cuts


def note(d, m, style, claim, expected, actual):
    d.stats[claim]+=1
    if not actual or expected!=actual:
        d.flag(m,claim,[[sorted(x)for x in expected],[sorted(x)for x in actual]],style)


def variant(d,m,slots,missing,style):
    whole=BOTH.fullmatch(missing.rstrip("."))
    one=PLUS.fullmatch(missing.rstrip("."))
    if not (whole or one):
        if ("both fields of" in missing.lower() and "(…)" in missing or "…)’s" in missing):
            d.flag(m,"unbound variant pair",missing,style)
        return False
    columns={(v,k)for _,v,k,n in slots if n==2}
    choices=whole.groups() if whole else one.groups()[::2]
    paths={frozenset(((v,0),(v,1)))for v in choices}
    if one:
        paths.update(frozenset(((v,int(field=="second")),))
                     for v,field in zip(choices,one.groups()[1::2]))
    observed=window(d,m,[(e["at"],(v,k)) for e,v,k,n in slots])
    if len(set(choices))!=2 or columns!=set().union(*paths) or any(n!=2 for _,_,_,n in slots):
        d.flag(m,"variant pair layout",[choices,sorted(columns)],style)
    note(d,m,style,"joint variant moves",paths,observed)
    # The per-field checks still run, including the set of available
    # discriminants and every projected field on the incoming edge.
    return " or ".join(f"first and second fields of {v}(…)" for v in choices)


def components(d,m):
    if not m.binding or not m.column or m.role not in ("line","branch_line"):
        return
    for style,t in enumerate(m.words):
        if "both fields of" in t.lower() and "(…)" in t or "…)’s" in t:
            from rv3_lane_fields import describe, variant_slots
            moves=[e for e in d.events(m.binding,("Move",)) if e.get("move_out")
                   and not e.get("copy_type") and d.bodies[m.binding.body]["blocks"][e["at"][0]]["real"]]
            variant(d,m,list(variant_slots(d,m.binding,moves)),describe(t)[0],style)
        mixed=EITHER.search(t)
        alt=PAIRS.search(t)
        if not (mixed or alt):
            continue
        if mixed:
            common,x,y=mixed.groups()
            expected={frozenset((common,x)),frozenset((common,y))}
        else:
            x,y,u,v=alt.groups()
            expected={frozenset((x,y)),frozenset((u,v) if v else (u,))}
        b=m.binding
        members=d.members.get(b,{})
        moves=[]
        for e in d.events(b,("Move",)):
            if not e.get("move_out") or e.get("copy_type"):
                continue
            path=e["place"]["projection"]
            if not path:
                continue
            name=None
            if all(isinstance(q,dict) and "field" in q for q in path):
                k=tuple(q["field"]for q in path)
                if k in members:name=m.column+"."+members[k]
            if len(path)==1 and isinstance(path[0],dict) and "constant_index" in path[0]:
                raw=path[0]["constant_index"]
                if not raw["from_end"]:
                    name=m.column+"["+str(raw["offset"])+"]"
            if name:moves.append((e["at"],name))
        actual=window(d,m,moves)
        if alt:
            # "may" permits a third execution moving neither group.
            actual.discard(frozenset())
        note(d,m,style,"joint component moves",expected,actual)
