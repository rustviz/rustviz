"""Source names and physical endpoints for the independent reader."""
import re

from rv3_departures import routes
from rv3_paths import check_path, written_row


def formatted_iteration(d,key,columns,ref,cycle):
    """Two loops can use the same spelling on separate axes, with all
    uses hidden in format args. Recover one definition using the HIR
    binding and use, the actual MIR assignment, reborrow and StorageDead,
    and one physical column connecting those three operations.
    """
    from rv3_observe import only
    from rv3_inventory import loc
    a,z,row,last=cycle[:4]
    x,y,lo,hi=ref
    if (lo!=hi or not row<lo<last or key.line!=row
            or not a<=key.start<key.stop<=x<y<z):
        return
    r=d.bodies[key.body]
    events=[]
    for e in r["events"]:
        if e["place"]!={"local":key.local,"projection":[]}:
            continue
        block=r["blocks"][e["at"][0]]
        if block["real"] and not block["cleanup"] and not e.get("imaginary"):
            events.append((e,r["sites"][loc(e["at"])]))
    if not (only(e for e,s in events if e["k"]=="Assignment" and not s["macros"]
                 and s["span"]==s["callsite"]==[key.start,key.stop])
            and only(e for e,s in events if e["k"]=="Borrow" and s["span"]==[x,y]
                     and s["macros"] and any(t.startswith("Desugaring(FormatLiteral ")
                                            for t in s["lowering"]))
            and only(e for e,s in events if e["k"]=="ScopeEnd" and s["span"][1]==z
                     and s["callsite"]==[a,z] and s.get("ends_slot")==key.local)):
        return
    def aligned(h):
        if d.tokens[h] or h not in d.axes or d.columns[h]!=key.name:
            return False
        spine=set()
        for node in d.panel.iter():
            if node.get("data-hash")!=h or node.get("data-rv-kind")!="dot":
                continue
            line=d.physical.get(int(node.get("data-rv-line",0)))
            if line not in (row,lo,last):
                continue
            pts=[(float(n.get("cx")),float(n.get("cy"))) for n in node.iter()
                 if n.get("cx") and n.get("cy")]
            if (line in spine or line not in d.baselines
                    or pts!=[(d.axes[h],d.baselines[line]-5)] or node.get("transform")):
                return False
            spine.add(line)
        return spine=={row,lo,last}
    return only(h for h in columns if aligned(h))


