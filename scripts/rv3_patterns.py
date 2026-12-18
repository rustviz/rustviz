"""Operands obtained by projecting or unwrapping an unnamed result."""
from rv3_borrows import issue_store, edge_matches
from rv3_calls import call
from rv3_contact import anchors, column, on_site, qualifier, ref_kind
from rv3_observe import only, quote, READS
from rv3_paths import lowered, check_path
from rv3_transfers import using, payload, noncopy


def read_through(b,i,n,l,origin):
    """A shared reference to a static, or a borrow through Index."""
    e = b.events[n]
    slot = e["place"]["local"]
    val = b.v[slot]
    if (e["k"]!="Copy" or not e["copy_type"] or not val["immutable_ref"]
            or not b.reaches(origin,n) or b.events[origin]["place"]["projection"]):
        return
    if val.get("static") and b.events[origin].get("constant"):
        item = val.get("item")
        if not item or item!=b.source(origin) or not b.v[l]["immutable_ref"]:
            return
        for t,name in anchors(b,l):
            if not on_site(b,i,t.m):
                continue
            hit = t.match(quote(name+" now holds a copy of the immutable reference in the static "+item+"."),
                          quote(name+" gets a copy of static "+item+"."),context=qualifier(b,i))
            if hit:
                b.record([i,n,origin],[hit],"copy through address of named static")
                return
        return
    if not b.scratch(slot):
        return
    c = call(b,origin)
    index = only(x for x in b.d.hir["operation"] if x[4]==b.owner and x[-1]=="index"
                 and list(x[:2])==b.site(i)["span"])
    if (not c or not index or c.block["callee"]!="std::ops::Index::index"
            or c.block.get("call_source")!="OverloadedOperator" or 1 not in c.args
            or len(c.block["arguments"])!=2
            or c.block["arguments"][1]["span"]!=list(index[10:12])):
        return
    receiver = b.definition(c.args[1])
    if receiver is None or b.site(receiver)["span"]!=list(index[6:8]):
        return
    lender = only(j for j in b.peers(b.events[receiver]["at"],"Borrow")
                  if issue_store(b,j)==receiver and b.events[j]["kind"]=="Shared")
    if lender is None or b.events[lender]["place"]["projection"]:
        return
    place = b.events[lender]["place"]
    finish = only(j for j in b.peers(e["at"],"LoanEnd",place) if edge_matches(b,lender,j))
    for t,name in anchors(b,l):
        if not on_site(b,i,t.m):
            continue
        for u,base in anchors(b,place["local"]):
            if not on_site(b,lender,u.m):
                continue
            source = u.match(quote(b.source(i)+" borrows "+base+" immutably for "+name+"."),
                             quote(b.source(i)+" borrows "+base+" immutably for "+name+"."),
                             context=qualifier(b,lender))
            dest = t.match(quote(name+" now holds a copy of the value selected by indexing "+base+"."),
                           quote(name+" gets a copy from indexing "+base+"."),context=qualifier(b,i))
            if not source or not dest:
                continue
            b.record([lender,receiver,c.args[1]],[source],"receiver borrowed by indexing operation")
            b.record([i,n,origin],[source,dest],"copied the result of indexing",
                         via=(lender,))
            if finish is not None and on_site(b,finish,u.m):
                duration = u.match("[Tt]he immutable borrow of "+quote(base)+" ends here[.]",
                                   "[Tt]he immutable borrow of "+quote(base)+" ends[.]",context=qualifier(b,finish))
                if duration:
                    b.record([finish],[source,duration],"index borrow ends after the copy")
            return


def selected(b,i,n,l,j):
    parts = payload(b,n)
    if not parts or not b.reaches(j,n):
        return
    case,pos,v,_,tail = parts
    c = call(b,j)
    if (pos or tail or v["arity"]!=1 or not c or
            not b.scratch(b.events[n]["place"]["local"]) or not c.written):
        return
    if b.events[n]["k"]=="Copy" and b.events[n]["copy_type"]:
        phrase = "a copy from "
    elif noncopy(b.events[n]):
        phrase = "a value moved from "
    else:
        return
    for t,name in anchors(b,l):
        if not on_site(b,i,t.m):
            continue
        for fn in c.names():
            result = phrase+"the "+v["name"]+" payload of "+fn+"’s result."
            hit = t.match(quote(name+" now holds "+result),quote(name+" gets "+result),
                          context=qualifier(b,i))
            if hit:
                b.record([i,n,j],[hit],"pattern selects field of returned variant")
                return


def feed(b,index):
    """Relate a TryBranch call to the complete written operand."""
    c = call(b,index)
    if (not c or c.block.get("lang")!="TryBranch" or c.block["callee"]!="std::ops::Try::branch"
            or set(c.args)!={1} or len(c.block["arguments"])!=1):
        return
    a,z = c.site["span"]
    if (a,z,c.site["line"],c.site["line"],b.owner) not in b.d.hir["question"]:
        return
    arg = c.args[1]
    maker = b.definition(arg)
    if maker is None or b.site(maker)["span"]!=c.block["arguments"][0]["span"]:
        return
    inner = call(b,maker)
    if not inner or not inner.written or not (a<=inner.written[0]<inner.written[1]<=z):
        return
    return c,arg,inner


