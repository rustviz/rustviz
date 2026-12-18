"""Read operations on an item in a *different* body from its declaration.

Use the allocation on the RHS and the compiler's StaticRef independently.
A note identifies the item by its visible label, a call by its linked
glyph and actual receiver. Neither a matching name nor a row suffices.
"""
from collections import defaultdict
from dataclasses import dataclass

from rv3_calls import call, logo
from rv3_inventory import loc
from rv3_observe import Body, LEND, READS, only, pointer_targets
from rv3_paths import check_path, cycle, outcomes, written_row
from rv3_replacements import plain_drop


def address(b, j):
    e = b.events[j]
    slot = e["place"]
    p = slot["local"]
    var = b.v[p]
    item = var.get("item_body")
    declaration = b.d.static_decls.get(item)
    if (not var.get("static") or var.get("thread_local", True) or not declaration
            or var.get("item") != declaration.name or not var.get("item_path")
            or slot["projection"][:1] != ["deref"]):
        return
    i = only(k for k in b.defs[p] if not b.events[k]["place"]["projection"])
    if i is None:
        return
    a = b.events[i]
    if (a.get("op")!="Use" or not a["constant"] or a.get("static_address") != item
            or b.site(i)["macros"] or b.site(i)["span"]!=var["source"]["span"]
            or not b.blocks[a["at"][0]]["real"]):
        return
    # Replaying a store to *p may encounter a Drop of *p. This
    # does not overwrite the compiler's local p containing the address.
    todo = [tuple(e["at"])]
    seen = set()
    reached = False
    while todo:
        key = todo.pop()
        if key in seen:
            continue
        seen.add(key)
        block, index = key
        prev = [(block,index-1)] if index else b.pred[key]
        if not prev or key == (0,0):
            return
        for q in prev:
            if list(q)==a["at"]:
                reached=True
            elif any(b.events[k]["place"]==a["place"] for k in b.peers(
                    q, ("Assignment","CallResult","Move","ScopeEnd","DropSite"))):
                return
            else:
                todo.append(q)
    if not reached:
        return
    return i, item


def describe(b, j):
    e = b.events[j]
    slot = e["place"]
    v = b.v[slot["local"]]
    steps = slot["projection"][1:]
    name = v["item_path"]
    if not steps:
        return "the static " + name
    fields = iter(e.get("fields", ()))
    for q, step in enumerate(steps):
        if isinstance(step,dict) and "field" in step:
            part = next(fields,None)
            if not part:
                return
            prefix = "the indexed element of "
            if name.startswith(prefix) and " " not in name[len(prefix):]:
                name = name[len(prefix):] + "[…]"
            name += "." + part
        elif isinstance(step,dict) and "index" in step:
            name = "the indexed element of " + name
        elif step=="deref" and q==len(steps)-1 and e["k"]=="Borrow":
            name = "the value behind " + name
        else:
            return
    if next(fields,None) is None:
        return name


def note(b, m, addr):
    """The separate label must be printed on the physical operation row."""
    if (m.role!="note" or not m.hit or m.lane or m.binding or m.handle
            or m.end!=m.line or addr not in b.kind["Assignment"]):
        return False
    a = b.events[addr]
    v = b.v[a["place"]["local"]]
    item = a.get("static_address")
    if (not item or item!=v.get("item_body") or item not in b.d.static_decls
            or m.symbols!=(b.d.static_decls[item].name,"")
            or b.site(addr)["macros"] or not v.get("static")):
        return False
    node = only(x for x in b.d.panel.iter() if x.get("data-rv-id")==m.id)
    return bool(node is not None and node.tag.endswith("text") and node.text==m.symbols[0]
                and node.get("data-rv-var")==node.text and not node.get("transform")
                and int(node.get("x","-1"))>0
                and b.d.baselines.get(m.line)==int(node.get("y","-1"))
                and b.d.physical.get(int(node.get("data-rv-line","0")))==m.line)


