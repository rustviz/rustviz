"""Observe which bodies, places and insertions the independent checker used.

Recheck the contradicted programs with its unmodified check(). Its public
extra hook gets and returns the very same items. After check returns we look
at its plan and the rendered mark. Verify the multiset of verdicts, including
the reason codes and the marks, against the uninstrumented run.
"""
import collections,gzip,json,os,re,sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

outer,judge=map(Path,sys.argv[1:3])
limit=int(sys.argv[3]) if len(sys.argv)>3 else None
sys.path[:0]=[str(Path(__file__).resolve().parent),str(judge/'scripts')]
import ask_limit
import text_truth as check
from truth import claims
from collections import Counter,defaultdict
sources=json.loads((outer/'sources.json').read_bytes())

def raw():
    pending=''
    with (outer/'truth-all.tsv').open() as f:
        next(f)
        for line in f:
            if re.match(r'^[^\t]+\t[^\t]+\t(?:confirmed|contradicted|undecided)\t',line):
                if pending:yield pending.rstrip('\n').split('\t',8)
                pending=line if '\tcontradicted\t' in line else ''
            elif pending:pending+=line
        if pending:yield pending.rstrip('\n').split('\t',8)
raw_answers=defaultdict(Counter)
for prog,mid,v,k,form,way,why,sent,reason in raw():
    raw_answers[prog.replace('/','__')][mid,v,k,form,way,why]+=1

def run(key):
    path=Path(sources[key])
    page=json.loads(gzip.decompress((outer/'translated'/(key+'.json.gz')).read_bytes()))
    context=[]
    def see(items):
        context.append(sys._getframe(1))
        return items
    results,stats=check.check(path,page=page,extra=see)
    if stats.get('failed'):return key,[],stats.get('why','check failed')
    frame=context.pop()
    env=frame.f_locals
    plan=env['plan']
    others=env['others']
    checker=env['prog']
    data=json.loads(gzip.decompress((outer/'pages'/(key+'.json.gz')).read_bytes()))
    checks=data['checks']
    marks=checks['marks']
    clean=lambda s:s.replace('\ue000','')
    by_id={clean(i):marks['list'][j] for i,j in marks['elements']}
    raw_id={clean(i):i for i in data['claims']}
    names={b['body']:b['name'] for b in checks['rustc']}
    rows=[]
    tally=Counter()
    changes=[]
    path=outer/'truth-programs'/(key+'.json.gz')
    original=json.loads(gzip.decompress(path.read_bytes()))['rows'] if path.exists() else None
    if original is not None: assert len(original)==len(results),key
    for j,(mid,sentence,kind,form,a) in enumerate(results):
        grade=(a.v,a.why,a.way,a.cause)
        if original is not None:
            before=original[j]
            assert before[:4]==[mid,sentence,kind,form], (key,j,mid)
            if before[4]!=a.v or before[6:]!=list(grade[2:]):
                changes.append([key,j,mid,sentence,kind,form,before[4:],grade])
            grade=before[4:]
        verdict,why,way,cause=grade
        if verdict!='contradicted': continue
        tally[mid,verdict,kind,form,way,cause or '']+=1
        mark=by_id.get(mid)
        row={'id':mid,'file':key,'kind':kind,'form':form,'cause':cause,
             'available':[b.name for b in checker.bodies],'way':way,'text':sentence,'why':why,'page':data['claims'].get(raw_id.get(mid,mid)),
             'translated':page['claims'].get(raw_id.get(mid,mid))}
        if mark:
            row.update(body=names.get(mark['body']),on=mark['on'],mark=mark['kind'],proof=mark['reason'])
        if j<len(plan):
            (i,w,lm,c,n),body,gaps=plan[j]
            assert i==mid, (i,mid)
            choices=[b for b in [body,*others.get(id(c),())] if b is not None]
            fields={}
            for tag,label in c.k.items():
                if not isinstance(label,(claims.Name,claims.Names)):continue
                for num,x in enumerate(claims.names(label)):
                    by=[checker.find(b,x,w[1])[0] for b in choices]
                    fields[tag+str(num)]=[str(x),getattr(x,'place',None),by]
            row.update(judged=[b.name for b in choices],position=w,gaps=list(gaps),claim=n,
                       parts=fields,heads=c.heads,translated_index=c.nth,translated_tag=c.tag)
        rows.append(row)
    frame.clear()
    if tally!=raw_answers[key]:
        return key,rows,[str(tally-raw_answers[key])[:215],str(raw_answers[key]-tally)[:215]]
    return key,rows,None,changes

if __name__=='__main__':
    keys=sorted(raw_answers)[:limit]
    total=0
    failed=[]
    drift=[]
    tag='trace-test' if limit else 'trace'
    print(len(keys),'programs,',sum(sum(raw_answers[k].values()) for k in keys),'verdicts',flush=True)
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool,(outer/(tag+'.jsonl')).open('w') as out:
        for ix,(k,rows,err,*diff) in enumerate(pool.map(run,keys,chunksize=1)):
            if err:failed.append([k,err])
            if diff:drift.extend(diff[0])
            total+=len(rows)
            for r in rows:print(json.dumps(r,separators=(',',':'),ensure_ascii=False),file=out)
            if ix%500==499:print(ix+1,total,len(failed),flush=True)
    (outer/(tag+'-differences.json')).write_text(json.dumps(failed,indent=2)+'\n')
    (outer/(tag+'-replay.json')).write_text(json.dumps(drift,indent=2,ensure_ascii=False)+'\n')
    print('changes on repeat of the same questions:',len(drift),'in',len({x[0] for x in drift}),'programs')
    print('observed',total,'differing programs',len(failed),str(failed[:1])[:215])
