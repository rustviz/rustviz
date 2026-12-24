"""Verify the exceptions to the two stronger spelling-only comparisons.
One source token can introduce more than one compiler binding and a
closure frame names a variable in addition to the names on the marks.
"""
from pathlib import Path
import json,sys,gzip,re
root=Path(sys.argv[1])
sizes=json.load(open(root/'subscripts.json'))
delta=json.load(gzip.open(root/'labels.json.gz'))
result=[]


def raw(k):
    return json.load(gzip.open(root/'pages'/(k+'.json.gz')))['checks']


for k,errs in sizes['review'].items():
    d=raw(k)
    for why,b,i,label,spans in errs:
        assert why=='larger than declarations'
        v=next(body for body in d['rustc']if body['body']==b)
        name=v['vars'][i]['names'][0]['name']
        bindings={j:y['ty']for j,y in enumerate(v['vars']) if y['user'] and not y['guard_ref'] and
                  any(n['source']['span'] in spans and n['name']==name for n in y.get('names',[]))}
        shown={p['local']:c['label'] for m in d['marks']['list'] if m['body']==b and m['kind']=='Header'
               for c in [m['on']['Column']]for p in c['places'] if p['local'] in bindings and not p['projection']}
        assert len(bindings)==2 and set(shown.values())=={name,name+'₂'} and shown[i]==label
        assert len(set(bindings.values()))==2
        for local in bindings:
            assert any(e['k'] in ('Assignment','CallResult') and e.get('place')==dict(local=local,projection=[])
                       for e in v['events'])
        result.append(dict(file=k,spans=spans,locals=bindings,headers=shown))

for k,(out,added) in delta.items():
    d=raw(k)
    [a],[z]=map(lambda seq:list(map(json.loads,seq)),(out,added))
    assert a[1]=='Frame' and a[:3]==z[:3] and a[4:]==z[4:]
    old,heading=a[3]['Frame'],z[3]['Frame']
    assert old+'₂'==heading
    types={}
    for m in d['marks']['list']:
        if m['kind']!='Header':continue
        c=m['on']['Column']
        if c['label'] not in [old,heading]:continue
        v=next(body for body in d['rustc']if body['body']==c['body'])
        i=c['places'][0]['local']
        var=v['vars'][i]
        types[c['label']]=[i,var['ty'],var['names'][0]['source']['line']]
    assert types[heading][1].startswith('{closure@') and types[heading][2]==z[2][0]
    assert not types[old][1].startswith('{closure@') and types[old][2]!=z[2][0]
    result.append(dict(file=k,old=a,new=z,locals=types))
print(root.name,'checked changes to frames and expanded bindings',len(result))
(root/'subscript-proof.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
