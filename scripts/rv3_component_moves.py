"""Compare component words on a stroke to the separate rustc cursors.

The input is the displayed interval. Recover projection names from
MIR operands and variant information from the standalone compiler.
For alternative bindings propagate pairs forward, keeping the
difference between taking exactly one, both and neither at a join.
"""
from collections import defaultdict
from types import SimpleNamespace
import re

from rv3_lane_fields import describe, inside, says
from rv3_words import clauses, path


def component(m, e):
    """Return the move-path key and the surface name up to a variant."""
    parts=[str(m.binding.local)]
    name=m.column.split(".")[0]
    fields=iter(e.get("fields",[]))
    variant=False
    path=e["place"]["projection"]
    for i,step in enumerate(path):
        if step=="deref":
            parts.append("*")
            if i+1==len(path):
                name="*"+name
            elif "constant_index" in path[i+1]:
                name="(*"+name+")"
        elif "field" in step:
            parts.append(str(step["field"]))
            field=next(fields,None)
            if field is None:
                return
            if not variant:
                name+="."+field
        elif "constant_index" in step:
            idx=step["constant_index"]
            if idx["from_end"]:
                return
            n=str(idx["offset"])
            parts.append("i"+n)
            name+="["+n+"]"
        elif "downcast" in step and not variant:
            parts.append("v"+str(step["downcast"]))
            variant=True
        else:
            return
    return tuple(parts),name,variant


def histories(reader, local, choices, points):
    effects=defaultdict(list)
    for q,ops in reader.ops.items():
        for e in ops:
            if e.get("place",{}).get("local")!=local:
                continue
            proj=e["place"]["projection"]
            if e["k"]=="Move":
                if e["copy_type"] or not e["move_out"]:
                    continue
                for i,path in enumerate(choices):
                    if proj==path:
                        effects[q].append((i,True))
                    elif path[:len(proj)]==proj:
                        effects[q].append((i,False))
            elif e["k"] in ("Assignment","CallResult","ScopeEnd","DropSite"):
                for i,path in enumerate(choices):
                    if path[:len(proj)]==proj or proj[:len(path)]==path:
                        effects[q].append((i,False))
    visits=defaultdict(set)
    work=[((0,0),0)]
    while work:
        q,bits=work.pop()
        if bits in visits[q,False]:
            continue
        visits[q,False].add(bits)
        for i,moved in sorted(effects[q],key=lambda x:not x[1]):
            bits=(bits | 1<<i) if moved else (bits & ~(1<<i))
        visits[q,True].add(bits)
        work.extend((t,bits) for t in reader.edges[q])
    return [visits[q,after] for q,after,*_ in points]


