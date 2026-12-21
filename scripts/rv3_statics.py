"""Read a declaration in its own rustc body, never through a caller.

The header and dot must both be reachable. Keep the operation's citation
on the declaration, with the exact link from that header to the source
identifier as a prerequisite. Constants, expansion products and static
addresses in the user of a static do not declare the item.
"""
import re

from rv3_calls import call
from rv3_observe import Body, only, pointer_targets, quote
from rv3_receipts import inputs


def attached(b, item):
    d = b.d
    declaration = d.static_decls[b.body]
    token = item["token"]
    name = item["name"]
    span = (declaration.start, declaration.stop)
    line = declaration.line
    start,end = item["item"]["span"]
    src = b.raw["source"]
    a,z = src["span"]
    if (b.raw["hidden_owner"] or item["nested"] or src["macros"]
            or token["macros"] or item["item"]["macros"]
            or tuple(token["span"])!=span or src["line"]!=line
            or not start <= a <= span[0] < span[1] <= z <= end
            or d.source[span[0]:span[1]].decode().removeprefix("r#")!=name
            or name!=declaration.name or declaration.body!=b.body or declaration.local!=0
            or not b.raw["kind"].startswith("Static ")
            or ("mutability: Mut," if item["mutable"] else "mutability: Not,") not in b.raw["kind"]):
        return
    headline = only(t.m for t in b.participants[0] if t.m.role=="header")
    if (not headline or not headline.hit or headline.binding!=declaration
            or headline.column!=name or headline.line or headline.end or headline.lane):
        return
    h = headline.handle
    if span not in d.tokens.get(h,()) or d.chosen.get(h)!=declaration:
        return
    title = name + (", mutable static" if item["mutable"] else ", immutable static")
    if headline.words != [title,title]:
        return
    receipt = only(t for t in b.participants[0] if t.m.role=="dot" and t.m.line==line)
    if not receipt:
        return
    m = receipt.m
    if (m.lane or not m.hit or m.end!=line or m.handle!=h or m.binding!=declaration
            or m.column!=name or m.symbols!=headline.symbols):
        return
    # Verify both actual center coordinates. A data-rv-line attribute
    # cannot locate a circle whose drawing has moved to a different row.
    nodes = [n for n in d.panel.iter() if n.get("data-hash")==h]
    label = only(n for n in nodes if n.get("data-rv-kind")=="header")
    dot = only(n for n in nodes if n.get("data-rv-kind")=="dot" and
               d.physical.get(int(n.get("data-rv-line","0")))==line)
    if (label is None or dot is None or not dot.tag.endswith("circle")
            or dot.get("cx")!=label.get("x") or not dot.get("cx")
            or d.baselines.get(line)!=int(dot.get("cy","-6"))+5
            or int(label.get("y","-1"))<0 or int(label.get("y"))>=int(dot.get("cy"))
            or (label.get("data-rv-var"),"")!=m.symbols
            or dot.get("data-rv-var")!=label.get("data-rv-var")):
        return
    return receipt


