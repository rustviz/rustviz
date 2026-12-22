"""Verify the access boundary of a value carrying an invalidated loan.

G114, G122. Separate ownership from permission to use the holder. Require
rustc to accept the read on the near side and identify a borrow conflict
on the far side. A caption gives a hypothesis, never its own evidence.
"""
from dataclasses import replace
import re

CLAIM = re.compile(r"You can’t use (?:this value of )?(\S+) after (.+?) on L(\d+)\. "
                   r"That would keep (\S+) (mutably|immutably) borrowed"
                   r"(?: across (?:the (call|move|assignment|read)|that ((?:im)?mutable) borrow|(that borrow)))?\.")


PRINT_PAIR = re.compile(
    r"You can’t use (\S+) after (e?print(?:ln)?!) on L(\d+)\. "
    r"That (would|could) keep (\w+) or (\w+) mutably borrowed across the call\.$")
POSSIBLE = re.compile(
    r"You can’t use (\S+) after (\w+) on L(\d+)\. "
    r"That could keep (\*?\w+) (mutably|immutably) borrowed across the call\.$")


def words(m):
    if len(m.words) == 2 and (one := POSSIBLE.search(m.words[0])):
        if one[1] == m.column and m.words[1] == m.words[0].removesuffix(" across the call.") + ".":
            return one[2], int(one[3]), one[4], one[5], "call"
        return None
    if len(m.words) == 2:
        name = re.escape(m.column)
        capture = re.fullmatch(
            rf"{name} holds a closure\. You can’t use {name} after L(\d+), "
            r"where another closure takes mutable access through (\w+)\.", m.words[1])
        if capture and m.words[0] == m.words[1] + " Two closures can’t share that access.":
            return "another closure", int(capture[1]), capture[2], "mutably", "capture"
        through = re.fullmatch(
            rf"{name} still holds a value\. You can’t use {name} after (e?print(?:ln)?!) on L(\d+)\. "
            rf"It keeps mutable access through (\w+) until {name}’s last use\.", m.words[0])
        if through and m.words[1] == m.words[0].split(" It keeps")[0]:
            return through[1], int(through[2]), through[3], "mutably", "through"
    if len(m.words) == 2 and (pair := PRINT_PAIR.search(m.words[0])):
        if (pair[1] == m.column and pair[5] != pair[6]
                and m.words[1] == m.words[0].removesuffix(" across the call.") + "."):
            return pair[2], int(pair[3]), pair[5] + " or " + pair[6], "mutably", "call"
        return None
    pairs = [CLAIM.search(s) for s in m.words]
    if len(pairs)==2 and pairs[0] and not pairs[1]:
        # The short closure caption keeps the type and conflict boundary.
        # Require an exact shared prefix and check the type again in MIR.
        a = pairs[0]
        brief, sep, detail = m.words[0].partition(" That would keep ")
        if (sep and detail and a.end()==len(m.words[0])
                and a[1]==m.column and (a[6]=="call" or a[6]=="move" and a[2]=="the move"
                                        or a[6]=="read" and a[2]=="the read" and a[5]=="mutably")
                and brief==m.words[1]==f"{m.column} holds a closure. You can’t use {m.column} after {a[2]} on L{a[3]}."):
            return a[2], int(a[3]), a[4], a[5], a[6]
    if len(pairs) == 2 and all(pairs):
        a, b = pairs
        if (a.groups()[:5] == b.groups()[:5] and a[1] == m.column
                and a.end()==len(m.words[0]) and b.end()==len(m.words[1])
                and any(a.groups()[5:]) and not any(b.groups()[5:])):
            if a[7] and a[2] != f'the {a[7]} borrow of {a[4]}':
                return None
            if a[8] and (a[2] not in (f'the mutable borrow of {a[4]}', f'the immutable borrow of {a[4]}')
                         or len(m.words[0].split()) != 25):
                return None
            return a[2], int(a[3]), a[4], a[5], 'borrow' if a[7] or a[8] else a[6]


