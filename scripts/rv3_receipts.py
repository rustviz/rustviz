"""Assignments at the point the destination actually obtains the value.

An aggregate has one writer, and one operand per non-constant slot.
A caption about the shape or type of the result can explain the writer.
Each argument still needs an independent account of its transfer.
"""
from bisect import bisect_right
import re

from rv3_borrows import issue_store, macro_call
from rv3_calls import call
from rv3_contact import anchors, column, indefinite, lane, on_site, qualifier
from rv3_observe import only, quote, LEND, READS
from rv3_paths import written_row
from rv3_results import result_names


def binding_end(b, i, binding):
    decl = b.d.decls.get(binding)
    a,z = b.site(i)["callsite"]
    if decl and decl[0] <= a < z <= decl[1]:
        return decl[3]


def stored(b, i, m):
    site = b.site(i)
    a,z = site["callsite"]
    if not lane(b,i,m):
        return False
    bound = binding_end(b,i,m.binding)
    end = bisect_right(b.d.offs,z-1)
    if bound and b.events[i].get("aggregate") and end > written_row(b,i):
        return m.line == bound
    return m.line == written_row(b,i)


def inputs(b,i):
    """Return a complete mapping from non-literal product slots to MIR operands."""
    e = b.events[i]
    agg = e.get("aggregate")
    if not agg or e["op"]!="Aggregate":
        return
    count = agg["arity"]
    constants = set(agg.get("constants",()))
    if not constants <= set(range(count)):
        return
    actual = {}
    for j in b.peers(e["at"],READS):
        read = b.events[j]
        idx = read["ordinal"]
        if read["op"] != "Aggregate" or idx in actual or idx in constants:
            return
        actual[idx] = j
    if constants | actual.keys() == set(range(count)):
        return actual


def article(ty):
    return ("an " if ty.startswith(("i","a","e","o","A","E","I","O")) else "a ")+ty


def aggregate_phrases(b,i,parts):
    e = b.events[i]
    agg = e["aggregate"]
    kind,n = agg["kind"], agg["arity"]
    singular = "element" if kind=="array" else "field"
    count = str(n)+" "+singular+("s" if n!=1 else "")
    if kind=="closure":
        yield "now holds a closure", "holds a closure", []
        return
    if kind in ("struct","enum"):
        adt = agg["adt"]
        if len(agg["fields"])!=n or (e["type"].partition("<")[0].split("::")[-1]!=adt):
            return
        if kind=="struct":
            yield "now owns "+article(adt), "owns a new "+adt, []
            via = []
            for idx,j in parts.items():
                origin = b.definition(j)
                mac = macro_call(b,origin) if origin is not None else None
                if mac and mac[1]=="dbg" and b.source(origin).startswith("dbg!"):
                    via.append((idx,j,origin))
            if len(via)==1:
                idx,j,origin = via[0]
                tail = " with "+agg["fields"][idx]
                lead = "owns "+article(adt)+tail
                yield ("now "+lead+" set by the dbg! expression",
                       lead+" from the dbg! expression",[origin,j])
            term = "a struct of type "+adt
        else:
            if not n:
                yield "now holds "+article(adt), "holds "+article(adt), []
            if (e["type"]=="std::option::Option<std::string::String>" and
                    agg["name"]=="Some" and n==1):
                yield "now owns Some(String)", "owns Some(String)", []
            term = "the "+agg["name"]+" variant"
    elif kind in ("array","tuple"):
        term = "an array" if kind=="array" else "a tuple"
    else:
        return
    for tail in ("", " from constants") if not parts and n else ("",):
        yield "now holds "+term+" with "+count+tail, "holds "+term+" ("+count+")", []


