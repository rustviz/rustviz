"""Follow a sum when its first destination is a compiler temporary."""
from rv3_arguments import operator_glyph, sole
from rv3_borrows import issue_store, mut_required
from rv3_calls import call
from rv3_contact import access_name, column, on_site, ref_kind, lane, qualifier
from rv3_observe import only, quote, READS
from rv3_receipts import inputs, part_name, binding_end
from rv3_replacements import plain_drop
from rv3_results import parameter, result_names
from rv3_transfers import noncopy, using


def store(b,c):
    """One actual move from the normal return slot into another place."""
    j=c.result
    n=sole(b,j,READS)
    if n is None or b.definition(n)!=j:
        return
    read=b.events[n]
    if not noncopy(read) or read["type"]!=b.events[j]["type"]:
        return
    i=only(b.peers(read["at"],"Assignment"))
    if i is None or b.events[i]["place"]["projection"]:
        return
    if using(b,i)==n:
        if b.events[i]["type"]==read["type"]:
            return i,n,None
    elif (slots:=inputs(b,i)) and slots.get(read["ordinal"])==n:
        x,y=b.site(j)["span"]
        a,z=b.site(i)["span"]
        if a<=x<y<=z:
            return i,n,read["ordinal"]


def sum_slot(b,c,t,i,n,field):
    if operator_glyph(b,c,t)!="+" or store(b,c)!=(i,n,field):
        return
    return only(hit for _,j,a,z in through_store(b,c,t.m,None)
                if (hit:=t.match(a,z,context=qualifier(b,j))))


def replacement(b,c,i,operand):
    dst=b.events[i]
    place=dst["place"]
    dest=place["local"]
    if dst["type"]!="std::string::String" or b.v[dest]["ty"]!=dst["type"]:
        return
    at=dst["at"]
    pred=only(b.pred[tuple(at)])
    if not pred or at[1]!=0:
        return
    drop=only(b.peers(pred,"DropSite",place))
    if drop is None:
        return
    e=b.events[drop]
    if not e["glue"] or not e["replace"] or e["normal"]!=at or b.site(drop)["span"]!=b.site(i)["span"]:
        return
    if e["drop_live"] and plain_drop(b,drop) is not None:
        return "replaced"
    if (place not in e["absent"] or e["drop_live"] or not e["arrivals"]
            or not all(q["absent"] and not q["any"] for q in e["arrivals"])
            or any(True for _ in b.peers(pred,"RuntimeDrop",place))):
        return
    if operand is not None and b.events[operand]["place"]==place and noncopy(b.events[operand]):
        return "restored"
    return "moved"


def through_store(b,c,m,operand):
    s=store(b,c)
    if not s or not on_site(b,c.result,m):
        return
    i,n,field=s
    e=b.events[i]
    dest=e["place"]["local"]
    arrow=m.role=="arrow" and m.symbols[0]=="+" and not m.endpoints[0]
    if field is not None:
        if not arrow or e["aggregate"]["arity"]<=field or field<0:
            return
        if dest==0:
            agg=e["aggregate"]
            if (m.endpoints[1] or m.symbols[1]!="caller" or agg["kind"]!="struct"
                    or len(agg["fields"])!=agg["arity"] or agg["adt"]!=e["type"].split("::")[-1]):
                return
            name="field "+agg["fields"][field]+" of the return value"
        else:
            name=part_name(b,i,field,m)
        if name:
            yield "result",c.result,r"[Tt]he result of \+ moves to "+quote(name+"."),r"[Mm]ove from the result of \+ to "+quote(name+".")
        return
    what=replacement(b,c,i,operand)
    if not what or not on_site(b,i,m):
        return
    if arrow and (x:=column(b,dest,m,1)):
        if what=="replaced":
            yield ("result",c.result,quote("The replacement String from + moves to "+x+"."),
                   quote("Move from the result of + to "+x+" as a replacement."))
        elif what=="restored":
            yield ("result",c.result,quote("The String from + moves to "+x+", reinitializing it."),
                   quote(x+" is initialized again with a move from the result of +."))
        else:
            yield "result",c.result,r"[Tt]he result of \+ moves to "+quote(x+"."),r"[Mm]ove from the result of \+ to "+quote(x+".")
    if m.role!="dot" or not (x:=column(b,dest,m)):
        return
    if what=="moved":
        yield ("store",i,quote(x+" now owns a String moved from the result of +."),
               quote(x+" gets a String from + (moved)."))
    elif mut_required(b,m,e["place"]):
        if what=="restored":
            yield ("store",i,[quote(x+" owns a String from + again after the move (requires mut on "+x+")."),
                              quote("This write runs no destructor for "+x+".")],
                   [quote(x+" gets a new String from + (requires mut on "+x+")."),quote("No destructor for "+x+".")])
        elif what=="replaced":
            yield ("store",i,[quote("Rust drops the old value in "+x+" before replacing it."),
                              quote(x+" now owns the replacement String moved from the result of + (requires mut on "+x+").")],
                   [quote("Old value in "+x+" dropped."),quote(x+" gets the replacement String from + (moved, requires mut on "+x+").")])