def array_match(r, local, root, rows, cfg):
    """Prove the final states of a two-slot match at each arm and its join.

    Use the HIR binding and scrutinee, not an index in the proof log.
    Every move must be a pattern assignment, with the matching arm as
    its sole possible exit. Each real incoming edge to the final drop
    must belong to a distinct HIR body.
    """
    info = r["vars"][local]
    if not info["arg"] or not (array := re.fullmatch(r"\[(.+); 2\]", info["ty"])):
        return
    graph, reach = cfg
    source = root["source"]["callsite"]
    owner = str(r["body"])
    groups = defaultdict(list)
    for leg in rows["leg"]:
        if leg[4] == owner and leg[-1] == "match":
            groups[leg[5]].append(leg)
    candidates = []
    for branch, legs in groups.items():
        legs.sort(key=lambda leg: int(leg[6]))
        first = legs[0]
        if len(legs) < 2 or any(leg[7:11] != first[7:11] for leg in legs):
            continue
        uses = [u for u in rows["use"] if u[4] == owner
                and int(first[7]) <= u[0] < u[1] <= int(first[11])]
        if len(uses) == 1 and list(map(int, uses[0][5:7])) == source:
            candidates.append((branch, legs))
    if len(candidates) != 1:
        return
    branch, legs = candidates[0]
    ops, edges = defaultdict(list), defaultdict(list)
    moves, drops = [], []
    for e in r["events"]:
        q = tuple(e["at"])
        if q[0] not in graph:
            continue
        ops[q].append(e)
        if e.get("place", {}).get("local") != local:
            continue
        if e["k"] == "Move":
            moves.append(e)
        elif e["k"] == "DropSite" and e["place"] == root["place"]:
            drops.append(q)
        elif e["k"] in ("Assignment", "CallResult", "ScopeEnd", "DropSite"):
            return
    if len(drops) != 1 or drops[0][1] != 0:
        return
    join = drops[0][0]
    def site(q):
        s = r["sites"]["bb%d[%d]" % tuple(q)]
        return s["span"] if s["span"] == s["callsite"] and not s["macros"] else [-1, -1]

    closing = int(legs[0][10])
    if not any(v[4] == owner and site(drops[0]) == [v[1]-1, v[1]]
               and v[3] == closing+1 for v in rows["body"]):
        return
    exits = {}
    for k, targets in graph.items():
        q = tuple(r["blocks"][k]["end"])
        for j in range(q[1]):
            edges[k,j].append((k,j+1))
        edges[q] = [(to,0) for to in targets]
        if join not in targets:
            continue
        x, z = site(q)
        owners = [leg[6] for leg in legs if leg[0] <= x < z <= leg[1]]
        if targets != [join] or len(owners) != 1 or owners[0] in exits:
            return
        exits[owners[0]] = q
    if set(exits) != {leg[6] for leg in legs}:
        return
    names, choices = {}, {}
    expected = defaultdict(int)
    for e in moves:
        q = tuple(e["at"])
        projection = e["place"]["projection"]
        x, z = site(q)
        owners = [leg[6] for leg in legs if int(leg[11]) <= x < z <= int(leg[12])]
        dest = [a for a in ops[q] if a["k"] == "Assignment" and a["op"] == "Use"
                and not a["place"]["projection"] and a["type"] == e["type"]]
        if (not projection or not e["move_out"] or e["copy_type"] or e["op"] != "Use"
                or len(dest) != 1 or len(owners) != 1
                or not any(v[:2] == [x,z] and v[4] == owner for v in rows["definition"])
                or [arm for arm,p in exits.items() if p[0] in reach(q[0])] != owners):
            return
        idx = projection[0].get("constant_index") if isinstance(projection[0], dict) else None
        if not idx or idx["from_end"] or idx["min_length"] != 2 or idx["offset"] not in (0,1):
            return
        i = idx["offset"]
        if i in choices and choices[i] != projection:
            return
        choices[i] = projection
        expected[owners[0]] |= 1 << i
        label = root["name"] + f"[{i}]"
        if len(projection) == 1 and e["type"] == array[1]:
            names[i] = label
        elif (projection[1:] == [{"downcast":1},{"field":0}]
              and array[1] == "std::option::Option<"+e["type"]+">"):
            names[i] = "the " + e["type"].split("::")[-1] + " in " + label
        else:
            return
    if set(choices) != {0,1}:
        return
    steps = [(exits[leg[6]], True) for leg in legs] + [((join,0), False)]
    results = histories(SimpleNamespace(ops=ops, edges=edges), local, [choices[0],choices[1]], steps)
    if not all(results) or set.union(*results[:-1]) != results[-1]:
        return
    positions = {("",closing,closing+1): results[-1]}
    for j, leg in enumerate(legs):
        states = results[j]
        union = 0
        for bits in states:
            union |= bits
        if union != expected[leg[6]] or (union and 0 in states):
            return
        after = int(legs[j+1][13]) if j+1 < len(legs) else closing
        positions[branch+"."+leg[6],leg[3],after] = states
    return names, positions


def slot_reading(words, subject, names, brief):
    """Decode one complete assertion. Bits 1 and 2 name distinct moves."""
    whole = (f" No whole use of {subject}." if brief else
             f" You can’t use {subject} as a whole.")
    if words.endswith(whole):
        words = words[:-len(whole)]
    elif not brief and words.endswith(f", so you can’t use {subject} as a whole."):
        words = words.removesuffix(f", so you can’t use {subject} as a whole.") + "."
    else:
        return
    if words.startswith("The "):
        words = "the " + words[4:]
    labels = {name: str(i) for i, name in names.items()}
    parts = re.split("(" + "|".join(map(re.escape,labels)) + ")", words)
    if len(parts) == 1 or any(c.isdigit() for s in parts[::2] for c in s):
        return
    words = "".join(labels.get(s, s) for s in parts)
    took = " moved out." if brief else " was moved out."
    if words == "0 and 1" + (" moved out." if brief else " were moved out."):
        return {3}
    if words == "Either 0 or 1" + took:
        return {1,2}
    if words == ("Possible move of 0 or 1." if brief else "0 or 1 may have been moved out."):
        return {0,1,2}
    for i in (0,1):
        definite = str(i) + took
        possible = f"Possible move of {1-i}." if brief else f"{1-i} may have been moved out."
        if words == definite:
            return {1 << i}
        if words == definite + " " + possible:
            return {1 << i,3}