def single_phrases(b,i):
    e = b.events[i]
    l = e["place"]["local"]
    var = b.v[l]
    ty = var["ty"]
    if e["op"]=="Ref":
        j = only(b.peers(e["at"],LEND))
        if (j is None or issue_store(b,j)!=i or not var["ref"] or
                var["immutable_ref"] != (b.events[j]["kind"]=="Shared")):
            return
        # This says what the variable contains. It cannot vouch for
        # who lent the data or when they are released.
        yield "now holds "+indefinite(var),"gets "+indefinite(var),[]
    if ty=="&str" and (e["constant"] or e["op"]=="Ref"):
        if any(x[4]==b.body and list(x[:2])==b.site(i)["span"] for x in b.d.hir["literal"]):
            yield ("now holds an immutable reference to a string literal",
                   "holds a string literal",[])
    if e["op"] not in ("Use","Operator","Cast"):
        return
    if e["constant"] and var["copy_type"] and re.fullmatch(r"\w+",b.source(i)):
        yield "now holds a copy of "+b.source(i),"gets a copy of "+b.source(i),[]
    if re.fullmatch(r"(?:[iu](?:8|16|32|64|128|size)|f(?:32|64)|bool|char)",ty):
        yield "now holds "+article(ty),"holds "+article(ty),[]


def receipt(b,i,t,label,parts):
    choices = aggregate_phrases(b,i,parts) if parts is not None else single_phrases(b,i)
    for explain,brief,extra in choices:
        end = binding_end(b,i,t.m.binding)
        if end and end>t.m.line:
            for idx,physical in b.d.physical.items():
                if physical!=end:
                    continue
                tail = " once the let ends on L"+str(idx)+"."
                hit = t.match(quote(label+" "+explain.removeprefix("now ")+tail),
                              quote(label+" "+brief+tail),context=qualifier(b,i))
                if hit:
                    return hit,extra
        else:
            hit = t.match(quote(label+" "+explain+"."),quote(label+" "+brief+"."),
                          context=qualifier(b,i))
            if hit:
                return hit,extra


def part_name(b,i,idx,m):
    e = b.events[i]
    l = e["place"]["local"]
    agg = e["aggregate"]
    label = column(b,l,m,1,field=True)
    if not label or not 0 <= idx < agg["arity"]:
        return
    root = label.partition(".")[0]
    if agg["kind"] in ("struct","tuple"):
        field = agg["fields"][idx] if agg["kind"]=="struct" else str(idx)
        name = root+"."+field
        verified = b.d.members[b.binding(m,m.endpoints[1])].get((idx,))
        if label in (root,name) and verified in (None,field):
            return name
    if agg["kind"]!="enum" or label!=root:
        return
    title = agg["name"]
    if agg["arity"]==1:
        if title=="Some" and e["type"]=="std::option::Option<std::string::String>":
            return "the String in "+root
        return "the "+title+" payload of "+root
    words = ("first","second","third","fourth","fifth")
    if idx<len(words):
        return "the "+words[idx]+" field of "+title+"(…) in "+root


def constructed_from(b,i,parts):
    from rv3_arguments import operator
    from rv3_sums import sum_slot

    dest = b.events[i]["place"]["local"]
    for idx,read in parts.items():
        e = b.events[read]
        start = b.definition(read)
        if (start is None or b.events[start]["k"]!="CallResult" or
                e["k"]!="Move" or e["copy_type"] or not e["move_out"]):
            continue
        c = call(b,start)
        if not c:
            continue
        for t in b.overlays[1,dest]:
            if t.m.role!="arrow" or t.m.endpoints[0] or not on_site(b,start,t.m):
                continue
            name = part_name(b,i,idx,t.m)
            if not name:
                continue
            if operator(b,c)=="+":
                citation = sum_slot(b,c,t,i,read,idx)
            else:
                citation = only(hit for fn in result_names(b,c) if (hit:=t.match(
                    quote("The value returned by "+fn+" moves to "+name+"."),
                    quote("Move from "+fn+"’s result to "+name+"."),context=qualifier(b,start))))
            if citation:
                b.record([start,read],[citation],"call result placed in aggregate slot "+str(idx),via=(i,))
                break


def receipts(b):
    for i in b.kind["Assignment"]:
        e = b.events[i]
        l = e["place"]["local"]
        if b.rows[i]["rule"] or e["place"]["projection"] or not b.root(l):
            continue
        parts = inputs(b,i)
        if parts is not None:
            constructed_from(b,i,parts)
        for t,label in anchors(b,l):
            if not stored(b,i,t.m):
                continue
            if any(j!=i and b.events[j]["place"]==e["place"] and stored(b,j,t.m) for j in b.defs[l]):
                continue
            match = receipt(b,i,t,label,parts)
            if match:
                cite,others = match
                b.record([i,*others],[cite],"new contents of binding",
                         rows={binding_end(b,i,t.m.binding):"completion of aggregate initializer"})
                break
