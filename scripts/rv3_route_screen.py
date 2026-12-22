"""Independent route checks using the final drawing, source HIR and rustc cuts.

Import inspect from the stroke reader, or run with --root on an existing
readback root. The latter requires the original inspect and hit-panels.
"""
import argparse
import atexit
from collections import Counter, defaultdict
import hashlib
import json
import math
import os
from pathlib import Path
import re
import subprocess
from xml.etree import ElementTree as ET


class Masks:
    """Reuse one isolated Chromium viewer for the drawings with close pairs."""
    def __init__(self):
        self.pipe = None

    def close(self):
        if self.pipe:
            self.pipe.stdin.close()
            if self.pipe.wait():
                raise RuntimeError('function ink viewer failed')
            self.pipe = None

    def read(self, panel, pairs):
        if not self.pipe:
            self.pipe = subprocess.Popen(
                ['node', str(Path(__file__).with_name('rv3_route_ink.mjs'))],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
            atexit.register(self.close)
        data = [ET.tostring(panel, encoding='unicode'), pairs]
        self.pipe.stdin.write(json.dumps(data) + '\n')
        self.pipe.stdin.flush()
        reply = self.pipe.stdout.readline()
        if not reply:
            raise RuntimeError('no function ink result')
        return json.loads(reply)


masks = Masks()


def point(e, end):
    return float(e.get('x'+end)), float(e.get('y'+end))


def distance(x, y, a, b):
    dx, dy = b[0]-a[0], b[1]-a[1]
    scale = ((x-a[0])*dx+(y-a[1])*dy) / (dx*dx+dy*dy or 1)
    k = min(1, max(0, scale))
    return math.hypot(x-a[0]-k*dx, y-a[1]-k*dy)


def symbols(d):
    # Coordinator 73. A bounding rectangle can exclude a pair but cannot show contact.
    # Test both layers independently at 1x and 8x with the actual CSS and require
    # at least quarter alpha in each layer across at least one square pixel.
    rails = []
    for m,e in d.strokes:
        for line in e.iter():
            if (line.get('x1') is None or line.get('transform') or e.get('transform')
                    or 'transparent' in line.get('style','')):
                continue
            rails.append((m,point(line,'1'),point(line,'2')))
    pairs = {}
    for icon in d.panel.iter():
        if icon.get('data-rv-kind') != 'fn' or icon.get('x') is None or icon.get('transform'):
            continue
        x, y = float(icon.get('x')), float(icon.get('y'))-4
        key = icon.get('data-rv-id')
        if not key:
            continue
        for m,a,b in rails:
            if (min(a[1],b[1])-18 <= y <= max(a[1],b[1])+18
                    and min(a[0],b[0])-18 <= x <= max(a[0],b[0])+18
                    and distance(x,y,a,b) <= 18):
                pairs[(x,y,key,m.id)] = m
    if not pairs:
        return
    d.stats['route ink candidates'] += len(pairs)
    areas = masks.read(d.panel, list(pairs))
    evidence = defaultdict(list)
    subjects = {}
    for (x,y,key,target),area in zip(pairs, areas, strict=True):
        if max(area) < 1:
            continue
        m = pairs[x,y,key,target]
        # Both sides describe one rail. Report the same part as cut
        # comparison while retaining the actual intersecting side.
        if target.endswith('/side2'):
            first = target.removesuffix('2')+'1'
            m = next((k for k,_ in d.strokes if k.id == first and k.lane == m.lane),m)
        subjects[m.id] = m
        evidence[m.id].append([key,target,x,y+4,area])
    for target, why in evidence.items():
        d.flag(subjects[target], 'symbol touches rail',why)



def branch(d, m):
    """Resolve one arm by the observed lane and exported rustc body."""
    if m.role != 'branch_line' or not m.lane:
        return
    owner = m.binding.body if m.binding else None
    if owner is None:
        owners = {b.body for b in d.declared.get(m.handle, ())}
        if len(owners) != 1:
            return
        owner, = owners
    tag = m.lane.rsplit('/',1)[-1]
    if arm := d.legs.get((owner, tag)):
        return owner, tag, arm


def pure_jump(d, arm):
    """A direct continue expression or a block with only that statement."""
    a,z = arm[:2]
    candidates = [c for c in d.hir['continue'] if a <= c[0] < c[1] <= z]
    if len(candidates) != 1:
        return
    x,y,lo,hi = candidates[0][:4]
    if (a,z) == (x,y):
        return lo
    if not any(b[:2] == (a,z) for b in d.hir['block']):
        return
    contents = [k[:2] for kind in ('stmt','tail') for k in d.hir[kind]
                if a < k[0] < k[1] < z]
    if len(contents)==1 and contents[0][0]==x and contents[0][1] in (y,y+1):
        return lo



def contour(d,m,row):
    """Rulings 49, 36 and 43. Both physical sides must meet on the
    jump itself, with the same base brush and the gray dash below.
    """
    pieces=defaultdict(list)
    for z,q in d.strokes:
        part=q.get('data-rv-part')
        if (z.handle==m.handle and z.lane==m.lane and z.role==m.role
                and part in ('line','side1','side2') and q.get('x1') is not None
                and point(q,'1')[0]==point(q,'2')[0] and z.line<z.end and row in (z.line,z.end)):
            pieces[part].append((z,q))
    if set(pieces) not in ({'line'},{'side1','side2'}):
        return
    cut=d.baselines.get(row,0)-5
    checks=[]
    for side,items in pieces.items():
        if len(items)!=2:
            return
        (a,u),(b,v)=sorted(items,key=lambda item:item[0].line)
        top,join,bottom=point(u,'1'),point(u,'2'),point(v,'2')
        if (a.end!=row or b.line!=row or join!=point(v,'1') or join[1]!=cut
                or not top[1]<cut<bottom[1] or 'none' not in u.get('style','')
                or '4 4' not in v.get('style','')
                or u.get('data-rv-state','')+'_gray'!=v.get('data-rv-state')):
            return
        checks.append([side,a.id,b.id,top,join,bottom])
    return checks


def bypass(d,m,e,owner,tag,arm):
    """Only an actual loop-exit route or a skipped suffix gets credit.
    The for desugaring exports a synthetic break spanning the loop and
    a distinct, enclosed body. A real break ends its active approach.
    """
    if not (m.line<arm[3] and m.end>arm[2]
            and e.get('data-rv-state','').endswith('_gray')
            and '4 4' in e.get('style','')):
        return
    if arm[-1]=='for' and tag.endswith('.0') and (m.line,m.end)==arm[2:4]:
        body=d.legs.get((owner,tag[:-1]+'1'))
        if (arm[:4]==arm[4:8] and arm[:4] in d.hir['break']
                and body and body[-1]=='for' and body[4:8]==arm[:4]
                and arm[0]<body[0]<body[1]<=arm[1]):
            return 'for exit',dict(exit=arm,body=body)
    if arm[-1]=='while':
        done=[q for q in d.hir['break'] if arm[0]<q[0]<q[1]<arm[1] and q[2]==m.line]
        if len(done)==1 and m.end==arm[3] and (ink:=contour(d,m,m.line)):
            return 'after break',dict(exit=done[0],body=arm,contours=ink)


def jump_check(d, m, e, owner, tag, arm, readers, make, exported, alerted):
    if evidence:=bypass(d,m,e,owner,tag,arm):
        return evidence
    if arm[-1] not in ('match','if','else','else-block') or not m.line < m.end:
        return
    row = pure_jump(d, arm)
    if not row or owner not in exported:
        return
    earlier = []
    if arm[-1]=='match':
        parent,which = tag.split('.')
        earlier = [leg[3] for (body,key),leg in d.legs.items()
                   if body==owner and key.startswith(parent+'.')
                   and leg[4:8]==arm[4:8] and leg[-1]=='match'
                   and int(key.split('.')[-1]) < int(which)
                   and leg[3]<arm[10]]
    start = max(earlier, default=arm[6])
    if start >= row:
        return
    state=e.get('data-rv-state','')
    gray = state.endswith('_gray')
    if e.get('x1') is not None and ('4 4' in e.get('style','')) != gray:
        return
    check = dict(arm=[*arm], entry=start, jump=row, siblings=earlier)
    def alert(issue):
        # Report one representative of a split interval. This includes
        # defects affecting only the second side, bevel or hover group.
        key=(m.handle,m.lane,m.line,m.end,issue)
        if key not in alerted:
            d.flag(m,issue,check)
            alerted.add(key)
    if m.line<row<=m.end:
        if gray:
            alert('continue drawn as a bypass')
            return
        if m.line<start:
            alert('active through earlier arms')
            return
        if m.end>row:
            alert('active past continue')
            return
        ink=contour(d,m,row)
        if not ink:
            return
        check['contours']=ink
        if owner not in readers:
            readers[owner] = make(d,owner,exported[owner])
        reader = readers[owner]
        where, points = reader.points(m)
        if not points and where in ('entry','start') and m.line==start:
            # A pure jump can have no ordinary statement or declaration
            # in this arm. This excuses only an absent entry or start comparison.
            check['cut']=where
            return 'continue approach',check
    if (gray and m.line==row and m.line<arm[3] and m.end>arm[2]
            and e.get('x1') is not None and (ink:=contour(d,m,row))):
        check['contours']=ink
        return 'after continue',check


def circle(e):
    dots = {(float(c.get('cx')),float(c.get('cy'))) for c in e.iter()
            if c.get('cx') and c.get('cy')}
    if len(dots)==1:
        return next(iter(dots))


def contacts(m, e, xy, end):
    if e.get('x1') is None or e.get('transform'):
        return False
    return math.dist(point(e,end),xy) <= 1.751


def closed_guard_call(d,reader,place,tag,node,free):
    """A solid approach can lead to an isolated borrow made inside
    the guard. Require its issue, use, and release on this very call.
    A loan entering the match cannot use this exception.
    """
    from rv3_loan_connectors import affected
    if not tag.endswith('.0') or len(free['elsewhere'])!=1:
        return False
    k,issue,points=free['elsewhere'][0]
    if len(points)!=1:
        return False
    end,=points
    if issue[0]!=end[0] or issue[1]>=end[1] or len(reader.edges[end])!=1:
        return False
    successor,=reader.edges[end]
    if successor[0]==end[0] or successor[1]!=0:
        return False
    def loc(q):
        return 'bb%d[%d]'%tuple(q)
    expected={f'Borrow@{loc(issue)}/loan{k}',
              f'BorrowEnd@{loc(end)}~{loc(successor)}/loan{k}'}
    events=node.get('data-rv-event','').split()
    if ('mutable_lend' not in events or 'mutable_reacquire' not in events
            or set(node.get('data-rv-effect','').split())!=expected):
        return False
    guards=[g[:2] for g in d.hir['guard']
            if g[4:7]==(reader.owner,int(tag.split('.')[0]),0)]
    if len(guards)!=1:
        return False
    a,b=guards[0]
    if not all(a<=reader.site[q][0]<reader.site[q][1]<=b for q in (issue,end)):
        return False
    if any(affected(reader,place,q) or reader.predict(place,q,False)!='full'
           for q in (issue,successor)):
        return False
    return set(affected(reader,place,end))=={k}


def guard_and_loan(d, exported, readers, make):
    """Distinguish a first guard from skipped earlier siblings. Check
    that a full solid match exit does not start above its release dot.
    """
    from rv3_match_lifetime import selected
    lanes = defaultdict(list)
    for m,e in d.strokes:
        if m.handle and m.role=='branch_line' and m.lane:
            lanes[m.handle,m.lane].append((m,e))
    for node in d.panel.iter():
        if node.get('data-rv-kind')!='dot' or not (xy:=circle(node)):
            continue
        events = set(node.get('data-rv-event','').split())
        if not ('static_lend' in events or 'mutable_reacquire' in events):
            continue
        row=int(node.get('data-rv-line'))
        row=d.physical.get(row,row)
        for (handle,lane),marks in lanes.items():
            if handle!=node.get('data-hash'):
                continue
            link=branch(d,marks[0][0])
            if not link or link[2][-1]!='match' or link[0] not in exported:
                continue
            owner,tag,arm=link
            if owner not in readers:
                readers[owner]=make(d,owner,exported[owner])
            reader=readers[owner]
            if 'static_lend' in events and arm[10]==row and tag.endswith('.0'):
                hid=int(tag.split('.')[0])
                guards=[g[:4] for g in d.hir['guard'] if g[4:7]==(owner,hid,0)]
                if not guards:
                    continue
                for m,e in marks:
                    if not (m.binding and m.end==row and m.line==arm[6]<row
                            and contacts(m,e,xy,'2') and '4 4' in e.get('style','')
                            and e.get('data-rv-state','').endswith('_gray')):
                        continue
                    place=reader.identity(m)
                    loans=[(k,q) for k,(q,kind,p,_) in reader.f.loans.items()
                           if place and p[:len(place)]==place and kind!='exclusive'
                           and arm[8]<=reader.site[q][0]<reader.site[q][1]<=guards[0][1]]
                    if loans:
                        why=dict(dot=node.get('data-rv-id'),at=xy,guard=guards,loans=loans,rail=m.id)
                        shown=m
                        for z,b in marks:
                            if (z.line==row<z.end and contacts(z,b,xy,'1')
                                    and b.get('data-rv-part') in ('side1','line')
                                    and b.get('data-rv-state')=='partial_privilege'):
                                shown=z
                                break
                        d.flag(shown,'guard reached by bypass',why)
                        break
            if 'mutable_reacquire' not in events or row!=arm[2]:
                continue
            for m,e in marks:
                if not (m.end==row>m.line and m.binding and contacts(m,e,xy,'2')
                        and e.get('data-rv-part')=='line' and 'none' in e.get('style','')
                        and e.get('data-rv-state')=='full_privilege'
                        and point(e,'1')[1]<xy[1] and point(e,'2')==xy):
                    continue
                place=reader.identity(m)
                for z,b in marks:
                    if (not place or z.binding!=m.binding or z.line!=row
                            or b.get('data-rv-state')!='full_privilege'):
                        continue
                    if free:=selected(reader,z,place):
                        if closed_guard_call(d,reader,place,tag,node,free):
                            d.stats['route guard loan confined to call']+=1
                            continue
                        evidence=dict(dot=node.get('data-rv-id'),at=xy,rail=m.id,
                                      active_from=point(e,'1'),free=free)
                        for style,text in enumerate(z.words):
                            if text:
                                d.flag(z,'solid before loan release',evidence,style)

def shoulders(d):
    """Two distinct arm choices cannot use the very same slant."""
    groups=defaultdict(list)
    for m,e in d.strokes:
        if (m.role!='branch_line' or not m.lane or e.get('x1') is None
                or e.get('data-rv-part') not in ('side1','line')):
            continue
        a,b=point(e,'1'),point(e,'2')
        if a[0]!=b[0] and a[1]<b[1]:
            groups[m.handle,a,b].append(m)
    for (_,a,b),marks in groups.items():
        if len({m.lane for m in marks})>1:
            for m in marks:
                d.flag(m,'coincident shoulders',[a,b,[(k.id,k.lane) for k in marks]])


def coincident(d):
    from rv3_readback import Mark
    nodes=defaultdict(list)
    hits={m.id:m for m in d.marks if m.role=='dot'}
    for e in d.panel.iter():
        if e.get('data-rv-kind')=='dot' and (xy:=circle(e)):
            nodes[xy].append(e)
    for xy,items in nodes.items():
        if len(items)<2:
            continue
        if approved_anchor(d,items,hits,xy):
            d.stats["route approved anchors"]+=1
            continue
        k=items[0]
        row=int(k.get('data-rv-line',0))
        h=k.get('data-hash')
        m=hits.get(k.get('data-rv-id')) or Mark(k.get('data-rv-id'),d.columns.get(h,''),
            row,row,'',['',''],None,None,'dot',h)
        d.flag(m,'coincident dots',[xy,[e.get('data-rv-id') for e in items]])

def approved_anchor(d, items, hits, xy):
    """Coordinator 30 and 31. These are the two reviewed receipts only.

    Recheck the shapes, sites and display on the current timeline. No
    filename, declaration name or tooltip sentence grants an exception.
    """
    if len(items)!=2:
        return False
    a,b=items
    h=a.get('data-hash')
    for e in items:
        simple={key for key in e.attrib if not key.startswith('data-')}
        if (not e.tag.endswith('}circle') or e.get('r')!='5' or e.get('data-hash')!=h
                or e.get('class') not in ('','tooltip-trigger')
                or simple!={'class','cx','cy','r'} or len(e)):
            return False
    sites=tuple(e.get('data-rv-site') for e in items)
    events=tuple(e.get('data-rv-event') for e in items)
    ends=[(m,e) for m,group in d.strokes if m.handle==h
          for e in group.iter() if e.get('x1') is not None and 'transparent' not in e.get('style','')]
    if not all(any(contacts(m,e,xy,side) for m,e in ends) for side in ('1','2')):
        return False
    observed=[hits.get(e.get('data-rv-id')) for e in items]
    words=[(e.get('data-tooltip-text',''),e.get('data-tooltip-brief','')) for e in items]
    legs=[]
    for e in items:
        piece=re.search(r';g=([^;]*);',e.get('data-rv-mark',''))
        legs.append(e.get('data-rv-leg',piece[1] if piece else None))
    if events==('branch_join','branch_join'):
        return (sites==('3:465','3:463') and xy==(360,275) and h=='3'
                and legs==['',''] and not any(observed) and not any(map(any,words))
                and all(not e.get('data-rv-effect') and not e.get('class') for e in items))
    one,two=observed
    if (events!=('move','branch_join') or sites!=('9:235 9:237 9:236','9:289')
            or xy!=(120,455) or h!='1' or legs!=['','5.1'] or any(words[1])
            or a.get('class')!='tooltip-trigger' or b.get('class')
            or not one or not two or one.hit or not two.hit
            or not all(words[0]) or tuple(one.words)!=tuple(two.words) or tuple(one.words)!=words[0]
            or any(e.get('data-rv-effect')!='Move@bb7[1]/(_1@0).0' for e in items)):
        return False
    moves=[event['place'] for event in d.bodies.get(9,{}).get('events',())
           if event['at']==[7,1] and event['k']=='Move']
    return moves==[dict(local=1,projection=[dict(downcast=0),dict(field=0)])]

def inspect(d,exported,readers,make):
    from dataclasses import replace
    from rv3_strokes import actual_binding
    symbols(d)
    guard_and_loan(d,exported,readers,make)
    shoulders(d)
    coincident(d)
    known = {}
    alerted = set()
    for m,e in d.strokes:
        if m.lane and not m.binding and (key:=actual_binding(d,m,exported)):
            m=replace(m,binding=key)
        if link := branch(d,m):
            if witness := jump_check(d,m,e,*link,readers,make,exported,alerted):
                known[m.id] = witness
                d.stats['route '+witness[0]] += 1
    return known


def drawings(root, work, names, combos):
    import rv3_readback as rb
    import rv3_cuts
    from rv3_strokes import Cuts, anonymous
    rb.args = argparse.Namespace(view=root,tests=Path('rustviz-plugin/tests'),combos=combos,
        viewer=Path('rustviz-lib/src/helpers.js'),generated=root/'generated',
        examples=root/'examples',work=work,strokes_only=True)
    rb.viewer = rb.digest(rb.args.viewer.read_bytes())
    rb.driver = hashlib.sha256(Path('scripts/rv3_attachment_hir.rs').read_bytes()).digest()
    base = root/'panels'
    for name in names:
        d = rb.Drawing(base, base/(name+'.z'))
        exported = rv3_cuts.load(work, d.source, d.bodies)
        for owner, facts in exported.items():
            d.legs.update({(owner,k):v for k,v in facts.legs.items()})
        d.anonymous = anonymous(d,exported)
        yield d,exported,{},Cuts


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('--root',required=True,type=Path)
    cli.add_argument('--work',type=Path,help='Existing readback inspect directory')
    cli.add_argument('--combos',type=Path,default=os.environ.get('COMBOS'))
    cli.add_argument('--selection',type=Path,help='Optional newline-separated program keys')
    cli.add_argument('--output',type=Path,required=True,help='JSON lines of alerts')
    cli.add_argument('--proofs',type=Path,required=True,help='JSON lines of route checks')
    opt = cli.parse_args()
    base=opt.root/'panels'
    names = opt.selection.read_text().splitlines() if opt.selection else sorted(
        str(p.relative_to(base))[:-2] for p in base.rglob('*.rs.z'))
    stats=Counter()
    with opt.output.open('w') as flags,opt.proofs.open('w') as proofs:
        for d,exported,readers,make in drawings(opt.root,opt.work or opt.root/'inspect',names,opt.combos):
            known = inspect(d,exported,readers,make)
            for issue in d.issues:
                print(json.dumps(issue),file=flags)
            print(json.dumps(dict(file=d.name,witnesses=known)),file=proofs)
            stats.update(d.stats)
        masks.close()
    totals = {k:v for k,v in stats.items() if k.startswith(('!', 'route ', 'figures'))}
    print(json.dumps(totals,sort_keys=True))
    return int(any(k.startswith('!') and v for k,v in totals.items()))


if __name__=='__main__':
    raise SystemExit(main())
