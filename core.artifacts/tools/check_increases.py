"""Check the compiler event and the formerly and presently drawn places for each growing group."""
from pathlib import Path
from collections import Counter
import json,os,sys,gzip,re,subprocess,tempfile
root=Path(sys.argv[1])
out=Path(sys.argv[2])
sources=json.loads((root/'sources.json').read_bytes())
def compile_one(k,at,var):
    src=Path(sources[k]).read_text().splitlines()
    if at:
        src[at-1]='let _ = &'+var+'; '+src[at-1]
    with tempfile.TemporaryDirectory() as d:
        p=subprocess.run([str(Path(os.environ['TC'])/'bin/rustc'),'-','--edition=2024','--crate-name=copy','--crate-type=lib',
                  '--emit=metadata','--error-format=json','-o','copy.rmeta'],
                 cwd=d,capture_output=True,text=True,input='\n'.join(src)+'\n',timeout=45)
    assert p.returncode in (0,1)
    diag=[json.loads(s)for s in p.stderr.splitlines()if s.startswith('{')]
    return [p.returncode,[[(x.get('code')or{}).get('code'),x['message']] for x in diag
                if x['level']=='error' and x['spans']]]
cases=json.load(gzip.open(out/'increases.json.gz'))
counts=Counter()
probes=[]
for x in cases:
    p=x['proof']
    place=x['row']
    line=p['line']
    event=p['source']['data']['Event']['what']
    previous=[int(n[1])for z,_,_ in p['before']if(n:=re.search(r'@L(\d+)',z))]
    if p.get('guard'):
        assert p['store']['at']==p['at']
        assert any(prev.get('Event',{}).get('what',{}).get('Transfer',{}).get('Lend',{}).get('to',{}).get('value',{}).get('Holder',{}).get('place')==p['store']['store']for _,_,prev in p['before'])
        if 'call'in p:
            dest=p['store']['store']['local']
            assert any(e['k']=='CallResult' for e in p['call']['events'])
            assert all(e.get('place',{}).get('local')!=dest for e in p['call']['events']if e['k']in ('Copy','Move'))
            counts['guard loan attributed to call']+=1
        else:
            assert event['Transfer']['Lend']['to']['value']=='ThisLine'
            counts['guard loan attributed to line']+=1
    elif 'call'in p:
        f=p['call']
        assert f['scope'][0]<=place<f['scope'][1]
        assert any(e['k']=='CallResult' for e in f['events'])
        if 'store'in p:
            assert any(v['at']==f['at']for v in p['releases'])
            counts['explicit loan ends at call']+=1
        else:
            assert any(v['k']=='Borrow'and v['loan']==None for v in p['events'])
            counts['shared reborrow inside call']+=1
    else:
        assert line in previous and place!=line and p['source']['arms']
        if 'Change'in event:
            assert any(e['k']=='Assignment'for e in p['events'])
            counts['writes in arms displayed on outer row']+=1
        else:
            name=p['code']
            assert name.isidentifier()
            boundary=place+(place>line)
            checks=[[i,compile_one(x['file'],i,name)]for i in (0,line,boundary)]
            assert checks[0][1][0]==checks[1][1][0]==0,(x["file"],checks)
            probes.append([x['file'],x['mark'],name,checks])
            if checks[2][1][0]:
                assert checks[2][1][1][0][0]in ('E0425','E0423'),checks
                counts['operand not in scope']+=1
            else:counts['other binding in scope']+=1
assert sum(counts.values())==len(cases)
(out/'increases-checked.json').write_text(json.dumps(dict(cases=counts,copies=probes),ensure_ascii=False,indent=2)+'\n')
print(dict(counts))