def borrowed_by(b, j, addr):
    """Follow a single-use reference to its method or function argument."""
    e = b.events[j]
    slot = e["store"]
    origin = j
    parts = [j]
    while True:
        local = slot["local"]
        if slot["projection"] or not b.scratch(local):
            return
        write = only(b.defs[local])
        if (write is None or b.events[write]["at"]!=b.events[origin]["at"]
                or b.events[write]["place"]!=slot or write in parts):
            return
        refs = [n for n in b.users[local] if b.events[n]["k"] in READS | LEND]
        use = only(refs)
        if use is None or b.site(use)["macros"] or not b.reaches(write,use):
            return
        op = b.events[use]
        parts.extend((write,use))
        if op["k"] in LEND:
            if (op["kind"]!=e["kind"] or op["place"]["projection"]!=["deref"]
                    or op["k"]!=e["k"]):
                return
            origin,slot = use,op["store"]
            continue
        if op["place"]!=slot:
            return
        if op.get("op")=="Cast":
            origin = only(b.peers(op["at"],"Assignment"))
            if origin is None or not b.events[origin].get("unsize_ref"):
                return
            slot=b.events[origin]["place"]
            continue
        if op.get("op")!="Call":
            return
        c = call(b,use)
        if not c or not c.written or c.args.get(op["ordinal"])!=use:
            return
        arg = c.argument(op["ordinal"]-1)
        a,z = b.site(addr)["span"]
        if (not arg or not arg[0]<=a<z<=arg[1] or not c.target()
                or c.target() not in c.names()):
            return
        return c,parts


def result_mark(b, m, c):
    if m.role=="fn":
        # The paired function glyph on an arrow labels its source.
        # It has a different target from the result sentence.
        return not m.symbols[1] and logo(c,m)
    if m.role!="arrow" or m.symbols[0] not in c.names() or len(m.endpoints)!=2:
        return False
    glyph = only(t.m for t in b.lines[m.line] if logo(c,t.m) and t.m.symbols==m.symbols
                 and t.m.endpoints==m.endpoints and t.m.lane==m.lane)
    if not glyph:
        return False
    dest = b.events[c.result]["place"]
    binding = b.binding(m,m.endpoints[1])
    if dest["local"]==0:
        return not dest["projection"] and m.symbols[1]=="caller" and not binding
    return bool(binding and binding.local==dest["local"] and not dest["projection"]
                and binding.name==m.symbols[1])


def from_owner(b, j):
    inp = only(b.peers(b.events[j]["at"], "Move"))
    if inp is None:
        return
    seq = [inp]
    e = b.events[inp]
    if (k:=b.definition(inp)) is not None:
        init = b.events[k]
        earlier = only(b.peers(init["at"],"Move"))
        if (earlier is None or init["op"]!="Use" or not b.scratch(init["place"]["local"])
                or [u for u in b.users[init["place"]["local"]] if b.events[u]["k"] in READS]!=[inp]):
            return
        e = b.events[earlier]
        seq.extend((k,earlier))
    slot = e["place"]
    if not e.get("copy_type",True) and not slot["projection"] and e.get("move_out"):
        name = b.root(slot["local"])
        if name:
            return name,seq


@dataclass
class Use:
    op: int
    address: int
    place: str
    kind: str
    rows: list
    words: tuple
    via: tuple = ()
    consumer: object = None

    def anchors(self,b):
        n = self.consumer.result if self.consumer else self.op
        line = written_row(b,n)
        if written_row(b,self.op)!=line:
            return
        notes = [t for t in b.lines[line] if note(b,t.m,self.address)]
        if notes:
            yield from notes
        elif self.consumer:
            yield from (t for t in b.lines[line] if result_mark(b,t.m,self.consumer))

    def read(self,b,t,style):
        expected = self.words[style]
        words = t.words[style]
        witness = self.consumer.result if self.consumer else self.op
        # A prior assertion success or a completed iteration is not
        # an arm containing this statement. Check the compiler's HIR
        # extent as well as the switch predecessor of the operation.
        a,z = b.site(witness)["span"]
        block = b.events[witness]["at"][0]
        cases = outcomes(b,block)
        paths = []
        for choice in cases:
            split = b.sites[loc(b.blocks[choice[2]]["end"])]
            x,y = split["callsite"]
            if cycle(b,block) or any(
                    r[4]==b.owner and r[0]<=a<z<=r[1] and r[7]<=x<y<=r[8]
                    for r in b.d.hir["leg"]):
                paths.append(choice)
        for pos in range(len(words)-len(expected)+1):
            idx = pos
            while idx and not words[idx][0]:
                idx -= 1
            path = words[idx][0]
            if (paths and not path) or not check_path(b,witness,t.m,path):
                continue
            for k,phrase in enumerate(expected,pos):
                prefix,body = words[k]
                if prefix and phrase[0].isupper() and not self.consumer:
                    phrase = phrase[0].lower()+phrase[1:]
                if phrase!=body or (k!=pos and prefix):
                    break
            else:
                return [pos,len(expected)]