def residual(b,start,op,tag):
    """A failure statement must reach _0 via the actual residual call."""
    src = b.events[start]["place"]
    l = src["local"]
    for j in b.users[l]:
        if b.events[j]["k"] not in READS or b.events[j]["place"]!=src or not b.reaches(start,j):
            continue
        stage = only(k for k in b.peers(b.events[j]["at"],"Assignment") if using(b,k)==j)
        if stage is None:
            continue
        item = b.events[stage]["place"]["local"]
        for read in b.users[item]:
            if b.events[read]["k"] not in READS or b.definition(read)!=stage:
                continue
            c = call(b,read)
            if (not c or c.args.get(1)!=read or c.block.get("lang")!="FromResidual"
                    or c.block["callee"]!="std::ops::FromResidual::from_residual"
                    or b.events[c.result]["place"]!=dict(local=0,projection=[])
                    or c.site["span"]!=op.site["span"]):
                continue
            expected = "std::option::Option<" if tag=="None" else "std::result::Result<"
            if b.v[0]["ty"].startswith(expected):
                return [start,j,stage,read,c.result]


def questions(b):
    groups = {}
    for start in b.kind["Assignment"]:
        index = using(b,start)
        if index is None:
            continue
        e = b.events[index]
        p = e["place"]
        if (not p["projection"] or "downcast" not in p["projection"][0]
                or not b.scratch(p["local"])):
            continue
        dest = b.events[start]["place"]
        if (dest["projection"] or "Desugaring(QuestionMark)" not in
                b.v[dest["local"]].get("pattern",{}).get("lowering",())):
            continue
        j = only(b.defs[p["local"]])
        parts = payload(b,index)
        if j is None or not parts or not b.reaches(j,index):
            continue
        case,pos,v,_,tail = parts
        if pos or tail or v["arity"]!=1 or not lowered(b,case,"QuestionMark"):
            continue
        groups.setdefault(j,{}).setdefault(v["name"],[]).append((start,index))
    for j,arms in groups.items():
        positive = only(arms.get("Continue",()))
        negative = only(arms.get("Break",()))
        feed_in = feed(b,j)
        if not positive or not negative or not feed_in:
            continue
        c,arg,maker = feed_in
        use = b.events[arg]
        ty = use["type"]
        if ty.startswith("std::option::Option<"):
            tag,condition,returns = "None","If the option is None, ","None"
        elif ty.startswith("std::result::Result<"):
            tag,condition,returns = "Err","If the result is Err, ","an error"
        else:
            continue
        failure = residual(b,negative[0],c,tag)
        first,read = positive
        l = b.events[first]["place"]["local"]
        if len(b.defs[l])!=1:
            continue
        for r in b.users[l]:
            if (b.events[r]["k"] not in READS or b.events[r]["place"]!=b.events[first]["place"]
                    or not b.reaches(first,r)):
                continue
            i = only(k for k in b.peers(b.events[r]["at"],"Assignment") if using(b,k)==r)
            if i is None or b.events[i]["place"]["projection"]:
                continue
            dest = b.events[i]["place"]["local"]
            if not b.root(dest):
                continue
            copied = all(b.events[q]["k"]=="Copy" and b.events[q]["copy_type"] for q in (read,r))
            moved = all(noncopy(b.events[q]) for q in (read,r))
            if not copied and not moved:
                continue
            kind = ref_kind(b.v[dest])
            if kind:
                what = "the "+kind+" reference "+("copied" if copied else "moved")
            else:
                what = "a copy" if copied else "a value moved"
            for t,name in anchors(b,dest):
                if not on_site(b,i,t.m):
                    continue
                tail = what+" from the success payload of ?."
                hit = t.match(quote(name+" now holds "+tail),quote(name+" gets "+tail),
                              context=qualifier(b,i,distinguish=True))
                if hit:
                    b.record([read,first,r,i],[hit],"payload on success of the question mark")
                    break
            for t in b.overlays[1,dest]:
                if t.m.role!="fn" or t.m.endpoints[0] or not on_site(b,j,t.m) or not column(b,dest,t.m,1):
                    continue
                def appropriate(m,seq,k,width):
                    return seq[k][0]==condition or (bool(seq[k][0]) and check_path(b,negative[1],m,seq[k][0]))
                for fn in maker.names():
                    action,short = ("goes","Transfer of") if use["copy_type"] else ("moves","Move from")
                    if not use["copy_type"] and not noncopy(use):
                        continue
                    launched = t.match("[Tt]he result of "+quote(fn+" "+action+" to the ? operator."),
                                       quote(short+" "+fn+"’s result to the ? operator."),context=qualifier(b,j))
                    if not launched:
                        continue
                    b.record([maker.result,arg],[launched],"result supplied to question mark",
                         via=(i,))
                    failed = t.match(quote("? returns "+returns+" to the caller."),
                                     quote("? returns "+tag+"."),context=appropriate)
                    if failure and failed:
                        b.record([negative[1],*failure],[launched,failed],"residual on exact early-return path",
                         via=(i,maker.result,))
                    break


def patterns(b):
    questions(b)
    for i in b.kind["Assignment"]:
        p = b.events[i]["place"]
        l = p["local"]
        if p["projection"] or not b.root(l) or b.rows[i]["rule"] or b.reasons[i]:
            continue
        n = using(b,i)
        if n is None:
            continue
        src = b.events[n]["place"]
        k = only(b.defs[src["local"]])
        if k is None or not src["projection"]:
            continue
        if src["projection"]==["deref"]:
            read_through(b,i,n,l,k)
        elif "downcast" in src["projection"][0]:
            selected(b,i,n,l,k)