def ink(d, m, element, line):
    if line >= m.end and line > m.line:
        return False
    bound = d.baselines.get(line, 0) - 5
    if bound <= 0:
        return False
    count = 0
    for n in element.iter():
        if n.tag.split('}')[-1] != 'line':
            continue
        styles = dict((k.strip(), v.strip()) for s in n.get('style','').split(';')
                      if ':' in s for k,v in [s.split(':',1)])
        if ('lent' in n.get('class','').split() or n.get('transform')
                or n.get('stroke-dashoffset') or 'stroke-dashoffset' in styles):
            return False
        pattern = styles.get('stroke-dasharray', '')
        if not re.fullmatch(r'\d+(?: \d+)+', pattern):
            return False
        parts = list(map(int, pattern.split()))
        y, end = (float(n.get(k, 'nan')) for k in ('y1', 'y2'))
        if line <= m.line or min(y, end) >= bound:
            if parts != [4, 4]:
                return False
        else:
            if (len(parts) % 2 or not y < bound < end or n.get('x1') != n.get('x2')
                    or parts[0] != bound - y or set(parts[1:]) != {4}
                    or sum(parts) < end - y):
                return False
        count += 1
    if count or not element.tag.endswith('polygon'):
        return count in (1, 2)
    sides = [(t,f) for t,f in d.strokes if t.lane==m.lane and f.tag.endswith('line')
             and t.id in (m.id+'/side1',m.id+'/side2',m.id+'/line')]
    return bool(sides) and all(ink(d,t,f,line) for t,f in sides)


def source_place(m):
    """Spell only source fields, keeping the root's exact declaration."""
    b = m.binding
    root, dot, tail = m.column.partition(".")
    if not b or root.rstrip("₀₁₂₃₄₅₆₇₈₉") != b.name:
        return None
    if dot and not re.fullmatch(r"(?:r#)?\w+(?:\.(?:r#)?\w+)*", tail):
        return None
    return b.name + dot + tail


def named_places(d, m, c, name, line):
    """Resolve through the independent rustc export, not projection text."""
    root = name.lstrip("*").split(".")[0].rstrip("₀₁₂₃₄₅₆₇₈₉")
    derefs = len(name)-len(name.lstrip("*"))
    for b in d.bindings[root]:
        if b.body != m.binding.body or b.line > line:
            continue
        path = c.identity(replace(m, column=name.lstrip("*"), binding=b))
        if path:
            yield path + ("*",)*derefs


def compiler_path(op):
    place = op.get("place")
    if not place:
        return None
    path = [str(place["local"])]
    for step in place["projection"]:
        if step == "deref":
            path.append("*")
        elif isinstance(step, dict) and "field" in step:
            path.append(str(step["field"]))
        else:
            return None
    return tuple(path)


def capture_store(c, path, local, row, new):
    """Check the capture slot by following the unique loan into a closure."""
    for at, typ, src, dest in c.f.loans.values():
        if (src != path or typ != "unique" or at not in c.site
                or (c.site[at][2] != row if new else c.site[at][2] >= row)):
            continue
        for q in c.edges[at]:
            if not any(op["k"] == "Move" and compiler_path(op) == dest for op in c.ops[q]):
                continue
            for op in c.ops[q]:
                if op["k"] != "Assignment" or (op.get("aggregate") or {}).get("kind") != "closure":
                    continue
                target = op["place"]["local"]
                if ((target != local) == new and op["aggregate"]["owner"] == c.r["vars"][target].get("closure")
                        and not op["place"]["projection"]):
                    yield at


def alternative(c, loans, sites, lenders):
    """Both an incoming path from the issue and a path avoiding it."""
    def reaches(start, goal, skip=None):
        work, visited = [start], set()
        while work:
            q = work.pop()
            if q == skip or q in visited:
                continue
            if q == goal:
                return True
            visited.add(q)
            work.extend(c.edges[q])
        return False
    for q in sites:
        # Require the call to consume the new receiver borrow.
        args = {compiler_path(op) for op in c.ops[q] if op["k"] in ("Move", "Copy")}
        for at, kind, path, dst in c.f.loans.values():
            if (path not in lenders or kind not in ("exclusive", "reserved")
                    or dst not in args or q not in c.edges[at]):
                continue
            if any(loan != at and reaches(loan,at) and reaches((0,0),at,loan) for loan in loans):
                return True
    return False


