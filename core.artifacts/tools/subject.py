"""Ask rustc about the subject of a line, independently of the column.

A line can say what is borrowed about a field or the referent of a
reference. Retain the original questions (including the column test).
Only generate additional questions for places a reader can write.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor,ThreadPoolExecutor
from pathlib import Path
import importlib.util,json,gzip,sys,os,re,tempfile,subprocess
read,original,anchors,location,cache=map(Path,sys.argv[1:6])
jobs=int(os.environ['STEVEDORE_THREADS'])
args0=sys.argv
sys.argv=[str(read),'.',str(cache),str(jobs)]
spec=importlib.util.spec_from_file_location('probe',read)
probe=importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)
sys.argv=args0
refusal={('Shared','mut'):'E0502', ('Shared','assign'):'E0506',
         ('Mutable','read'):'E0502', ('Mutable','mut'):'E0499'}

def spelling(w):
    name=w['text']
    depth=0
    while name.startswith('what ') and name.endswith(' points to'):
        name=name[5:-10]
        depth+=1
    if not re.fullmatch(r'(?:r#)?[^\W\d]\w*(?:\.(?:\w+|r#\w+))*',name):return None
    return '*'*depth+name

def one(item):
    path=item['program']
    sheet=original/'tables'/(path+'.json')
    lookup=(anchors/'states'/(path+'.json')).with_suffix('.lookup')
    if not (sheet.exists() and lookup.exists()):return [],{'no comparison':1}
    ids={(f,r,v):ident for f,r,v,ident in json.loads(lookup.read_bytes())}
    cases=Counter()
    queries=[]
    for body in json.loads(sheet.read_bytes())['bodies']:
        fn=body['name']
        for a,b,s,label,decl,n,e,ops,caption,edges in body['positions']:
            claim=caption['claim'] if caption else {}
            if 'Borrowed' not in claim:continue
            info=claim['Borrowed']
            what=info['what']
            shown=spelling(what)
            for r in range(a+1,b+1):
                row=item['lines'].get(str(r))
                if not row or row['unreachable']:continue
                variable=label.split('.')[0]
                got=ids.get((fn,r,variable))
                if not got or body['bindings'].get(str(s))!=got:
                    cases['other or unresolved binding']+=1
                    continue
                if not shown:
                    cases['no source expression']+=1
                    continue
                if shown.lstrip('*').split('.')[0]!=variable:
                    cases['other subject']+=1
                    continue
                if label==shown:
                    cases['column itself']+=1
                    continue
                how=info['how']
                expected={'mut':False,'read':how=='Shared'}
                if how=='Shared':expected.update(assign=False)
                cases['referent' if shown.startswith('*') else 'part']+=1
                for op,want in expected.items():
                    key=(path,r,shown,op)
                    queries.append((key,want,fn,label,what,how,row['vars'].get(shown,{}).get(op)))
    return queries,dict(cases)

def ask(key):
    path,r,expr,op=key
    src=Path(path).read_text().rstrip('\n').splitlines()
    insert=probe.OPS[op].format(expr)
    with tempfile.TemporaryDirectory() as wd:
        try:
            ok,msgs=probe.rustc(wd,probe.put(src,r-1,insert))
            errors=[] if ok else probe.errors(msgs,r,len(insert)+1)
            if not ok and not errors:raise RuntimeError('no primary diagnostic')
        except (RuntimeError,OSError,subprocess.TimeoutExpired) as e:
            return key,[[None,'missing',str(e)[:110],[]]]
        return key,errors

if __name__=='__main__':
    with gzip.open(location,'rt') as f:items=[json.loads(l) for l in f]
    cases=Counter()
    programs=defaultdict(set)
    work=[]
    with ProcessPoolExecutor(jobs) as pool:
        for item,(batch,c) in zip(items,pool.map(one,items,chunksize=9)):
            cases.update(c)
            for k in c:programs[k].add(item['program'])
            work.extend(batch)
    answers={}
    if cache.exists():
        for line in cache.open():
            key,result=json.loads(line)
            answers[tuple(key)]=result
    new={q for q,_,_,_,_,_,a in work if a is None and q not in answers}
    print(len(work),'questions,',len(new),'new',flush=True)
    with ThreadPoolExecutor(jobs) as pool,cache.open('a') as log:
        for key,errors in pool.map(ask,sorted(new)):
            answers[key]=errors
            print(json.dumps([key,errors]),file=log,flush=True)
    with (original/'subjects.jsonl').open('w') as log:
        for key,want,fn,label,what,how,reply in work:
            if reply is None:reply=answers[key]
            here=[e for e in reply if e[1]=='here']
            if reply and not here:k='unmeasured '+str(reply[0][0])
            elif not want and here and not any(e[0]==refusal[how,key[-1]] for e in here):
                k='other refusal '+how+' '+key[-1]+' '+str(here[0][0])
                print(json.dumps([key,want,fn,label,what,how,reply]),file=log)
            elif want==bool(not reply):k='agree '+key[-1]
            else:
                k='conflict '+key[-1]+' '+('accepted' if not reply else here[0][0])
                print(json.dumps([key,want,fn,label,what,how,reply]),file=log)
            cases[k]+=1
            programs[k].add(key[0])
    counts={k:[n,len(programs[k])] for k,n in cases.most_common()}
    (original/'subjects.json').write_text(json.dumps(counts,indent=2)+'\n')
    print(original.name,'questions on named part or referent',len(work),'(cases/programs)',', '.join(f'{k} {n}/{m}' for k,(n,m) in counts.items()))
