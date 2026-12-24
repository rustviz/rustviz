"""All approved output templates and their frequencies, including zeroes."""
from pathlib import Path
import re,json,sys
from collections import Counter

root,dest=map(Path,sys.argv[1:3])
p=Path(sys.argv[3]) if len(sys.argv)>3 else Path(__file__).resolve().parents[2]/'rustviz-plugin/words'
approved=[s[2:] for s in (p/'wordings.md').read_text().split('## Rules')[0].splitlines() if s.startswith('- ')]
fields=re.findall(r'^ +(\d+) (\w+) "(.+)"',(p/'src/wording.rs').read_text(),re.M)
assert [s for _,_,s in fields]==approved
data=json.loads((root/'summary.json').read_text())
counts=data['counts']
assert not any(int(k[5:])>len(approved) for k in counts if k.startswith('word.'))
lines=['# Wording use before SVG layout','',
       f"Each occurrence is a sentence on a projected mark, including separate ends of an arrow. The projection covers {data['files']:,} test programs. A merged SVG glyph can combine several such marks.",'',
       '| Kind | Form | Occurrences | Approved template |','|---:|---|---:|---|']
empty=[]
possible=Counter()
for i,(kind,name,text) in enumerate(fields,1):
    n=counts.get(f'word.{i}',0)
    if not n:empty.append(name)
    if name.startswith("May") and not name.startswith("Maybe"):possible[name]+=n
    lines.append(f'| {kind} | {name} | {n:,} | `'+text.replace('|',r'\|')+'` |')
dest.write_text('\n'.join(lines)+'\n')
print(root.name,'wordings',len(approved)-len(empty),'used of',len(approved),'not used',empty,'possible events',sum(possible.values()),'in',sum(bool(n) for n in possible.values()),'forms')
