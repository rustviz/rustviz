"""Account for every previously contradicted insertion, including loss of coverage."""
from pathlib import Path
import collections,json,sys

old,new=map(Path,sys.argv[1:3])
def by_program(root):
    result=collections.defaultdict(list)
    for line in (root/'exact.jsonl').open():
        i=json.loads(line)
        if i[1] not in ['different body','different declaration','no HIR column','unresolved name','probe failed']:
            result[i[2]].append(i)
    return result

def name(i):
    return (i[8],i[3],i[4],tuple(i[13]),i[5])
prior=by_program(old)
after=by_program(new)
cases=collections.Counter()
programs=collections.defaultdict(set)
examples={}
for prog,issues in prior.items():
    file=new/'tables'/(prog+'.json')
    candidate=collections.defaultdict(list)
    for body in json.load(file.open())['bodies'] if file.exists() else []:
        for above,below,s,label,_,_,_,_,word,_ in body['positions']:
            key=body['bindings'].get(str(s))
            if key and (word is None or word['claim']!='OtherPathBeside'):
                candidate[body["name"],label,tuple(key)].append((above,below))
    rest=collections.defaultdict(set)
    for curr in after[prog]:
        rest[name(curr)].add(curr[0])
    for i in issues:
        k=i[0]
        fn,r,v,ident,op=name(i)
        if not any(a<r<=b for a,b in candidate[fn,v,ident]):
            why='no solid line'
        elif k=='state':why='persists' if k in rest[name(i)] else 'agrees'
        elif {'word','unexplained-read'} & rest[name(i)]:why='persists'
        else:why='no conflict'
        key=k+' '+why
        cases[key]+=1
        programs[key].add(prog)
        examples.setdefault(key,[prog,fn,r,v,op])
for prog,new_issues in after.items():
    prev={(i[0]=='state',name(i)) for i in prior[prog]}
    for i in new_issues:
        if (i[0]=='state',name(i)) in prev:continue
        key=i[0]+' newly found'
        cases[key]+=1
        programs[key].add(prog)
        examples.setdefault(key,[prog,*name(i)])
report={k:[n,len(programs[k]),examples[k]] for k,n in sorted(cases.items())}
(new/'coverage.json').write_text(json.dumps(report,indent=2)+'\n')
print(old.name,'to',new.name,'disposition (cases/programs)',', '.join(f'{k} {n}/{p}' for k,(n,p,_) in report.items()))
