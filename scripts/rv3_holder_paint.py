"""Verify the access boundary of a value carrying an invalidated loan.

G114, G122. Separate ownership from permission to use the holder. Require
rustc to accept the read on the near side and identify a borrow conflict
on the far side. A caption gives a hypothesis, never its own evidence.
"""
from dataclasses import replace
import re

CLAIM = re.compile(r"You can’t use (?:this value of )?(\S+) after (.+?) on L(\d+)\. "
                   r"That would keep (\S+) (mutably|immutably) borrowed"
                   r"(?: across the (call|move|assignment))?\.")


def words(m):
    pairs = [CLAIM.search(s) for s in m.words]
    if len(pairs) == 2 and all(pairs):
        a, b = pairs
        if a.groups()[:5] == b.groups()[:5] and a[1] == m.column:
            return a[2], int(a[3]), a[4], a[5], a[6]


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


def witness(d, m, c, claim):
    cause, row, who, access, kind = claim
    b = m.binding
    lenders = {k.local for k in d.bindings[who.lstrip('*').split('.')[0]]
               if k.body == b.body and k.line <= row}
    loans = [q for q,typ,path,_ in c.f.loans.values()
             if int(path[0]) in lenders and q in c.site and c.site[q][2] <= row
             and ((access == 'immutably' and typ == 'shared')
                  or (access == 'mutably' and typ in ('unique','exclusive','reserved')))]
    if not loans:
        return 'no lender'
    def operation(op):
        if kind == 'call':
            return op['k']=='CallResult' and (op.get('callee') or '').split('::')[-1] == cause
        if op.get('place',{}).get('local') not in lenders:
            return False
        return ((kind == 'move' and cause == 'the move' and op['k']=='Move')
                or (kind == 'assignment' and cause == 'the assignment' and op['k']=='Assignment'))
    if not any(operation(op) for q in c.start[row] for op in c.ops[q]):
        return 'no operation'
    if b.start >= b.stop or b.name not in m.column:
        return 'ambiguous holder'
    def read(n, lane):
        return d.probe(replace(m,line=n,end=n+1,lane=lane),b,b.name,conflict=True)
    before = read(row-1,m.lane)
    after = read(row,m.lane)
    if before == 'no-gap' and m.lane:
        before = read(row-1,'')
    if after == 'no-gap' and not m.lane and m.line > row:
        after = read(m.line,'')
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
        key = m.binding, m.lane, claim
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
