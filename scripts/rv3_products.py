"""Nested call arguments, reconstructed from individual MIR operands.

A tuple that moves into a function has no binding of its own. Follow
each live input separately through any intermediate aggregate writes.
A result on a call glyph identifies the *outer* invocation by its token
and the *inner* one by its origin and position in the argument tree.
"""
from rv3_arguments import sole
from rv3_borrows import issue_store
from rv3_calls import call, logo
from rv3_contact import access_name, column, on_site, qualifier
from rv3_observe import READS, only, quote
from rv3_receipts import inputs
from rv3_results import parameter, result_names
from rv3_transfers import consequence, noncopy, using


def field_of(label, field):
    if not field.isdecimal():
        return "field " + field + " of " + label
    idx = int(field)
    if idx < 3:
        return "the " + ("first", "second", "third")[idx] + " field of " + label
    return "field number %d in %s" % (idx + 1, label)


def element(agg, pos, label):
    if agg["kind"] == "array":
        return "element %d of %s" % (pos, label)
    if agg["kind"] == "tuple":
        return field_of(label, str(pos))
    if agg["kind"] not in ("struct","enum") or len(agg["fields"]) != agg["arity"]:
        return
    field = agg["fields"][pos]
    if agg["kind"] == "struct":
        return field_of(label, field)
    if agg["arity"] == 1:
        return "the %s value for %s" % (agg["name"], label)
    if field.isdecimal():
        return field_of(agg["name"]+"(…) in "+label, field)
    return field + " in the " + agg["name"] + " variant of " + label


def container(b, c, ordinal, packed):
    """A bare function is not the container of a field."""
    method = c.block.get("method", False)
    total = len(c.block["arguments"])
    for fn in c.names():
        name = parameter(c, ordinal)
        if name:
            yield name+" in "+fn
        elif method and ordinal == 1:
            yield fn+"’s receiver"
        elif total == 1 + int(bool(method)):
            aggregate = b.events[packed]["aggregate"]
            if aggregate["kind"] == "enum" and aggregate["arity"] == 1:
                yield fn
            else:
                yield fn+"’s argument"
        else:
            number = ordinal
            if method or c.written and c.written[-1] == "method":
                from rv3_positions import inputs as written_inputs
                position = (written_inputs(c) or {}).get(c.args.get(ordinal))
                if not position or not position[0]:
                    continue
                number = position[0]
            yield "argument %d of %s" % (number, fn)


def output_column(b, c, m):
    if not logo(c, m) or m.endpoints[0]:
        return
    place = b.events[c.result]["place"]
    return (not m.endpoints[1] or column(b, place["local"], m, 1, field=True))


def call_source(b, outer, maker, n, goal):
    send = b.events[n]
    c = call(b, maker)
    if not c or not noncopy(send):
        return
    on_result = getattr(b,"component_hits",{}).get((outer.result,maker,n,goal))
    if on_result:
        return [maker,n], [on_result]
    for t in b.lines[outer.written[8]]:
        if (not output_column(b, outer, t.m) or not on_site(b, maker, t.m)
                or not on_site(b, n, t.m)):
            continue
        for fn in result_names(b, c):
            hit = t.match("[Tt]he result of "+quote(fn+" moves into "+goal+"."),
                          "[Mm]ove from "+quote(fn+"’s result into "+goal+"."),
                          context=qualifier(b, maker))
            if hit:
                return [maker,n], [hit]


def received(b, start, n, goal):
    e = b.events[start]
    if e["op"] == "Ref":
        read = only(b.peers(e["at"], "Borrow"))
        if read is None or issue_store(b,read) != start:
            return
        kind = b.events[read]["kind"]
        if kind == "Shared" and b.events[n]["copy_type"]:
            what = "an immutable reference to "
        elif kind.startswith("Mut ") and noncopy(b.events[n]):
            what = "a mutable reference to "
        else:
            return
    elif e["op"] == "Use":
        read = using(b,start)
        if read is None:
            return
        if noncopy(b.events[read]) and noncopy(b.events[n]):
            what = "the value moved from "
        elif b.events[read]["copy_type"] and b.events[n]["copy_type"]:
            what = "a copy of "
        else:
            return
    else:
        return
    for t in b.participants[b.events[read]["place"]["local"]]:
        m = t.m
        if m.role != "dot" or not on_site(b, n, m) or not on_site(b, read, m):
            continue
        label = access_name(b,read,m)
        if not label:
            continue
        phrase = what+label
        hit = t.match("[Tt]his provides "+quote(phrase+" for "+goal+"."),
                      quote(phrase+" supplies "+goal+"."), context=qualifier(b,read))
        if not hit and e["op"] == "Use" and noncopy(b.events[read]):
            from rv3_link_offers import provided
            hit = provided(b, t, start, read, label, goal, argument=True)
        if not hit:
            continue
        refs = [hit]
        if b.events[read]["k"]=="Move" and noncopy(b.events[read]):
            effect = consequence(b,read,label,goal,m.line)
            if not effect:
                continue
            refs.append(effect)
        return [read,start,n], refs


def contents(b, outer, root, n, goal, stack=()):
    """Require a unique delivery for every supplied component.

    Constant slots are checked by inputs(). No credit for the group
    from a subset of the nonconstant slots, even the only non-Copy one.
    """
    init = b.definition(n)
    if init is None or init in stack or sole(b,init,READS)!=n:
        return
    e = b.events[init]
    passed = b.events[n]
    if (e["place"] != passed["place"] or e["type"] != passed["type"]
            or not (passed["copy_type"] or noncopy(passed))):
        return
    x,y = b.site(root)["span"]
    a,z = b.site(init)["span"]
    if not x <= a < z <= y:
        return
    if e["k"] == "CallResult":
        return call_source(b, outer, init, n, goal)
    if e["op"] != "Aggregate":
        return received(b, init, n, goal)
    slots = inputs(b,init)
    if not slots:
        return
    all_indices, refs = [init,n], []
    for idx, member in slots.items():
        part = element(e["aggregate"],idx,goal)
        if not part:
            return
        evidence = contents(b, outer, root, member, part, (*stack, init))
        if not evidence:
            return
        ids, found = evidence
        if (set(ids).intersection(all_indices) or any(h in refs for h in found)):
            return
        all_indices.extend(ids)
        refs.extend(found)
    return all_indices, refs


def products(b):
    for root in b.kind["Assignment"]:
        x = b.events[root]
        if not x["aggregate"] or not b.scratch(x["place"]["local"]):
            continue
        n = sole(b,root,READS)
        if n is None or b.events[n]["op"] != "Call" or b.definition(n)!=root:
            continue
        c = call(b,n)
        pos = b.events[n]["ordinal"]
        if not c or not c.written or not pos or c.args.get(pos)!=n:
            continue
        addr = c.argument(pos-1)
        span = b.site(root)["span"]
        if (not addr or list(addr[:2])!=span or c.block["arguments"][pos-1]["span"]!=span
                or c.written[2]!=c.written[3]):
            continue
        for name in container(b,c,pos,root):
            found = contents(b,c,root,n,name)
            if not found:
                continue
            ids, refs = found
            if any(not b.reasons[j] and not b.rows[j]["rule"] for j in ids):
                # For a one-field product the complete argument has
                # the same citation as the transfer into its only
                # field. Identify that prerequisite explicitly.
                leaves = [i for (out,maker,read,_),ref in getattr(b,"component_hits",{}).items()
                          if out==c.result and maker in ids and read in ids and ref in refs
                          for i in (maker,read)]
                b.record(ids,refs,"aggregate argument with every supplied slot",
                         via=(c.result,*leaves),unbound="fn")
            break