def loop_declarations(d):
    """Resolve a reused column at a for-pattern declaration.

    A code token on a use can identify its column even if there is
    no token link on the pattern. A macro can also swallow the only
    use. In that case require a unique column and a complete segment
    from this definition to that use within the same lowered loop.
    """
    from collections import defaultdict
    from rv3_observe import only
    if not d.hir["cycle"]:
        return {}
    uses=defaultdict(set)
    for a,z,lo,hi,owner,x,y,*_ in d.hir["use"]:
        uses[owner,x,y].add((a,z,lo,hi))
    definitions={(owner,a,z,lo,str(name)) for a,z,lo,hi,owner,_,name in d.hir["definition"] if lo==hi}
    cycles={(owner,a,z) for a,z,_,_,owner,*_ in d.hir["cycle"]}
    slots=defaultdict(set)
    for name,keys in d.bindings.items():
        if len(keys)<2:
            continue
        columns={h for h,v in d.columns.items() if re.fullmatch(re.escape(name)+r"[₀-₉]*",v)}
        for key in keys:
            pos=key.body,key.start,key.stop
            pat=d.bodies[key.body]["vars"][key.local].get("pattern")
            if (not pat or "Desugaring(ForLoop)" not in pat["lowering"]
                    or (key.body,*pat["callsite"]) not in cycles
                    or (*pos,key.line,name) not in definitions
                    or len(d.equivalent[pos])!=1):
                continue
            a,z=pat["callsite"]
            # MIR stores the entire for pattern on each component.
            # For a proper subpattern require a token on this exact
            # HIR definition or one of its resolved uses. The loop
            # and the containing pattern alone cannot identify it.
            lo,hi=pat["span"]
            if not a<=lo<=key.start<key.stop<=hi<=z:
                continue
            refs=uses[pos]
            if (not a<=key.start<key.stop<=z or any(not a<=x<y<=z for x,y,_,_ in refs)
                    or sum(k.line==key.line for k in keys)!=1):
                continue
            tokens={(x,y) for x,y,_,_ in refs}|{(key.start,key.stop)}
            linked={h for h in columns if tokens & d.tokens[h]}
            if linked:
                h=only(linked)
            elif len(columns)>1 and (lo,hi)==(key.start,key.stop) and len(refs)==1:
                cycle=only(q for q in d.hir["cycle"] if q[:2]==(a,z) and q[4]==key.body)
                h=formatted_iteration(d,key,columns,next(iter(refs)),cycle) if cycle else None
            else:
                h=only(columns)
                use=only(refs)
                if ((lo,hi)!=(key.start,key.stop) or not h or d.columns[h]!=name
                        or not use or use[2]!=use[3] or use[2]<=key.line
                        or not any(e.get("data-rv-kind")=="bracket" and e.get("data-hash")==h
                                   and d.physical.get(int(e.get("data-rv-line",0)))==key.line
                                   and d.physical.get(int(e.get("data-rv-line-end",0)))==use[2]
                                   for e in d.panel.iter())):
                    continue
            if h and not any(k!=key and k.line==key.line for k in d.declared[h]):
                slots[h,key.line].add(key)
    return {k:only(v) for k,v in slots.items() if len(v)==1}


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
    if re.fullmatch(re.escape(name)+r"[₀-₉]*", label):
        return declaration_name(b, binding, h, label)
    if field:
        return label


def companion(b,m):
    """A reference column's child field can quote the receipt on
    its parent. Check that field against HIR on this exact binding."""
    key=m.binding
    label=column(b,key.local,m,field=True)
    if not label or not label.startswith(key.name+"."):
        return
    uses={(u[0],u[1]) for u in b.d.hir["use"] if u[4:7]==(b.owner,key.start,key.stop)}
    if any(f[4]==b.owner and f[6:8] in uses and label==key.name+"."+str(f[-1])
           for f in b.d.hir["field"]):
        return key.name


def anchors(b, l, roles=("dot",), ends=()):
    for t in b.participants[l]:
        if t.m.role in roles and (name := column(b, l, t.m)):
            yield t, name
    for end in ends:
        for t in b.overlays[end,l]:
            if t.m.role == "arrow" and (name := column(b, l, t.m, end)):
                yield t, name


def header_stroke(b, n, m):
    """A write inside a guard or condition precedes the body of its arm.

    The branch stroke covers this row even though the arm body does
    not contain the write. A stripped leg must not turn the same dot
    into a receipt on the unbranched column.
    """
    e = b.events[n]
    if (m.role != "dot" or e["k"] not in ("Assignment", "Move") or e["op"] != "Use"
            or not m.binding or m.binding.local != e["place"]["local"]
            or e["place"]["projection"]):
        return False
    x, y = b.site(n)["callsite"]
    if e["k"] != "Assignment" or not b.v[m.binding.local]["ref"]:
        # Both ends of a written assignment can have a branch
        # stroke in the condition, even if the temporary is moved
        # between different basic blocks on the way to the store.
        if not any(h[4] == b.owner and h[-1] == "assign" and
                   ((x, y) == h[10:12] if e["k"] == "Move" else (x, y) in (h[6:8], h[:2]))
                   for h in b.d.hir["operation"]):
            return False
    guards = {f"{h[5]}.{h[6]}" for h in b.d.hir["guard"] if h[4] == b.owner and h[0] <= x < y <= h[1]}
    guards.update(f"{h[5]}.0" for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "if"
                  and h[6] == 0 and h[11] <= x < y <= h[12])
    return bool(guards) and any(s.role == "branch_line" and s.handle == m.handle
                                and s.lane in guards and s.line <= m.line <= s.end
                                for s, _ in b.d.strokes)