def witness(d, m, c, claim):
    cause, row, who, access, kind = claim
    b = m.binding
    pair = PRINT_PAIR.search(m.words[0])
    maybe = POSSIBLE.search(m.words[0])
    if pair:
        # Read the type from the actual local. The Option can already
        # be empty, even though the use still needs the earlier loans.
        typ = c.r["vars"][b.local]["ty"].split("<", 1)[0].rsplit("::", 1)[-1]
        if (pair[4] == "could") != (typ == "Option"):
            return "wrong alternative"
    elif not maybe and not CLAIM.search(m.words[1]) and c.r["vars"][b.local].get("closure") is None:
        return "no closure"
    def update(q, path):
        # Match the complete HIR operation, not a nested RHS read. For
        # integer operators a checked read may precede the actual store
        # in another block. For an overloaded operator rustc instead
        # activates the receiver at the call. A written .add_assign()
        # has an application in HIR and so cannot be an update here.
        span = c.site[q][:2]
        if not any(u[:2] == span and u[4] == c.owner and u[-1] == "update"
                   for u in d.hir["operation"]):
            return False
        for at in c.start[row]:
            if c.site[at][:2] != span:
                continue
            for event in c.ops[at]:
                if compiler_path(event) != path:
                    continue
                if event["k"] == "Assignment":
                    return True
                if event["k"] == "Activation" and any(
                        op["k"] == "CallResult" for op in c.ops[at]):
                    return True
        return False

    def operation(q, op, lenders):
        if kind == "capture":
            return any(q in capture_store(c, path, b.local, row, True) for path in lenders)
        if kind in ('call', 'through'):
            if cause in ('print!', 'println!', 'eprint!', 'eprintln!'):
                site = c.r['sites']['bb%d[%d]' % q]
                subject = 'std::io::_eprint' if cause.startswith('e') else 'std::io::_print'
                return (op['k'] == 'CallResult' and op.get('callee') == subject
                        and any(name == cause[:-1] for _,name in site['macros'])
                        and any(end['k'] == 'LoanEnd' and end.get('loan') in c.f.loans
                                and not end.get('imaginary') and tuple(end['successor']) in c.edges[q]
                                and c.f.loans[end['loan']][2] in lenders
                                and c.f.loans[end['loan']][1] == 'shared' for end in c.ops[q]))
            return op['k']=='CallResult' and (op.get('callee') or '').split('::')[-1] == cause
        if kind == 'borrow':
            return any(site == q and path in lenders and
                       ((typ == 'shared' and cause == f'the immutable borrow of {who}')
                        or (typ in ('unique','exclusive') and cause == f'the mutable borrow of {who}'))
                       for site,typ,path,_ in c.f.loans.values())
        path = compiler_path(op)
        if kind in ("read", "assignment"):
            noun, connector = ("the read", " of ") if kind == "read" else ("the assignment", " to ")
            if cause == noun:
                if path not in lenders:
                    return False
            elif cause.startswith(noun + connector):
                part = cause[len(noun + connector):]
                if (not path or path not in set(named_places(d, m, c, part, row))
                        or not any(len(p)<len(path) and path[:len(p)]==p for p in lenders)):
                    return False
            else:
                return False
            if kind == "read":
                if update(q, path):
                    return False
                return op["k"] == "Copy" or op["k"]=="Move" and op.get("copy_type") or (
                    op["k"] == "Borrow" and op.get("kind")=="Shared")
            return op["k"]=="Assignment" or op["k"] == "Activation" and update(q, path)
        return (kind == 'move' and cause == 'the move' and op['k']=='Move'
                and not op.get("copy_type") and path in lenders)
    sites = set(c.start[row])
    names = (pair[5],pair[6]) if pair else (who,)
    for name in names:
        lenders = set(named_places(d, m, c, name, row))
        if kind in ("capture", "through"):
            if len(lenders) != 1:
                return "ambiguous capture"
            path, = lenders
            if kind == "through":
                path += ("*",)
            if not list(capture_store(c, path, b.local, row, False)):
                return "wrong closure slot"
        if pair and len(lenders) != 1:
            return "ambiguous print lender"
        loans = [q for q,typ,path,_ in c.f.loans.values()
                 if path in lenders and q in c.site and c.site[q][2] <= row
                 and ((access == 'immutably' and typ == 'shared')
                      or (access == 'mutably' and typ in ('unique','exclusive','reserved')))]
        if not loans and kind != "through":
            return 'no lender'
        sites = {q for q in sites if any(operation(q,op,lenders) for op in c.ops[q])}
        if not sites:
            return 'no operation'
        if maybe:
            typ = c.r["vars"][b.local]["ty"].split("<", 1)[0].rsplit("::", 1)[-1]
            intro = {"Option": f"{m.column} holds an Option. ",
                     "Vec": f"{m.column} from L{b.line} owns its Vec. "}.get(typ)
            if (m.words[0][:maybe.start()] != intro or len(lenders) != 1 or len(sites) != 1
                    or not alternative(c, loans, sites, lenders)):
                return "no confirmed alternative"
    if pair and len(sites) != 1:
        return 'ambiguous print call'
    place = source_place(m)
    if b.start >= b.stop or place is None or c.identity(m) is None:
        return 'ambiguous holder'
    def read(n, lane):
        if pair and n == row:
            return d.probe(replace(m,line=n,end=n+1,lane=lane),b,place,
                           conflict=True,print_lenders=names)
        return d.probe(replace(m,line=n,end=n+1,lane=lane),b,place,conflict=True)
    before = read(row-1,m.lane)
    after = read(row,m.lane)
    if pair:
        return True if (before, after) == ("ok", "E0502") else (before, after)
    if maybe:
        error = "E0499" if access == "mutably" else "E0502"
        return True if (before, after) == ("ok", error) else (before, after)
    if kind in ("capture", "through"):
        error = "E0524" if kind == "capture" else "E0501"
        return True if (before, after) == ("ok", error) else (before, after)
    if after == "E0503" and kind == "read" and access == "mutably" and cause == "the read":
        if (before == "ok" and any(op["k"] == "Copy" and op.get("copy_type")
                                   and compiler_path(op) in lenders for q in sites for op in c.ops[q])):
            return True
        return "unproved copy", before, after
    if before == 'no-gap' and m.lane:
        before = read(row-1,'')
    if after == 'no-gap' and not m.lane and m.line > row:
        after = read(m.line,'')
    if kind == 'move' and not CLAIM.search(m.words[1]) and after != 'E0505':
        return 'no move conflict'
    if after == 'E0503' and kind == 'assignment' and cause == 'the assignment':
        return True if before == 'ok' and access == 'mutably' else (before, after, access)
    if before != 'ok' or after not in {'E0501','E0502','E0499','E0505','E0506'}:
        return before, after
    return True


