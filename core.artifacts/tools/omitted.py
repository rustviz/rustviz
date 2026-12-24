"""Record the optional old-value drops independently of what was said."""
from pathlib import Path
from xml.etree import ElementTree as ET
import gzip,json,sys

old,first,new,report=map(Path,sys.argv[1:])
changes=json.load(gzip.open(first/'claim-changes.json.gz'))
rows=[]
for f,changes_here in changes.items():
    prev=json.load(gzip.open(old/f'truth-programs/{f}.json.gz'))['rows']
    page=json.load(gzip.open(new/f'pages/{f}.json.gz'))
    marks=page['checks']['marks']
    names=dict(marks['elements'])
    panels={e.get('data-rv-id'):e.get('data-tooltip-text') for e in ET.fromstring(page['timeline_panel']).iter()}
    for kind,before,after,claim in changes_here:
        assert kind=='claim out' and after is None and before[1]=='may'
        assert claim['OldDropped']['conditional']
        mid=before[0]
        observed=page['claims'][mid]
        assert all('OldDropped' not in s['claim'] for s in observed)
        assert any(s.get('may') and 'GetsNew' in s['claim'] and
                   s['claim']['GetsNew']['what']==claim['OldDropped']['of'] for s in observed)
        earlier=[r for r in prev if r[0]==mid and r[3]=='oldmaybe']
        assert earlier and all(r[4]=='confirmed' for r in earlier)
        causes=[r for b,part in marks['list'][names[mid]]['reason']['parts'] for r in part['causes']
                if r['fact'] in part['omitted'] and 'Old' in r['data'].get('Event',{}).get('what',{}).get('Destruction',{})]
        [cause]=[r for r in causes if r['data']['Event']['what']['Destruction']['Old']['frequency']=='Conditional']
        assert cause['data']['Event']['may'] and 'Cleanup' in cause['fact']
        rows.append((f,mid,', '.join(str(r['fact']['Cleanup']) for r in causes),panels[mid],earlier[0][1]))
report.write_text('\n'.join(['# Where the old value is uncertain and the replacement can be skipped','',
    'The compiler operation stays on each mark. The supplied judge confirmed each former drop statement. The replacement text keeps the possible receipt.','',
    '| Program | Mark | Cleanup | Now | Omitted |','|---|---|---:|---|---|',
    *[f'| `{k}` | `{mid}` | {i} | {now} | {was} |'for k,mid,i,now,was in rows]])+'\n')
print(len(rows),'old-value claims deliberately omitted, all previously confirmed')
