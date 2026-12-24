"""Reproduce the frozen sample. Ask rustc on compilable written sites.
Other claims (temporary stores, drop glue, scope and branch identity)
require evidence from the actual unmodified body. Include the MIR sites
and activities behind each statement. No program is run.
"""
from pathlib import Path
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor
import gzip,json,os,random,sys,tempfile,subprocess

root,out=map(Path,sys.argv[1:3])
rows=[json.loads(line) for line in (root/'instruction-proof.jsonl').open()]
population=sorted(x for x in rows if x[0]=='review')
assert len(population)==5180
sample=random.Random(20261224).sample(population,40)
files=json.loads((root/'sources.json').read_text())
out.mkdir(exist_ok=True,parents=True)
(out/'sample.json').write_text(json.dumps(sample,ensure_ascii=False,indent=2)+'\n')
rustc=str(Path(os.environ['TC'])/'bin/rustc')
# Each variation independent. Prefix to a line or surround one
# existing expression in a block, on the same line and in the same body.
questions={
  1:[(27,'drop(p);')],
  2:[(5,'let _: &&str = old;')],
  3:[(8,'drop(a);')],
  4:[(28,'let _ = &*m;'),(29,'let _ = &*m;'),(32,'let _ = &*m;')],
  5:[(28,'drop(b);'),(31,'drop(b);'),(37,'drop(b);')],
  6:[(22,'let _: &mut String = x;')],
  7:[(7,'drop(c);')],
  8:[(94,'drop(b);'),(98,'drop(b);'),(99,'drop(b);')],
  9:[(30,'drop(s);'),(42,'drop(s);'),(43,'drop(s);'),(44,'drop(s);')],
 10:[(7,'n / 2','{ let _: i32 = n; n / 2 }')],
 11:[(55,'let _ = &s;')],
 12:[(70,'let _: fn() = notify;')],
 13:[(18,'let _: &Option<String> = &o;')],
 14:[(8,'let _ = &*right;'),(15,'let _ = &*right;')],
 15:[(5,'drop(b);')],
 16:[(15,'let _: Option<&String> = u;')],
 17:[(17,'let _ = &mut second;'),(17,'let _ = &second;')],
 18:[(15,'let _ = &mut second;')],
 19:[(3,'println!("{x}")','{ let _ = &t.1; println!("{x}"); }'),(4,'}', '} let _ = &t.1;')],
 20:[(7,'drop(greeting);'),(13,'let _ = &greeting;')],
 21:[(55,'let _ = &e;'),(56,'let _ = &e;'),(58,'let _ = &e;')],
 22:[(6,'let _ = &t.1;'),(4,'println!("{}", x)','{ let _ = &t.1; println!("{}", x); }')],
 23:[(25,'let _: Option<&String> = t;')],
 24:[(29,'let _ = &b.1;'),(29,'let _ = &b.0;')],
 25:[(11,'let _ = &mut iter;')],
 26:[(32,'drop(text);')],
 27:[(12,'let _: &D = &n;')],
 28:[(37,'let _ = &bp.a;'),(37,'let _ = &bp.b;')],
 29:[(53,'drop(b);'),(54,'drop(b);'),(57,'drop(b);')],
 30:[(86,'let _: u8 = n;'),(86,'drop(pattern);')],
 31:[(13,"let _: for<'a> fn((&'a mut String, &'a mut String)) -> &'a mut String = route;")],
 32:[(4,'let _: &mut String = x;'),(4,'let _: &&mut String = x;'),(4,'let _ = &a;')],
 33:[(4,'let _ = &l;'),(4,'let _: &String = &pair.0;')],
 34:[(18,'let _ = &*rest;')],
 35:[(31,'drop(w1);'),(33,'drop(w1);')],
 36:[(32,'let _ = &if_pair.1;'),(30,'let _ = &if_pair.1;')],
 37:[(6,'let _ = &x;'),(6,'let _: &String = &v;')],
 38:[(6,'let _: &str = actual;')],
 39:[(11,'drop(a);'),(13,'drop(a);'),(15,'drop(a);')],
 40:[(15,'let _ = &word;'),(15,'drop(text);')]
}

