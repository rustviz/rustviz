"""Separate decisions from distinct phrases. Quote actual marks on three full programs."""
from pathlib import Path
from collections import Counter,defaultdict
import gzip,sys,json
from xml.etree import ElementTree as ET

root,out=map(Path,sys.argv[1:3])
counts=Counter()
files=defaultdict(set)
src=json.loads((root/'sources.json').read_bytes())
items=list(map(json.loads,(root/'multi.jsonl').open()))
for k,mid,row,cs in items:
    n=max(len(set(c[2])) for c in cs)
    for key in ['all','different' if n>1 else 'same phrase',str(n)+' distinct']:
        counts[key]+=1
        files[key].add(k)
lines=['# Marks on a row with several conditions','',
       f"**{counts['different']:,} marks in {len(files['different']):,} programs have at least two distinct phrases.** Of those, {counts['2 distinct']:,} have two and {counts['3 distinct']:,} have three. {counts['same phrase']} further marks in {len(files['same phrase'])} programs carry two or more decision identities with the same words.",'',
       f"The raw count is {len(items):,} marks on {len(files['all'])} of the {len(src):,} programs. A mark counts once when a single event on it takes more than one ambiguous decision on the row. Two mutually exclusive events on a dot do not suffice. Each dot, arrow and function sign counts separately. These are structural candidates. They include repeated tests and conditions that imply one another. I have not assumed that every such mark misleads.",'',
       'The examples quote the actual hover. No combined phrasing has been introduced.','']
if not items:
    totals=json.loads((root/'written.json').read_text())['cases']
    assert totals['possible event'][0] and totals['plain event'][0]
    lines=['# Events on more than one path','',
           'The page can use the four fixed introductions for ? and for. No source test is available to the printer. '
           'The three examples below previously needed two separate conditions each.','',
           'These counts include all event occurrences, also at both ends of an arrow.','',
           f"{totals['possible event'][0]:,} possible and {totals['plain event'][0]:,} plain.",'']
for k,m,why in [
    ('inline__skipped_moves_return_leaves_above_both_moves','x>v@L3:arrow:move',
     'When a is false, both inputs remain. Reaching the operand x selects the first transfer. After the break either x or y may be gone.'),
    ('vfix14a2_nc5_break_if_value','n@L11:dot:acquire',
     'The break gives n a value only on a pass with c true. The inner choice is between a and b.'),
    ('edition2024__progen_1906_review_payload_entry','s>drop@L2:arrow:move',
     'The call requires c and a successful pattern match. Every way on which s exists passes it to drop.')]:
    data=json.load(gzip.open(root/'pages'/(k+'.json.gz')))
    hover=next(x.get('data-tooltip-text') for x in ET.fromstring(data['timeline_panel']).iter() if x.get('data-rv-id')==m)
    if items:
        _,_,_,cs=next(x for x in items if x[0]==k and x[1]==m)
    else:
        marks=data['checks']['marks']
        parts=marks['list'][dict(marks['elements'])[m]]['reason']['parts']
        cs=[(b,r['fact'],[],p) for b,p in parts for r in p['causes']]
        outer=k=='inline__skipped_moves_return_leaves_above_both_moves'
        w=next(w for w in data['checks']['witnesses'] if w['body']==cs[0][0])
        if outer and 'evaluations' in w:
            # The expression test carries both choices. Once the operand is
            # selected there is exactly one unconditional move on this way.
            program=Path(src[k]).read_bytes()
            raw=next(v for v in data['checks']['rustc'] if v['body']==w['body'])
            for arm in ('x','y'):
                name=arm+'>v@L3:arrow:move'
                one,=data['claims'][name]
                assert not one.get('may') and one['claim']['Moves']['what']['text']==arm
                (_,part),=marks['list'][dict(marks['elements'])[name]]['reason']['parts']
                cause,=part['causes']
                pt=cause['fact']['Access']['at']
                at=w['locations'][pt]
                match,=[ev for ev in raw['events'] if ev['k']=='Move' and ev['at']==at]
                assert match['move_out'] and not match['copy_type']
                assert match['place']==one['claim']['Moves']['what']['place']
                pos=w['places'][pt][0]
                assert program[slice(*pos)].decode()==arm
                assert [program[slice(*w['tests'][a][0])] for a in cause['arms']]==[b'a',b'b']
                assert all(w['tests'][a][1][0]<=pos[0] and pos[1]<=w['tests'][a][1][1] for a in cause['arms'])
                visits=[steps for col in w['evaluations'] for _,steps in col if any(u[0]==pt and u[4] for u in steps)]
                assert visits and all(len(v)==1 and v[0][3] for v in visits)
        else:
            assert all(s.get('may',False)==outer for s in data['claims'][m]),(k,m,data['claims'][m])
    if k=='vfix14a2_nc5_break_if_value':
        # Same two operands of the break on L10. The declaration
        # ends on L11, where the receiving column now opens.
        assert {(b,f['Access']['at'],f['Access']['index'])for b,f,_,_ in cs}=={(8,18,0),(8,20,0)}
    path=Path(src[k])
    lines.extend(['## '+path.name,'',f'`{m}`','',f'> {hover}','',' · '.join(cs[0][2]),'',why,'','```rust',path.read_text().rstrip(),'```',''])
out.write_text('\n'.join(lines))
print(root.name,'conditions marks/programs', {k:[v,len(files[k])]for k,v in counts.items()})