def initial(b, i):
    e = b.events[i]
    v = b.v[0]
    ty = v["ty"]
    a,z = b.site(i)["span"]
    item = b.raw["static_item"]
    x,y = item["item"]["span"]
    if (e["place"]!={"local":0,"projection":[]} or b.site(i)["macros"]
            or re.sub(r"'\?\d+ ", "", e.get("type") or "")!=ty
            or not x <= a < z <= y or not b.blocks[e["at"][0]]["real"]):
        return
    if e["k"]=="CallResult":
        c = call(b,i)
        if (c and c.written and c.written[:2]==(a,z) and c.target() in c.names()
                and not b.blocks[e["successor"][0]]["cleanup"]):
            name = c.target()
            # An associated constructor on a qualified result type is
            # shown with the type and member. The resolved callee must
            # be exactly that inherent method of the returned ADT.
            root = ty.split("<",1)[0]
            if (c.written[-1]=="call" and c.written[-2]==0 and e.get("arity")==0
                    and not c.args and not e.get("callable") and c.block.get("call_source")=="Normal"
                    and name==root+"::"+c.function and "::" in root
                    and re.fullmatch(re.escape(root)+r"::(?:<[A-Z](?:, [A-Z])*>::)?"+re.escape(c.function),
                                     e["callee"])):
                name=root.rsplit("::",1)[-1]+"::"+c.function
            return "the result of " + name
        return
    if e["k"]!="Assignment":
        return
    if ty=="&str":
        if (e["op"]=="Use" and e["constant"] and v["immutable_ref"]
                and any(k[:2]==(a,z) and k[4]==b.body for k in b.d.hir["literal"])):
            return "an immutable reference to a string literal"
        return
    if ty.startswith("&[") and ty.endswith("]") and ";" not in ty and v["immutable_ref"]:
        return "an immutable reference to a slice"
    if e["op"]=="Use" and e["constant"] and ty==e["type"]:
        if re.fullmatch(r"i(?:8|16|32|64|128|size)",ty):
            return "an "+ty
        if re.fullmatch(r"f(?:8|16|32|64|128|size)",ty):
            return "a value of type "+ty
        if re.fullmatch(r"(?:u(?:8|16|32|64|128|size)|bool|char)",ty):
            return "a "+ty
    if e["op"]=="Repeat":
        size = re.fullmatch(r"\[.+; (\d+)\]",ty)
        if size and ty==e["type"]:
            n = int(size[1])
            return f"an array with {n} element"+("s" if n!=1 else "")
    a = e.get("aggregate")
    if not a or inputs(b,i) is None:
        return
    n = a["arity"]
    if a["kind"]=="array" and ty.endswith("; %d]"%n):
        return f"an array with {n} element"+("s" if n!=1 else "")
    if (a["kind"]=="struct" and a["adt"]==ty.split("<")[0].split("::")[-1]
            and a["adt"]==a["name"] and len(a["fields"])==n):
        return "a struct of type %s with %d field"%(a["adt"],n)+("s" if n!=1 else "")


def constant_fields(b, i, name, seen):
    """Derive a set of fully qualified constant slots, including inner records."""
    if i in seen:
        return
    seen.add(i)
    a = b.events[i].get("aggregate")
    if not a or a["kind"] not in ("array","struct"):
        return
    slots = inputs(b,i)
    if slots is None:
        return
    for idx in range(a["arity"]):
        if a["kind"]=="array":
            goal = name + "[%d]"%idx
        else:
            if len(a["fields"])!=a["arity"]:
                return
            goal = name+"."+a["fields"][idx]
        if idx in a["constants"]:
            yield goal
        elif (j:=b.definition(slots[idx])) is not None:
            yield from constant_fields(b,j,goal,seen)


def statics(b):
    item = b.raw.get("static_item")
    i = only(b.defs[0])
    if not item or i is None:
        return
    seen = attached(b,item)
    content = initial(b,i)
    if not seen or not content:
        return
    text = item["name"] + (" initially" if item["mutable"] else "") + " holds " + content + "."
    hit = seen.match(quote(text), quote(text), context=lambda m,s,j,k:not s[j][0])
    if not hit:
        return
    slots = set(constant_fields(b,i,item["name"],set()))
    for style,(j,_) in enumerate(hit[1:]):
        for pos,(cond,line) in enumerate(seen.words[style]):
            if pos==j:
                continue
            if cond or not any(line==("Store a constant in "+n+"." if style else n+" receives a constant.")
                               for n in slots):
                return
    b.record([i],[hit],"initial contents at static declaration",
             rows={seen.m.line:"declaration of the initialized static"})


def inspect(d):
    targets = list(pointer_targets(d))
    for owner,declaration in d.static_decls.items():
        b = Body(d,d.bodies[owner],targets)
        statics(b)
        d.stats["static declarations"]+=1
        if b.conclusions:
            d.stats["verified static receipts"]+=1
        else:
            d.stats["!static"]+=1
            d.issues.append(dict(file=d.name, issue="static", line=declaration.line,
                                 column=declaration.name, body=owner,
                                 words=[t.m.words for t in b.participants[0]]))