def uses(b):
    """Rebuild each access from its own statement and exact operands."""
    earlier = set()
    for j,row in enumerate(b.rows):
        e = b.events[j]
        if (row["lane"]!="normal" or e["k"] not in {"Assignment","Copy"} | LEND
                or b.site(j)["macros"] or not b.v[e["place"]["local"]].get("static")):
            continue
        origin = address(b,j)
        if not origin or not (name:=describe(b,j)):
            continue
        idx,item = origin
        ids = [idx,j]
        decl = b.d.bodies[item]["static_item"]
        if e["k"]=="Assignment" and decl["mutable"]:
            if e["place"]["projection"][:1]!=["deref"]:
                continue
            key = (item,e["at"][0],written_row(b,j))
            extra = key in earlier and len(e["place"]["projection"])==1
            if len(e["place"]["projection"])==1:
                earlier.add(key)
            owner = from_owner(b,j)
            via = ()
            if owner:
                label,via = owner
                explain = brief = f"Move from {label} to {name}."
            elif extra:
                explain = f"Another assignment writes a new value to {name}."
                brief = f"Another write to {name}."
            else:
                explain = f"This assignment writes a new value to {name}."
                brief = f"Write to {name}."
            statements = ([explain],[brief])
            if e["repr"]["glue"]:
                drop = only(q for q in b.kind["DropSite"] if b.events[q]["normal"]==e["at"]
                            and b.events[q]["place"]==e["place"] and b.events[q]["replace"]
                            and b.events[q]["glue"] and b.pred[tuple(e["at"])]=={tuple(b.events[q]["at"])})
                if drop is None or (run:=plain_drop(b,drop)) is None:
                    continue
                ids.extend((drop,run))
                statements[0].insert(0,f"The old value in {name} is dropped.")
                statements[1].insert(0,f"Old value in {name} dropped.")
            yield Use(j,idx,name,"write",ids,statements,tuple(via))
        elif e["k"]=="Copy" and e.get("copy_type") and e["op"] in ("Use","Operator"):
            yield Use(j,idx,name,"copy",ids,([f"This copies the value in {name}."],
                                           [f"Copy from {name}."]))
        elif e["k"] in LEND:
            if e["kind"]=="Shared":
                how = "immutably"
            elif decl["mutable"] and e["kind"] in ("Mut { kind: Default }","Mut { kind: TwoPhaseBorrow }"):
                how = "mutably"
            else:
                continue
            linked = borrowed_by(b,j,idx)
            if not linked:
                continue
            c,parts = linked
            words = [f"{c.target()} borrows {name} {how}."]
            yield Use(j,idx,name,"borrow",[idx]+parts,(words,words),(c.result,),c)


def accesses(b):
    if not b.d.static_decls:
        return
    groups = defaultdict(list)
    for use in uses(b):
        t = only(use.anchors(b))
        if t is not None:
            groups[t.target].append((use,t))
    for members in groups.values():
        hits = []
        for use,t in members:
            evidence = [use.read(b,t,style) for style in (0,1)]
            if not all(evidence):
                break
            hits.append((use,t,evidence))
        else:
            # A note can group a read and a write or two successive
            # writes. Do not let a surviving write take a vacated
            # citation when its predecessor or that text is removed.
            if t.m.role=="note" and any(sorted(
                    j for _,_,e in hits for j in range(e[style][0],sum(e[style])))
                    != list(range(len(t.words[style]))) for style in (0,1)):
                continue
            for use,t,evidence in hits:
                b.record(use.rows,[(t.target,*evidence)],"static "+use.kind,via=use.via,
                         unbound=t.m.role,static_note=use.address if t.m.role=="note" else None)


def inspect(d):
    """Check the physical note even if no inventory row was credited."""
    ts = list(pointer_targets(d))
    checks = defaultdict(list)
    for raw in d.bodies.values():
        if not any(x.get("static") for x in raw["vars"]):
            continue
        b = Body(d,raw,ts)
        for use in uses(b):
            for t in use.anchors(b):
                checks[t.target].append((b,use,t))
    for target,m in enumerate(d.marks):
        if m.role!="note" and target not in checks:
            if m.id.endswith(":note") or any(" borrows the static " in x for x in m.words):
                for style in (0,1):
                    d.flag(m,"static access","unresolved consuming mark",style)
            continue
        for style in (0,1):
            covered = []
            for b,use,t in checks[target]:
                slot = use.read(b,t,style)
                if slot:
                    covered.extend(range(slot[0],sum(slot)))
                    d.stats["static access phrases"] += 1
                else:
                    d.flag(m,"static access",(b.body,use.op,use.kind,use.place),style)
            if m.role=="note":
                reading = only(t for t in ts if t.target==target)
                if not reading or sorted(covered)!=list(range(len(reading.words[style]))):
                    d.flag(m,"static access","missing item, row, operation or mark",style)
