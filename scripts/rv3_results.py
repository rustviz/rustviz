"""Evidence at the receiving end of a call, including nested inputs."""
from rv3_observe import only, quote
from rv3_contact import anchors, on_site, qualifier, ref_kind
from rv3_borrows import macro_call
from rv3_calls import call


def parameter(c, ordinal):
    raw = only(q for q in c.body.d.bodies.values() if q["name"]==c.block["callee"])
    if not raw or not 0 < ordinal < len(raw["vars"]):
        return
    if sum(1 for v in raw["vars"] if v["arg"]) != len(c.block["arguments"]):
        return
    var = raw["vars"][ordinal]
    if var["arg"]:
        return only(n["name"] for n in var.get("names",()) if not n["place"]["projection"])


def result_names(b, c):
    mac = macro_call(b,c.result)
    if mac and mac[1]=="vec" and c.block["callee"] in (
            "std::boxed::box_assume_init_into_vec_unsafe", "std::vec::from_elem"):
        yield "vec!"
        return
    if mac and mac[1]=="format" and c.block["callee"]=="std::hint::must_use":
        yield "format!"
        return
    yield from c.names()


def vec_array(b, c):
    """Resolve the populated array through the exact Box passed to vec!."""
    dest = b.events[c.result]
    if (dest["arity"]!=1 or set(c.args)!={1} or
            dest["callee"]!="std::boxed::box_assume_init_into_vec_unsafe"):
        return
    moved = c.args[1]
    stage = b.definition(moved)
    if stage is None or b.events[stage]["op"]!="Use" or b.events[moved]["k"]!="Move":
        return
    src = only(b.peers(b.events[stage]["at"],"Move"))
    if src is None or b.events[src]["place"]["projection"]:
        return
    box = b.events[src]["place"]["local"]
    if not b.scratch(box):
        return
    origin = only(j for j in b.defs[box] if not b.events[j]["place"]["projection"])
    items = only(j for j in b.defs[box] if b.events[j]["place"]["projection"])
    if (items is None or origin is None or b.events[origin].get("callee")!="std::boxed::Box::<T>::new_uninit"
            or not b.reaches(origin,items) or not b.reaches(items,src)):
        return
    e = b.events[items]
    aggregate = e.get("aggregate")
    if (not aggregate or aggregate["kind"]!="array"
            or e["place"]["projection"]!=["deref",dict(field=1),dict(field=0),dict(field=0)]
            or any(macro_call(b,k)!=macro_call(b,c.result) for k in (stage,src,items))):
        return
    return items


def vec_elements(b,c):
    items = vec_array(b,c)
    if items is not None:
        return b.events[items]["aggregate"]["arity"]


def built_by_macro(b, c, t, name):
    i = c.result
    v = b.v[b.events[i]["place"]["local"]]
    if t.m.role != "dot":
        return
    if "vec!" in result_names(b,c) and v["ty"].startswith("std::vec::Vec<"):
        count = vec_elements(b,c)
        if count is not None:
            objects = str(count)+(" element" if count==1 else " elements")
            cite = t.match(name+" now owns the new Vec and its "+objects+r"\.",
                           name+" owns the Vec and its "+objects+r"\.",context=qualifier(b,i))
            if cite:
                return cite
        return t.match(name+r" now owns the Vec that vec! creates\.",name+r" owns the vec! result\.",
                       context=qualifier(b,i))
    if "format!" in result_names(b,c) and v["ty"]=="std::string::String":
        return t.match(name+r" now holds the string that format! creates\.",
                       name+r" owns the format! result\.",context=qualifier(b,i))


def nested(b,outer):
    """Bind the entire argument expression to an inner result."""
    for ordinal,move in outer.args.items():
        e = b.events[move]
        if not ordinal or e["k"]!="Move":
            continue
        i = b.definition(move)
        if i is None or b.events[i]["k"]!="CallResult":
            continue
        pos = outer.argument(ordinal-1)
        if not pos or list(pos[:2])!=b.site(i)["callsite"]:
            continue
        if outer.block["arguments"][ordinal-1]["callsite"]!=b.site(i)["callsite"]:
            continue
        if not e["copy_type"] and not e["move_out"]:
            continue
        c = call(b,i)
        if c:
            for maker in result_names(b,c):
                yield ordinal, i, move, maker, e["copy_type"]


def together(b, c, name, callee, t):
    result = name+" receives "+quote(callee)+"’s return value, with "
    short = name+" gets "+quote(callee)+r"’s result \("
    nodes = list(nested(b,c))
    for ordinal, maker, move, src, copy in nodes:
        if src==callee:
            arg = parameter(c,ordinal)
            if not arg:
                continue
            origin = "another "+quote(src)+" result"
            to = quote(arg)+" in "+quote(callee)
        else:
            if sum(1 for _,_,_,a,_ in nodes if a==src)!=1:
                continue
            origin = quote(src)+"’s result"
            to = quote(callee)
        action, verb = (" passed to ","pass ") if copy else (" moved into ","move ")
        words = t.match(result+origin+action+to+r"\.",short+verb+origin+" to "+to+r"\)\.",
                        context=qualifier(b,c.result))
        if words:
            return words, [maker,move]
    for spelling in sorted({s[3] for s in nodes}):
        group = [s for s in nodes if s[3] == spelling]
        if len(group)!=2 or {s[0] for s in group}!={1,2}:
            continue
        left,right = group
        if (left[3]!=right[3] or left[4] or right[4] or left[1]==right[1]
                or b.events[left[1]]["callee"]!=b.events[right[1]]["callee"]):
            return
        source = "separate "+quote(left[3])+" results"
        cite = t.match(result+source+r" moved into parameters 1 and 2\.",
                       short+"move "+source+r" to parameters 1 and 2\)\.",context=qualifier(b,c.result))
        if cite:
            return cite, [left[1],left[2],right[1],right[2]]