def lane(b, n, m, *, anchor=True):
    if not m.lane:
        return not (anchor and header_stroke(b, n, m))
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

def declaration_name(b, key, h, label, *, note=None):
    """Read a qualified root only at an independently identified binding.

    The header selects the spelling, never the local. Verify a code token
    (or resolved use), exact HIR definition, displayed row and, for
    collisions there, the Unicode character column of that definition.
    The matching rule must then find that *whole* spelling in each style.
    """
    d=b.d
    if not hasattr(d,'declaration_headers'):
        d.declaration_headers={}
        for mark in getattr(d,'marks',()):
            if mark.role=='header':
                d.declaration_headers.setdefault(mark.handle,[]).append(mark)
    headers=d.declaration_headers.get(h,())
    if note is None and not any(label+'(L' in w for n in headers for w in n.words):
        return label
    if len(headers)!=1 or not headers[0].hit or key.body!=b.body:
        return
    x,z=key.start,key.stop
    if not any((a,c,owner,str(s))==(x,z,b.owner,key.name)
            for a,c,_,_,owner,_,s in d.hir['definition']):
        return
    if ((x,z) not in d.tokens[h] and not any((a,c) in d.tokens[h] and
            (owner,u,v)==(b.owner,x,z) for a,c,_,_,owner,u,v,*_ in d.hir['use'])):
        return
    raw=d.source[:x].decode()
    row=raw.count('\n')+1
    lines=[n for n,k in d.physical.items() if k==row]
    if len(lines)!=1 or d.source[x:z].decode().removeprefix('r#')!=key.name:
        return
    line=lines[0]
    col=len(raw.rsplit('\n',1)[-1])+1
    # Or-pattern alternatives can have different source ranges for
    # one MIR local. A guard slot can also share a definition with its actual local.
    duplicate=any(k.body==key.body and (k.start,k.stop)!=(x,z) and k.line==row
                  for k in d.bindings[key.name])
    choices=[f'{label}(L{line}:C{col})']
    if not duplicate:
        choices.append(f'{label}(L{line})')
    if note is not None:
        # The origin dot uses a standalone note. A joint receipt can
        # instead qualify each source in its own conditional clause.
        if not note.hit or not any(h0 and b.binding(note,h0)==key
                for h0 in note.endpoints or (note.handle,)):
            return
        for name in choices:
            where=name[len(label)+1:-1]
            subject=r'(?:Parameter )?'+re.escape(label+' on '+where)+r' (?:holds|is) '
            if (all(len(re.findall(r'(?:^|(?<=\. ))'+subject,w))==1 for w in headers[0].words)
                    and note.words[0].count(label+' was declared on '+where+'.')==1
                    and note.words[1].count(label+' from '+where+'.')==1):
                return name
        return
    def subject(name, words):
        match=r'(?:^|(?<=\. ))(?:Parameter )?'+re.escape(name)+r' (?:shadows|holds|is) '
        return len(re.findall(match,words))==1
    found=[name for name in choices if all(subject(name,w) for w in headers[0].words)]
    return found[0] if len(found)==1 else None


def action(b,t,key):
    """The last sentence can be an independent declaration note.
    Require both forms on this exact HIR participant. The action is a
    prefix, so each returned citation retains its original addresses.
    """
    from dataclasses import replace
    if (not key or key.body!=b.body or any(len(seq)<2 for seq in t.words)
            or ' was declared on ' not in t.words[0][-1][1]):
        return t
    roots=[h for h,v in b.d.columns.items() if v==key.name and
           (key.start,key.stop) in b.d.tokens[h]]
    if len(roots)!=1:
        return t
    which=declaration_name(b,key,roots[0],key.name,note=t.m)
    if not which:
        return t
    where=which[len(key.name)+1:-1]
    if ([seq[-1] for seq in t.words]!=[('',key.name+' was declared on '+where+'.'),
            ('',key.name+' from '+where+'.')]):
        return t
    return replace(t,words=[seq[:-1] for seq in t.words])
