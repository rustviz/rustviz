"""Observe an owned temporary moved into a field of a written argument.

A function name alone is insufficient. Rebuild the whole chain of
definition, field operand, aggregate and outer call in a single body.
For multiple glyphs with one name on a row, also compare their order
to the actual written call sites.
"""
from collections import defaultdict
import re

from rv3_arguments import sole
from rv3_calls import call, logo
from rv3_contact import column, on_site, qualifier
from rv3_observe import Body, READS, only, pointer_targets, quote
from rv3_products import container, element
from rv3_receipts import inputs
from rv3_transfers import noncopy


def nested(b, writer, parent):
    """A unique normal use, of exactly this previously unnamed place."""
    n = sole(b,writer,READS)
    if n is None or b.definition(n)!=writer:
        return
    v,m = b.events[writer],b.events[n]
    if v["type"]!=m["type"] or v["place"]!=m["place"] or not noncopy(m):
        return
    a,z = b.site(writer)["span"]
    x,y = parent
    if x<=a<z<=y and not b.site(writer)["macros"]:
        return n


def leaves(b, n, parent, route=()):
    writer = b.definition(n)
    if writer is None or writer in route or nested(b,writer,parent)!=n:
        return
    e = b.events[writer]
    if e["k"]=="CallResult":
        c = call(b,writer)
        if (c and c.written and c.target() in c.names() and c.block.get("call_source")=="Normal"
                and c.written[2]==c.written[3] and not e["callable"]):
            yield c,n,route
        return
    slots = inputs(b,writer)
    if not slots:
        return
    for child in slots.values():
        yield from leaves(b,child,b.site(writer)["span"],(*route,writer,n))


def array(b, root, n, c):
    if (c.block.get("lang")!="IntoIterator" or not c.block.get("method")
            or c.written[-1]!="method" or c.target()!="into_iter"
            or c.function!=c.target() or c.args!={1:n} or c.written[-2]!=1):
        return
    slots = inputs(b,root)
    if not slots or len(slots)!=b.events[root]["aggregate"]["arity"]:
        return
    items = []
    types = set()
    for move in slots.values():
        init = b.definition(move)
        if (init is None or nested(b,init,b.site(root)["span"])!=move
                or init in items or inputs(b,init)!={}):
            return
        field = b.events[init]
        agg = field["aggregate"]
        if agg["kind"]!="struct" or agg["name"]!=field["type"].split("::")[-1]:
            return
        types.add((field["type"],agg["adt"],agg["name"]))
        items.extend((init,move))
    if len(types)!=1:
        return
    ty,_,name = types.pop()
    if b.events[root]["type"]!=f"[{ty}; {len(slots)}]":
        return
    dest = b.events[c.result]["place"]
    if dest["projection"]:
        return
    local = dest["local"]
    indices = [*items,root,n,c.result]
    for t in b.overlays[1,local]:
        m = t.m
        if (m.role!="arrow" or m.end!=m.line or m.endpoints[0] or m.symbols[0]!=c.target()
                or not all(on_site(b,i,m) for i in indices)
                or not any(logo(c,u.m) and u.m.endpoints==m.endpoints and u.m.lane==m.lane
                           and u.m.symbols==m.symbols for u in b.lines[m.line])):
            continue
        var = column(b,local,m,1)
        if not var or m.symbols[1]!=var:
            continue
        start = ["[Ee]ach "+quote(name+" moves into the array."),quote("The array moves to into_iter.")]
        hit=t.match([*start,quote(var+" receives the value returned by into_iter.")],
                    [*start,quote(var+" gets into_iter’s result.")],context=qualifier(b,root))
        if hit:
            b.record(indices,[hit],"elements and array moved to into_iter")


def claims(m):
    return any(" It moves into " in s and " temporary " in s for s in m.words)


def match(b, t, c, moved, route, out, pos):
    """Rebuild the destination from the *outer* parameter inwards."""
    e = b.events[c.result]
    if not all(on_site(b,i,t.m) for i in (c.result,moved,*route,out.result)):
        return
    ty = e["type"].split("<")[0].split("::")[-1]
    if not re.fullmatch(r"\w+",ty):
        return
    for label in container(b,out,pos,route[0]):
        goal = label
        for parent,slot in zip(route[::2],(*route[3::2],moved),strict=True):
            goal = element(b.events[parent]["aggregate"],b.events[slot]["ordinal"],goal)
            if not goal:
                return
        text = quote("It moves into "+goal+".")
        name = c.target()
        hit=t.match(["[Tt]his call to "+quote(f"{name} produces a temporary {ty}."),text],
                    [quote(f"{name} returns a temporary {ty}."),text],context=qualifier(b,c.result))
        if hit:
            before = len(b.conclusions)
            b.record([c.result,moved],[hit],"temporary moved into an argument component",
                     via=[out.result,*route],unbound="fn")
            if len(b.conclusions)!=before:
                return goal,hit
            return


def components(b):
    groups = defaultdict(list)
    b.component_hits = {}
    for root in b.kind["Assignment"]:
        a = b.events[root]["aggregate"]
        if not a:
            continue
        span = b.site(root)["span"]
        n = nested(b,root,span)
        if n is None or b.events[n]["op"]!="Call":
            continue
        out = call(b,n)
        pos = b.events[n]["ordinal"]
        if (not out or not out.written or not pos or out.args.get(pos)!=n or out.site["macros"]
                or out.block.get("call_source")!="Normal" or out.written[2]!=out.written[3]
                or out.target() not in out.names() or not out.argument(pos-1)
                or list(out.argument(pos-1)[:2])!=span or out.block["arguments"][pos-1]["span"]!=span):
            continue
        if a["kind"]=="array":
            array(b,root,n,out)
        for c,moved,route in leaves(b,n,span):
            if route:
                groups[c.written[8],c.target()].append((c,moved,route,out,pos))
    for (line,name),starts in groups.items():
        glyphs = [t for t in b.lines[line] if claims(t.m) and t.m.end==line and not any(t.m.endpoints)
                  and t.m.symbols==(name,"") and any(logo(c,t.m) for c,*_ in starts)]
        if not glyphs:
            continue
        if (len(glyphs)!=len(starts) or len({t.m.hit[0] for t in glyphs})!=len(glyphs)
                or len({c.written[:2] for c,*_ in starts})!=len(starts)):
            continue
        glyphs.sort(key=lambda t:t.m.hit[0])
        starts.sort(key=lambda x:x[0].written[:2])
        for t,(c,moved,route,out,pos) in zip(glyphs,starts,strict=True):
            if not logo(c,t.m):
                continue
            found = match(b,t,c,moved,route,out,pos)
            if found:
                goal,hit = found
                b.component_hits[out.result,c.result,moved,goal]=hit


def inspect(d):
    expected = {i for i,m in enumerate(d.marks) if claims(m)
                or any(" moves into the array. The array moves to into_iter." in s for s in m.words)}
    if not expected:
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        b = Body(d,raw,targets)
        components(b)
        for _,links,_ in b.conclusions:
            for i,*_ in links:
                if i in expected:
                    d.stats["verified component moves"]+=1
                    expected.remove(i)
    for i in sorted(expected):
        d.flag(d.marks[i],"component","unmatched call or field transfer")
