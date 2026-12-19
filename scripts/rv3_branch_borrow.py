"""Check assignment subjects in permission hovers from HIR and MIR.

A branch stroke can describe a restriction during evaluation of its
condition. That does not put the act of borrowing inside the then arm.
"""
import re

from rv3_borrows import erased, issued
from rv3_contact import column, ref_kind, resolved_use
from rv3_departures import routes
from rv3_observe import Body, only, pointer_targets
from rv3_paths import written_row


def condition(b,m,span):
    if not m.lane or not routes(b.d,b.raw).lane(m,None):
        return False
    outer=None
    for name in m.lane.split("/"):
        leg=routes(b.d,b.raw).scopes.get(name)
        if not leg or outer and not (outer[0]<=leg[4]<leg[5]<=outer[1]):
            return False
        outer=leg
    return (outer[-1]=="if" and outer[8]<=span[0]<span[1]<=outer[9]
            and outer[10]<=m.line<=outer[11])


def transfer(b,j):
    """A typed reference written directly into the resolved LHS.
    Follow the temporary that supplies it to the *first* borrow."""
    e=b.events[j]
    slot=e["place"]["local"]
    holder=b.root(slot)
    if (e["k"]!="Assignment" or e["place"]["projection"] or not holder
            or e.get("op")!="Use" or not ref_kind(b.v[slot]) or b.site(j)["macros"]):
        return
    whole=b.site(j)["span"]
    op=only(x for x in b.d.hir["operation"] if x[4]==b.owner and x[-1]=="assign"
            and list(x[:2])==whole and x[2]==x[3])
    if not op or not resolved_use(b,slot,list(op[6:8]),True):
        return
    move=only(b.peers(e["at"],{"Move","Copy"}))
    if move is None:
        return
    arg=b.events[move]
    ty=b.v[slot]["ty"]
    if (arg["k"]!="Move" or not arg["move_out"] or arg.get("op")!="Use" or arg["ordinal"]!=0
            or arg["copy_type"]!=b.v[slot]["copy_type"] or erased(arg["type"])!=ty
            or erased(e["type"])!=ty or b.site(move)["span"]!=whole):
        return
    write=b.definition(move)
    again=issued(b,write) if write is not None else None
    if again is None:
        return
    temp=b.events[again]["place"]
    if temp["projection"]!=["deref"] or not b.scratch(temp["local"]):
        return
    first=only(b.defs[temp["local"]])
    if first is None or not b.reaches(first,again):
        return
    orig=issued(b,first)
    if orig is None:
        return
    issue=b.events[orig]
    local=issue["place"]["local"]
    subject=b.root(local)
    shared=issue["kind"]=="Shared"
    ids=[orig,first,again,write]
    if (not subject or issue["place"]["projection"] or issue["loan"] is None
            or b.events[again]["kind"]!=issue["kind"] or arg["copy_type"]!=shared
            or b.v[temp["local"]]["ty"]!=ty
            or b.v[arg["place"]["local"]]["ty"]!=ty
            or ty!=("&" if shared else "&mut ")+b.v[local]["ty"]
            or not all(b.site(i)["span"]==list(op[10:12]) and not b.site(i)["macros"]
                       and written_row(b,i)==op[2] for i in ids)
            or not any(a[:2]==op[10:12] and a[4]==b.owner for a in b.d.hir["address"])
            or not resolved_use(b,local,list(op[10:12]),False)):
        return
    return local,subject,holder,op[2],shared,whole,[*ids,j,move]


def receipt(b,proof,m):
    local,name,holder,row,shared,whole,ids=proof
    if (m.role!="branch_line" or m.line!=row or m.end!=row or m.endpoints!=(m.handle,None)
            or column(b,local,m)!=name or not condition(b,m,whole)):
        return False
    if shared:
        how,kind="immutably","immutable"
        ban=("move it, " if not b.v[local]["copy_type"] else "")+"change it or borrow it mutably"
    else:
        how,kind,ban="mutably","mutable","use it directly"
    return m.words==[
        f"When the assignment to {holder} on L{row} borrows {name} {how}, you can’t {ban} until that borrow ends.",
        f"During the {kind} borrow of {name} for {holder} on L{row}, you can’t {ban}."]


form=re.compile(r"\bWhen the assignment to |During the (?:im)?mutable borrow of [^,]+ for \w+ on L\d+,")


def inspect(d):
    pending=[m for m in d.marks if any(form.search(w) for w in m.words)]
    if not pending:
        return
    targets=list(pointer_targets(d))
    chain=[]
    for raw in d.bodies.values():
        b=Body(d,raw,targets)
        for j in b.kind["Assignment"]:
            proof=transfer(b,j)
            if proof:
                chain.append((b,proof))
    for m in pending:
        result=only(p for b,p in chain if receipt(b,p,m))
        if result is None:
            d.flag(m,"borrow by assignment","unconfirmed restriction, row, lender or holder")
        else:
            d.stats["borrow by assignment"]+=1