def explicit_input(b,c,t,fn,name):
    for slot, arg in c.args.items():
        if not slot or not c.argument(slot-1):
            continue
        j = b.definition(arg)
        if j is None or b.site(j)["span"] != list(c.argument(slot-1)[:2]):
            continue
        agg = b.events[j].get("aggregate")
        if not agg or agg["arity"] != 0:
            continue
        if agg["kind"] == "enum" and len(c.block["arguments"])==1:
            value = agg["name"]
            if b.source(j,"span")!=value:
                continue
            expr = quote(fn+"("+value+")")
            receipt = t.match(name+" receives the value returned by "+expr+r"\.",
                              name+" gets the result of "+expr+r"\.",context=qualifier(b,c.result))
        elif agg["kind"] == "closure":
            receipt = t.match(name+" receives the value returned by "+quote(fn)+
                              r", called with a closure that captures nothing\.",
                              name+" gets the result of calling "+quote(fn)+r" with a noncapturing closure\.",
                              context=qualifier(b,c.result))
        else:
            continue
        if receipt:
            return receipt, [j,arg]


def addition_phrases(b,c,m,label):
    """The result can arrive before the end of the declaration.
    The extra input, when named, must itself be an entire operand."""
    from rv3_arguments import sole
    from rv3_transfers import noncopy
    if m.role!="arrow" or m.symbols[0]!="+" or m.endpoints[0]:
        return
    name=quote(label)
    stem=name+r" gets the result of \+"
    decl=b.d.decls.get(b.binding(m,m.endpoints[1]))
    if decl and decl[0]<=c.site["span"][0]<c.site["span"][1]<=decl[1] and decl[3]>m.line:
        for row,physical in b.d.physical.items():
            if physical==decl[3]:
                s=stem+" once the let ends on L"+str(row)+r"\."
                yield s,s,[]
        return
    yield stem+r"\.",stem+r"\.",[]
    for slot,n in c.args.items():
        j=b.definition(n)
        if (slot not in (1,2) or j is None or not noncopy(b.events[n])
                or b.events[j]["k"]!="CallResult" or sole(b,j)!=n
                or b.site(j)["span"]!=c.block["arguments"][slot-1]["span"]):
            continue
        maker=call(b,j)
        if maker and maker.written:
            for fn in result_names(b,maker):
                what=quote(fn+"’s result")
                yield (stem+", with "+what+r" moved into \+\.",
                       stem+r" \(move "+what+r" to \+\)\.",[j,n])


def named_result(b, i, c):
    from rv3_arguments import operator
    l = b.events[i]["place"]["local"]
    obj = ref_kind(b.v[l])
    what = "value" if not obj else obj+" reference"
    for t, label in anchors(b,l,ends=(1,)):
        if not on_site(b,i,t.m):
            continue
        name = quote(label)
        if operator(b,c)=="+":
            for a,z,inputs in addition_phrases(b,c,t.m,label):
                receipt=t.match(a,z,context=qualifier(b,i))
                if receipt:
                    b.record([i,*inputs],[receipt],"addition result stored in binding")
                    return
            continue
        if macro_call(b,i):
            receipt = built_by_macro(b,c,t,name)
            if receipt:
                b.record([i],[receipt],"macro result in destination")
                return
        for fn in c.names():
            receipt = t.match(name+" receives the "+what+" returned by "+quote(fn)+r"\.",
                              name+" gets "+quote(fn)+r"’s result\.",context=qualifier(b,i))
            if receipt:
                b.record([i],[receipt],"return to declared destination")
                return
            h = t.m.handle if t.m.role=="dot" else t.m.endpoints[1]
            decl = b.d.decls.get(b.binding(t.m,h))
            if decl and decl[0]<=c.site["span"][0]<c.site["span"][1]<=decl[1] and decl[3]>t.m.line:
                for row,physical in b.d.physical.items():
                    if physical != decl[3]:
                        continue
                    tail = " once the let ends on L"+str(row)+r"\."
                    receipt = t.match(name+" receives the "+what+" returned by "+quote(fn)+tail,
                                      name+" gets "+quote(fn)+"’s result"+tail,context=qualifier(b,i))
                    if receipt:
                        b.record([i],[receipt],"deferred binding at end of initializer")
                        return
            group = together(b,c,name,fn,t) or explicit_input(b,c,t,fn,name)
            if group:
                b.record([i,*group[1]],[group[0]],"result and nested arguments")
                return


def results(b):
    for i in b.kind["CallResult"]:
        if b.reasons[i] or b.rows[i]["rule"]:
            continue
        p = b.events[i]["place"]
        if p["projection"]:
            continue
        if b.root(p["local"]):
            c = call(b,i)
            if c:
                named_result(b,i,c)