def binding_choice(reader,m,operands,points):
    leg=reader.d.leg(m)
    if not leg or leg[-1] not in ("if","match") or "." in m.column:
        return
    # Identify the common receiver, including when only the names of
    # the variant payloads distinguish the two possible sources.
    by_dest=defaultdict(list)
    for k,(op,name,variant) in operands.items():
        q=tuple(op["at"])
        if not inside(reader.site[q][:2],leg[8:10]):
            continue
        if variant and name==m.column:
            value=reader.f.variants.get(k[:-1])
            if not value:
                continue
            name=value[0]
        for a in reader.ops[q]:
            if a["k"]=="Assignment" and a.get("op")=="Use" and not a["place"]["projection"]:
                by_dest[a["place"]["local"]].append((op["place"]["projection"],name))
    for dest,pair in by_dest.items():
        if len(pair)!=2 or pair[0][1]==pair[1][1]:
            continue
        paths,names=zip(*pair)
        visits=histories(reader,m.binding.local,paths,points)
        if not all(visits) or set.union(*visits)!={1,2}:
            continue
        reader.d.stats["one of two pattern moves"]+=1
        for style,words in enumerate(m.words):
            if not any(w in words for w in ("whole","moved out","partial move","ossible move")):
                continue
            if not any(" or " in s and "moved out" in s and "may" not in s and
                       all(says(s,n) for n in names) for s in clauses(words)):
                reader.d.flag(m,"missing definite alternative",[dest,names,points],style)


def block_exit(reader,m,points):
    """A labelled break skips over the lexical gap to the next line.

    Find both terminators ending the same scope, and insist on the
    exact HIR break occurrence for the jumping leg. The tail leg has
    a move immediately before the shared closing span.
    """
    if m.lane or m.role not in ("line","branch_line"):
        return
    breaks={(a,z) for a,z,_,last in reader.d.hir["break"] if last==m.line}
    if m.role=="branch_line" and not breaks:
        return
    exits=set()
    for i,block in enumerate(reader.r["blocks"]):
        q=tuple(block["end"])
        if q not in reader.site or len(reader.edges[q])!=1 or len(block["targets"])!=1:
            continue
        a,z,lo,hi=reader.site[q]
        if hi!=m.end or not lo<m.line or a==z:
            continue
        to,=reader.edges[q]
        if not any(other!=q and reader.site.get(other)==reader.site[q]
                   and reader.edges[other]=={to} for other in reader.incoming[to]):
            continue
        if m.role=="branch_line":
            if not any(reader.site[i,j][:2] in breaks for j in range(q[1])):
                continue
        elif not (all(pt[:2]==(q,False) for pt in points)
                  and q[1] and reader.site[i,q[1]-1][3]==m.line
                  and any(e["k"]=="Move" and e["place"]["local"]==m.binding.local
                          and e["place"]["projection"]==["deref"] and e["move_out"]
                          for e in reader.ops[i,q[1]-1])):
            continue
        exits.add(q)
    if len(exits)!=1:
        return
    q,=exits
    from rv3_observe import Body
    from rv3_paths import outcomes
    body=Body(reader.d,reader.r,[])
    cases=[case for case in outcomes(body,q[0]) if case[0]=="bool" and case[3]==q[0]]
    if len(cases)==1:
        return q,body,cases[0]


def mixed_payload(reader, m, p):
    """Read every exit of a nested tail decision on this outer lane.

    The last source gap can be shared by several different result
    edges. Select them by HIR containment and the common successor,
    without using the producer's interval or the words on the stroke.
    """
    if m.role != "branch_line" or len(p) < 2 or reader.f.shape.get(p) != "enum":
        return
    leg = reader.d.leg(m)
    if not leg or leg[-1] not in ("if", "else", "match") or m.end != leg[3]:
        return
    tails = {v[4:8] for v in reader.f.legs.values()
             if v[-1] in ("if", "match") and v[7] == m.line
             and leg[0] <= v[4] < v[5] <= leg[1] and v[4:8] in reader.d.hir["tail"]}
    if len(tails) != 1:
        return
    (lo, hi, _, _), = tails
    groups = []
    for join, incoming in reader.incoming.items():
        if len(incoming) < 3:
            continue
        ours = {q for q in incoming if inside(reader.site[q][:2], leg[:2])}
        if (len(ours) >= 2 and incoming - ours and all(
                reader.edges[q] == {join} and inside(reader.site[q][:2], (lo, hi))
                and q == tuple(reader.r["blocks"][q[0]]["end"]) for q in ours)):
            groups.append((join, sorted(ours)))
    if len(groups) != 1:
        return
    (join, exits), = groups
    moves = []
    for op in reader.d.events(m.binding, ("Move",)):
        q = tuple(op["at"])
        if (q not in reader.site or op["copy_type"] or not op["move_out"]
                or not inside(reader.site[q][:2], (lo, hi))):
            continue
        meta = component(m, op)
        if meta and meta[0][:len(p)] == p:
            moves.append((q, op, meta))
    if len(moves) != 1:
        return
    (q, op, (key, name, variant)), = moves
    if (not variant or key[len(p):] != ("v1", "0") or name != m.column
            or reader.f.variants.get(key[:-1]) != ("Some", ["0"])):
        return
    points = [(v, True, join) for v in exits]
    visits = histories(reader, m.binding.local, [op["place"]["projection"]], points)
    if {frozenset(v) for v in visits} != {frozenset([0]), frozenset([1])}:
        return
    bit = reader.f.places.get(key)
    if not bit or not reader.f.at(join)[1] & bit:
        return
    for at, mask in zip(exits, visits):
        ready, gone, dead, _ = reader.f.at(at, True)
        if (dead & 1 << m.binding.local or bool(gone & bit) != (mask == {1})
                or ready & gone & bit or (mask == {1} and not reader.dominates(q, at))):
            return
    return name, op["type"], q, join, exits, [sorted(x) for x in visits]


