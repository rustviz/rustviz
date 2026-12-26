"""Compare per-suite outcomes, individual disputes and counts by drawing rule."""
from pathlib import Path
from collections import Counter
import json,sys,re


def read(root):
    suites={}
    problems={}
    totals=Counter()
    counts={}
    for path in sorted(root.glob("*.log")):
        name=path.stem
        if name=="compile":continue
        s=path.read_text()
        hits=re.findall(r'^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored;',s,re.M)
        assert hits,path
        n=list(map(int,hits[-1]))
        suites[name]=n
        totals.update(dict(zip(["passed","failed","ignored"],n)))
        if name in ("regressions","book","fixture_facts","learner"):
            msg=re.search(r'^(\d+) failure\(s\) in (\d+) programs:\n((?:  [^\n]+\n)+)',s,re.M)
            issues=[] if not msg else msg[3].strip().splitlines()
            if msg:assert len(issues)==int(msg[1]),name
            problems[name]=[x.strip() for x in issues]
        elif name=="rv3_issues":
            problems[name]=re.findall(r'^FAIL (\S+) ',s,re.M)
            counts[name]=re.findall(r'^(\d+) of (\d+) issue tests pass',s,re.M)
        elif name=="pages":
            counts[name]=re.findall(r'^(\d+) new, (\d+) gone',s,re.M)
        elif name in ("drawing","drawing_routes"):
            ns=re.findall(r'^(\d+) programs, (\d+) findings\n.*?^(\d+) differences from',s,re.M|re.S)
            assert len(ns)==1,(path,ns)
            stats=Counter((a+" "+b) for a,b in re.findall(r'^(NEW|MORE|LESS|GONE) +(\S+) +',s,re.M))
            counts[name]=dict(all=ns[0],detail=stats)
        elif n[1]:
            problems[name]=re.findall(r'^test (\S+) \.\.\. FAILED',s,re.M)
    return dict(suites=suites,problems=problems,totals=totals,counts=counts)


def compare(old,new,out):
    data={}
    changes={}
    for tag,root in [("before",old),("after",new)]:
        d=read(root)
        print(tag,d["totals"],{k:len(v) for k,v in d['problems'].items()})
        data[tag]=d
    for k in sorted(set().union(*(d["problems"] for d in data.values()))):
        left,right=[Counter(d["problems"].get(k,[])) for d in data.values()]
        if left!=right:
            changes[k]=dict(gone=list((left-right).elements()),new=list((right-left).elements()))
    data["changes"]=changes
    out.write_text(json.dumps(data,indent=1,ensure_ascii=False)+"\n")
    print(str(changes)[:584])


if __name__=='__main__':
    compare(*map(Path,sys.argv[1:]))
