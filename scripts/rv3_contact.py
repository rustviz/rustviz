"""Source names and physical endpoints for the independent reader."""
import re

from rv3_departures import routes
from rv3_paths import check_path, written_row


def column(b, local, m, endpoint=None, *, field=False):
    if endpoint is None:
        h = m.handle
        if m.binding != b.binding(m,h) or b.d.columns.get(h) != m.column:
            return
    else:
        if m.role not in ("arrow", "fn") or len(m.endpoints) != 2:
            return
        h = m.endpoints[endpoint]
    binding = b.binding(m,h)
    if not binding or binding.local != local or binding.body != b.body:
        return
    label = b.d.columns.get(h)
    if not label:
        return
    name = b.root(local)
    if not name or not re.fullmatch(re.escape(name)+r"[₀-₉]*", label.lstrip("*").split(".")[0]):
        return
    if field:
        return label
    return label if re.fullmatch(re.escape(name)+r"[₀-₉]*", label) else None


def anchors(b, l, roles=("dot",), ends=()):
    for t in b.participants[l]:
        if t.m.role in roles and (name := column(b, l, t.m)):
            yield t, name
    for end in ends:
        for t in b.overlays[end,l]:
            if t.m.role == "arrow" and (name := column(b, l, t.m, end)):
                yield t, name


def lane(b, n, m, *, anchor=True):
    if not m.lane:
        return True
    span = b.site(n)["callsite"] if anchor else None
    return routes(b.d, b.raw).lane(m, span)


def on_site(b, n, m, *, anchor=True):
    return m.line == written_row(b, n) and lane(b, n, m, anchor=anchor)


def qualifier(b, n, departure=None, *, distinguish=False):
    def check(m, seq, i, width):
        if any(prefix for prefix, _ in seq[i+1:i+width]):
            return False
        prefix = seq[i][0]
        if distinguish and not prefix:
            return False
        return check_path(b, n, m, prefix, departure)
    return check


def ref_kind(v):
    if v["ref"]:
        return "immutable" if v["immutable_ref"] else "mutable"


def indefinite(v):
    kind = ref_kind(v)
    return dict(immutable="an immutable reference", mutable="a mutable reference").get(kind, "a value")


def field_at(members, indices):
    """HIR maps *complete* index paths to complete field names.
    Resolve one field only if its whole parent path agrees."""
    if not indices or indices not in members:
        return
    names=members[indices].split(".")
    if len(names)==len(indices) and all(
            members.get(indices[:k])==".".join(names[:k]) for k in range(1,len(indices))):
        return names[-1]


def access_name(b, n, m, endpoint=None):
    """Denotation of a MIR place read through a resolved display column."""
    event = b.events[n]
    p = event["place"]
    l = p["local"]
    displayed = column(b,l,m,endpoint,field=True)
    if not displayed:
        return
    h = m.endpoints[endpoint] if endpoint is not None else m.handle
    owner = b.binding(m,h)
    label = displayed.lstrip("*").partition(".")[0]
    members = b.d.members[owner]
    path = ()
    fields = event.get("fields")
    for idx, step in enumerate(p["projection"]):
        if step == "deref":
            label = "*"+label
        elif isinstance(step,dict) and "field" in step:
            name = fields[len(path)] if fields and len(path)<len(fields) else None
            path += (step["field"],)
            if path in members:
                spelling=field_at(members,path)
                if spelling is None or name and name!=spelling:
                    return
                name = spelling
            if not name and idx+1 == len(p["projection"]):
                # A reference's referent may not own a field column.
                # Tie the byte span of the access to the actual HIR
                # use of its base and exact resolved binder.
                x,y = b.site(n)["span"]
                spellings = {str(f) for a,z,_,_,body,_,base,end,_,_,f in b.d.hir["field"]
                             if body==b.owner and z==y and
                             (a==x or (a>x and b.d.source[x:a].strip() in (b"&",b"&mut")
                                       and any(addr[:2]==(x,y) and addr[4]==body for addr in b.d.hir["address"])))
                             and any(
                                 (u[0],u[1],u[4],u[5],u[6])==(base,end,body,owner.start,owner.stop)
                                 for u in b.d.hir["use"])}
                if len(spellings)==1:
                    name,=spellings
            if name is None:
                return
            label = label.lstrip("*")+"."+str(name)
        else:
            return
    if displayed not in (label, label.lstrip("*"), label.lstrip("*").partition(".")[0]):
        return
    return label


def resolved_use(b,l,span,exact):
    names=[m for m in b.v[l].get("names",()) if not m["place"]["projection"]]
    if len(names)!=1:
        return False
    start,stop=span
    a,z=names[0]["source"]["span"]
    # The debug variable covers "mut first" while HIR resolves a
    # use to the identifier itself. Check the binding token too.
    sites={(r[5],r[6]) for r in b.d.hir["use"] if r[4]==b.owner and r[-1]==names[0]["name"]
           and a<=r[5]<r[6]<=z and (list(r[:2])==span if exact else start<=r[0]<r[1]<=stop)}
    return len(sites)==1 and any(v.body==b.body and v.local==l and (v.start,v.stop) in sites
                                for v in b.addressed.values())