def inspect(reader,m,p,points):
    if result := mixed_payload(reader, m, p):
        name, ty = result[:2]
        reader.d.stats["mixed payload exits"] += 1
        part = "String in " if ty == "std::string::String" else "Some part of "
        wanted = (f"The {part}{name} may have been moved out. You can’t use {name} as a whole.",
                  f"Possible move of the {part}{name}. No whole use of {name}.")
        for style, words in enumerate(m.words):
            if words != wanted[style]:
                reader.d.flag(m, "mixed payload exit", [result, wanted[style]], style)
    if not points or not all(m.words) or m.end<=m.line or not any(
            w in s for s in m.words for w in ("moved out","partial move","whole","ossible move")):
        return
    d=reader.d
    b=m.binding
    operands={}
    for op in d.events(b,("Move",)):
        if (not op["place"]["projection"] or op.get("copy_type") or not op.get("move_out")
                or tuple(op["at"]) not in reader.site):
            continue
        result=component(m,op)
        if not result:
            continue
        key,name,variant=result
        if key[:len(p)]==p and len(key)>len(p) and key in reader.f.places:
            operands[key]=op,name,variant
    if not operands:
        return
    exit_path=block_exit(reader,m,points) if p+("*",) in operands else None
    if exit_path:
        points=[(exit_path[0],False)]
    binding_choice(reader,m,operands,points)
    for key,(op,name,variant) in operands.items():
        if variant or not any(s=="*" or s.startswith("i") for s in key):
            continue
        # A missing component bit alone also fits a whole move or a
        # declaration. Require the exact reaching MoveOut independently.
        cursor=reader.f.places[key]
        reaching=d.move_data(b,op["place"]["projection"])
        for q,after,*_ in points:
            live,absent,dead,_=reader.f.at(q,after)
            if (dead & 1<<b.local or live&cursor or not absent&cursor
                    or not reaching[q] or None in reaching[q]):
                break
        else:
            d.stats["certain indexed or boxed moves"]+=1
            for style,words in enumerate(m.words):
                lost,readable=describe(words)
                # For an exact whole Box dereference, both styles use
                # "the contents of b". A move of one field cannot be
                # explained by the same words.
                heading=path.match(words)
                statement=words[heading.end():] if heading else words
                if exit_path and key==p+("*",):
                    from rv3_paths import fits
                    d.stats["labeled block conditions"]+=1
                    _,body,case=exit_path
                    if not heading or not heading[0].startswith("When ") or not fits(body,heading[0][5:-2],case):
                        d.flag(m,"wrong block exit condition",[points,case],style)
                if says(readable,name) or re.search(
                        re.escape(m.column)+r" (?:holds a value|owns its Box)\.",words):
                    d.flag(m,"moved component readable",[name,points],style)
                if key==p+("*",) and (
                    statement.startswith(("the" if heading else "The")+f" contents of {m.column} were moved out.") or
                    statement.startswith(("contents" if heading else "Contents")+f" were moved out of {m.column}.")
                ):
                    d.stats["certain Box contents"]+=1
                    continue
                if re.search(r"Part of [\w.]+ may have|Possible partial move",words):
                    d.flag(m,"unnamed certain component",[name,points],style)
                if lost and not says(lost,name):
                    d.flag(m,"missing certain component",[name,points],style)
                for s in clauses(lost):
                    if says(s,name) and ("may have" in s or "ossible move" in s):
                        d.flag(m,"hedged certain component",[name,points],style)
