"""Contract-only controls. The independent final SVG reader never uses this data."""
import sys,os
from copy import deepcopy
from collections import Counter
from read import files,get
sys.path.insert(0,"scripts")
from rv3_rustc_events import sentence_units
tests={"Build":"DuringBuild","UnnamedCall":"DuringCall","Pointer":"Address"}
totals=Counter()
for mode in sys.argv[1:]:
    for file in files(mode):
        import zlib
        raw=zlib.decompress(file.read_bytes())
        if not any(('"'+s+'"').encode() in raw for s in tests.values()):
            continue
        audit=get(file)["audit"]
        seen=set()
        units=sentence_units(audit)
        for n,r in enumerate(audit['records']):
            h=r.get('phrase')
            if not isinstance(h,str) or h not in tests:continue
            if not units[n]:
                print(file,h,n,[{k:w.get(k)for k in ["mark","range","brief_range","phrase","fact","witness","arm","label","cue","pointer_input"]} for w in audit["records"] if w["mark"]==r["mark"] and w.get("phrase")])
            a,b=units[n]
            assert a==n and (a,b)==units[b]
            p,q=[audit["records"][k] for k in [a,b]]
            assert q['phrase']==tests[h] and b not in seen
            seen.add(b)
            totals[h,"valid"]+=1
            if totals[h,"valid"]>2:continue
            cases=[(('body',),-100),(('node',),-1),(('mark',),'other'),(('cue',),'other'),
                   (('arm',),'another'),(('range',0),q['range'][0]+1),
                   (('brief_range',0),q['brief_range'][0]+1),(('fact','loan','index'),-10),
                   (('fact','loan','issue'),'bb999[0]'),(('fact','loan','source','name'),'unknown'),
                   (('fact','kind'),'other'),(('witness',),'Point(At(bb9999[1]))')]
            if h=='Pointer':
                cases+= [(('pointer_input',k),v)for k,v in [
                    ('address','bb99[0]'),('after','bb99[0]'),('call','bb99[0]'),('argument',8),
                    ('source',q['pointer_input']['passed']),('holder',{})]]
            else:
                cases+=[(('fact','site'),'other'),(('fact','method'),'method')]
            for path,new in cases:
                other=deepcopy(q)
                field=other
                for key in path[:-1]:field=field[key]
                assert field[path[-1]]!=new
                field[path[-1]]=new
                u=sentence_units({"records":[p,other]})
                assert not u[0] and not u[1],(file,h,path,u)
                totals[h,'killed']+=1
        assert seen=={n for n,r in enumerate(audit['records']) if r.get('phrase') in list(tests.values())}
for k in sorted(totals):print(*k,totals[k])
assert set(tests)=={k for k,v in totals.keys() if v=="valid"}