def checks(d, exported, readers, make, resolve):
    verified = {}
    known = []
    cache = {}
    for raw, node in d.strokes:
        claim = words(raw)
        if not claim:
            continue
        m = resolve(raw)
        if not m.binding or m.binding.body not in exported:
            continue
        body = m.binding.body
        if body not in readers:
            readers[body] = make(d, body, exported[body])
        key = m.binding, m.column, m.lane, claim, tuple(m.words)
        if key not in cache:
            cache[key] = witness(d, m, readers[body], claim)
        if cache[key] is not True:
            d.flag(m, 'unproved holder boundary', [claim, cache[key]])
            continue
        known.append((m, claim[1]))
        verified[id(node)] = claim[1]
    # A short continuation of a branch may have no caption on the
    # outlines. Demand the same holder and an uninterrupted route
    # through the already verified boundary on that path.
    for raw,node in d.strokes if known else ():
        if (id(node) in verified or raw.role != 'branch_line' or not raw.lane
                or not all(s in ('', f'{raw.column} still holds a value.',
                                 f'{raw.column} holds a value.') for s in raw.words)):
            continue
        m = resolve(raw)
        origins = {r for n,r in known if m.binding==n.binding and m.column==n.column
                   and r < m.line and n.end==m.line
                   and (not n.lane or m.lane==n.lane or m.lane.startswith(n.lane + '/'))}
        if len(origins)==1:
            verified[id(node)] = origins.pop()
    return verified
