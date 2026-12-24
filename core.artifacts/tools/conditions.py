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
for k,m,why in [
    ('inline__skipped_moves_return_leaves_above_both_moves','x>v@L3:arrow:move',
     'If a is false, control leaves before the move even with b true.'),
    ('vfix14a2_nc5_break_if_value','n@L11:dot:acquire',
     'The break gives n a value only on a pass with c true. The inner choice is between a and b.'),
    ('edition2024__progen_1906_review_payload_entry','s>drop@L2:arrow:move',
     'The call requires c and a successful pattern match.')]:
    data=json.load(gzip.open(root/'pages'/(k+'.json.gz')))
    hover=next(x.get('data-tooltip-text') for x in ET.fromstring(data['timeline_panel']).iter() if x.get('data-rv-id')==m)
    _,_,_,cs=next(x for x in items if x[0]==k and x[1]==m)
    if k=='vfix14a2_nc5_break_if_value':
        # Same two operands of the break on L10. The declaration
        # ends on L11, where the receiving column now opens.
        assert {(b,f['Access']['at'],f['Access']['index'])for b,f,_,_ in cs}=={(8,18,0),(8,20,0)}
    path=Path(src[k])
    lines.extend(['## '+path.name,'',f'`{m}`','',f'> {hover}','',' · '.join(cs[0][2]),'',why,'','```rust',path.read_text().rstrip(),'```',''])
out.write_text('\n'.join(lines))
print(root.name,'conditions marks/programs', {k:[v,len(files[k])]for k,v in counts.items()})