def ask(job):
    j,change=job
    source=Path(files[sample[j-1][2]]).read_text()
    lines=source.splitlines()
    if change:
        line,*edits=change
        if len(edits)==1:lines[line-1]=edits[0]+' '+lines[line-1]
        else:
            before,after=edits
            assert before in lines[line-1],(j,change,lines[line-1])
            lines[line-1]=lines[line-1].replace(before,after,1)
    with tempfile.TemporaryDirectory() as tmp:
        proc=subprocess.run([rustc,'-','--edition','2024','--crate-type=lib','--crate-name=r','--emit=metadata',
                 '--error-format=json','-o','r.rmeta'],input='\n'.join(lines)+'\n',cwd=tmp,text=True,capture_output=True,timeout=60)
    assert proc.returncode in (0,1)
    result=[]
    for row in proc.stderr.splitlines():
        if not row.startswith('{'):continue
        m=json.loads(row)
        if m['level']!='error' or not m['spans']:continue
        result.append([(m.get('code')or{}).get('code'),m['message'],
                      [(s['line_start'],s.get('label'))for s in m['spans']]])
    assert (proc.returncode==0)==(not result)
    if change is None:assert not result,(j,result)
    return j,change,result

def witness(j):
    _,_,key,mid,kind,form,why,cause,_=sample[j-1]
    page=json.load(gzip.open(root/'pages'/(key+'.json.gz')))
    w={b['body']:b for b in page['checks']['witnesses']}
    raw={b['body']:b for b in page['checks']['rustc']}
    m=page['checks']['marks']
    mark=m['list'][next(v for k,v in m['elements'] if k.replace('\ue000','')==mid)]
    verdicts=json.load(gzip.open(root/'truth-programs'/(key+'.json.gz')))['rows']
    [sentence,*_]=[x[1] for x in verdicts if x[0]==mid and x[7]==why and x[3]==form and x[5]==cause]
    proof=[]
    for b,part in mark['reason']['parts']:
        r=raw[b]
        for c in part['causes']:
            table=w[b]
            at=table['locations'][c['at']]
            p=dict(body=r['name'],row=c['row'],at=at,fact=c['fact'],data=c['data'],
                   events=[x for x in r['events'] if x['at']==at],site=r['sites']['bb%d[%d]'%tuple(at)])
            if 'End' in c['fact']:
                rel=table['releases'][c['fact']['End']]
                p.update(end=rel,loan=r['loans'][rel['loan']])
                p['edge']=[table['locations'][rel[s]] if rel.get(s)!=None else None for s in ('from','to')]
            if 'Cleanup' in c['fact']:p['cleanup']=table['cleanup'][c['fact']['Cleanup']]
            if 'Cleanup' in c['fact'] or 'End' in c['fact']:
                p['runtime']=[x for x in r['runtime'] if x['at']==at or x['cleanup'] and j==26]
                p['box']=[x for x in r['runtime_graph'] if x.get('box') and x['at']==at]
            proof.append(p)
    body=mark['body']
    if body not in raw:body=mark['reason']['parts'][0][0]
    tooltip=[el.get('data-tooltip-text')for el in ET.fromstring(page['timeline_panel']).iter()
             if el.get('data-rv-id','').replace('\ue000','')==mid]
    assert tooltip and tooltip[0],(j,mid)
    # The compiler dump also has the instructions on either side. E.g.
    # the second move when an argument is first put in a scratch local.
    evidence=dict(index=j,file=key,mark=mid,sentence=sentence,complaint=cause,caption=tooltip[0],reasons=proof)
    return evidence,dict(index=j,compiler=raw[body])

jobs=[(i,q)for i,qs in questions.items() for q in [None,*qs]]
with ThreadPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
    results=list(pool.map(ask,jobs))
    evidence,bodies=map(list,zip(*pool.map(witness,questions)))
(out/'mir.json.gz').write_bytes(gzip.compress(json.dumps(bodies,separators=(',',':'),ensure_ascii=False).encode(),mtime=0))
(out/'probes.json').write_text(json.dumps(results,indent=2,ensure_ascii=False)+'\n')
(out/'evidence.json').write_text(json.dumps(evidence,indent=2,ensure_ascii=False)+'\n')
for j,q,errors in results:
    if q:print(j,q[0],q[-1][:23],','.join(str(e[0])for e in errors) if errors else 'accepted')
