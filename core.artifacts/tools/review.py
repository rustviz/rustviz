"""Gather compiler evidence for a frozen draw and compile independent copies.

Usage: python3 review.py ROOT DRAW [--ask copies.json] [--evidence]
ROOT is an audited render directory. DRAW contains questions.json.
A copy is one prefix [line, text] or one replacement [line, old, new].
Several copies for one question always start from its original source.
"""
import argparse,gzip,json,os,subprocess,tempfile
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('root',type=Path)
p.add_argument('draw',type=Path)
p.add_argument('--ask',type=Path)
p.add_argument('--evidence',action='store_true')
opts=p.parse_args()
root,out=opts.root,opts.draw
items={i['number']:i for i in json.loads((out/'questions.json').read_bytes())['items']}
sources=json.loads((root/'sources.json').read_bytes())
def write(name,records):
    (out/name).write_text(json.dumps(records,ensure_ascii=False,indent=2)+'\n')

def evidence(item):
    i=item['number']
    _,group,key,mid,kind,form,why,cause,_=item['record']
    page=json.load(gzip.open(root/'pages'/(key+'.json.gz')))
    w={b['body']:b for b in page['checks']['witnesses']}
    raw={b['body']:b for b in page['checks']['rustc']}
    m=page['checks']['marks']
    marks=[m['list'][v]for k,v in m['elements'] if k.replace('\ue000','')==mid]
    verdicts=json.load(gzip.open(root/'truth-programs'/(key+'.json.gz')))['rows']
    sentences=[x[1] for x in verdicts if x[0]==mid and x[7]==why and x[3]==form and x[5]==cause]
    assert marks and sentences,(i,mid,kind,form,why,cause)
    proof=[];bodies={}
    for mark in marks:
        for b,part in mark['reason']['parts']:
            r=raw[b]
            bodies[b]=r
            for c in part['causes']:
                table=w[b]
                at=table['locations'][c['at']]
                q=dict(body=r['name'],row=c['row'],at=at,fact=c['fact'],data=c['data'],
                       events=[x for x in r['events'] if x['at']==at],site=r['sites']['bb%d[%d]'%tuple(at)])
                if 'End' in c['fact']:
                    rel=table['releases'][c['fact']['End']]
                    q.update(end=rel,loan=r['loans'][rel['loan']])
                    q['edge']=[table['locations'][rel[s]] if rel.get(s)!=None else None for s in ('from','to')]
                if 'Cleanup' in c['fact']:q['cleanup']=table['cleanup'][c['fact']['Cleanup']]
                q['runtime']=[x for x in r['runtime'] if x['at']==at]
                q['box']=[x for x in r['runtime_graph'] if x.get('box') and x['at']==at]
                proof.append(q)
    return dict(index=i,file=key,mark=mid,sentences=sentences,complaint=cause,
                caption=item['caption'],reasons=proof), dict(index=i,bodies=list(bodies.values()))

def compile_copy(job):
    i,change=job
    src=Path(sources[items[i]['record'][2]])
    lines=src.read_text().splitlines()
    if change:
        n,*trial=change
        if len(trial)==1:
            lines[n-1]=trial[0]+' '+lines[n-1]
        else:
            old,new=trial
            assert old in lines[n-1],(i,n,old,lines[n-1])
            lines[n-1]=lines[n-1].replace(old,new,1)
    with tempfile.TemporaryDirectory() as work:
        proc=subprocess.run([str(Path(os.environ['TC'])/'bin/rustc'),'-','--edition','2024',
                 '--crate-type=lib','--crate-name=r','--emit=metadata','--error-format=json',
                 '-o','r.rmeta'],input='\n'.join(lines)+'\n',cwd=work,text=True,
                 capture_output=True,timeout=90)
    assert proc.returncode in (0,1),(i,change,proc.stderr[:400])
    result=[]
    for row in proc.stderr.splitlines():
        if not row.startswith('{'):continue
        m=json.loads(row)
        if m.get('level')!='error' or not m.get('spans'):continue
        result.append([(m.get('code')or{}).get('code'),m['message'],
                      [(s['line_start'],s.get('label'))for s in m['spans']]])
    assert (proc.returncode==0)==(not result),(i,change,proc.stderr[:400])
    if change is None:assert not result,(i,result)
    return i,change,result

with ThreadPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
    if opts.evidence:
        proofs,bodies=map(list,zip(*pool.map(evidence,items.values())))
        (out/'mir.json.gz').write_bytes(gzip.compress(json.dumps(bodies,separators=(',',':'),ensure_ascii=False).encode(),mtime=0))
        write('evidence.json',proofs)
        print(len(proofs),'questions,',sum(len(x['reasons'])for x in proofs),'reasons')
    if opts.ask:
        trials=json.loads(opts.ask.read_text())
        jobs=[(int(i),q) for i,copies in trials.items() for q in [None,*copies]]
        results=list(pool.map(compile_copy,jobs))
        write('probes.json',results)
        totals=Counter()
        for j,q,errors in results:
            totals['control'if q is None else 'refused'if errors else'accepted']+=1
            if q:print(j,q[0],q[-1][:28],','.join(str(e[0])for e in errors) if errors else 'accepted')
        print(dict(totals))