def relayed(b,c,m,operand):
    n=sole(b,c.result,READS)
    if n is None or not noncopy(b.events[n]) or b.definition(n)!=c.result:
        return
    outer=call(b,n)
    slot=b.events[n]["ordinal"]
    if not outer or outer.args.get(slot)!=n or not slot:
        return
    written=outer.argument(slot-1)
    if (not written or list(written[:2])!=c.site["span"]
            or outer.block["arguments"][slot-1]["span"]!=c.site["span"]):
        return
    if m.role=="dot" and operand is not None and on_site(b,c.result,m) and on_site(b,operand,m):
        name=access_name(b,operand,m)
        arg=parameter(outer,slot)
        if arg and name and noncopy(b.events[operand]):
            for fn in outer.names():
                yield ("relay",c.result,quote("The result of + with "+name+" moves to "+arg+" in "+fn+"."),
                       quote("Move from the result of + with "+name+" to "+arg+" in "+fn+"."))
    j=outer.result
    if (m.role=="arrow" and not m.endpoints[0] and lane(b,j,m)
            and (dest:=access_name(b,j,m,1))):
        bound=binding_end(b,j,b.binding(m,m.endpoints[1]))
        output=ref_kind(b.v[b.events[j]["place"]["local"]])
        if not output or m.line!=bound:
            return
        for fn in outer.names():
            if m.symbols[0]==fn:
                yield ("consumer",j,quote(dest+" receives "+fn+"’s "+output+" reference, with the result of + moved into "+fn+"."),
                       quote(dest+" gets "+fn+"’s result (move the result of + to "+fn+")."))


def adjusted_inputs(b,c,m):
    """Two call results can meet on the same operator glyph."""
    if m.role!="fn" or any(m.endpoints) or m.symbols[0]!="+" or not on_site(b,c.result,m):
        return
    start,end=[q["span"] for q in c.block["arguments"]]
    if not any(start[1]<=x<z<=end[0] and b.d.source[x:z]==b"+" for x,z in b.d.tokens[m.handle]):
        return
    left,right=c.args.get(1),c.args.get(2)
    if left is None or right is None or not noncopy(b.events[left]):
        return
    maker,adjust=b.definition(left),b.definition(right)
    if maker is None or adjust is None or sole(b,maker)!=left or sole(b,adjust)!=right:
        return
    a=call(b,maker)
    if a and a.result==maker and a.written and a.site["span"]==start:
        for fn in result_names(b,a):
            yield ("input",maker,quote("The result of "+fn+" moves to +."),quote("Move from "+fn+"’s result to +."))
    i=only(b.peers(b.events[adjust]["at"],"Borrow"))
    if i is None or issue_store(b,i)!=adjust or b.events[i]["kind"]!="Shared":
        return
    p=b.events[i]["place"]
    j=only(b.defs[p["local"]])
    if j is None or p["projection"]!=["deref"] or sole(b,j)!=i or b.events[j]["k"]!="CallResult":
        return
    r=call(b,j)
    if (r and r.block["callee"]=="std::ops::Deref::deref" and r.block["call_source"]=="OverloadedOperator"
            and r.site["span"]==b.site(i)["span"]==end and 1 in r.args
            and b.events[r.args[1]]["type"].endswith(" std::string::String")
            and all(b.events[k]["type"].endswith(" str") for k in (j,adjust,right))):
        yield ("slice",i,quote("+ reborrows the resulting slice immutably."),
               quote("Immutable reborrow of the resulting slice for +."))
