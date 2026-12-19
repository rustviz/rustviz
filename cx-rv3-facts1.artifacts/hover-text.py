"""Observe repeated sentences and possible sentence-internal capitals on real hovers."""
from read import *
from collections import Counter,defaultdict
import csv, re
sys.path.insert(0,"scripts")
from rv3_words import clauses,path
root=Path(os.environ["RUNDIR"])/"big"
writer=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
writer.writerow(('kind','suite','file','element','mark','hit','style','copies','text'))
counts=defaultdict(Counter)
words=Counter()
examples={}
tokens=re.compile(r'(?<![\w:.#])([A-Z][a-z]+)(?= [a-zA-Z0-9*])')
capital=re.compile(r'(?<![\w:.#])(?:(?:This|The|That|These|Those|An|Your|Its|Both|Either|Neither|Each|Every|There|You) (?=\w)|Parameter (?=[0-9]))')
def scan(tag,prefix):
    for f in files("hit-"+prefix+tag):
        rel=f.relative_to(root/("hit-"+prefix+tag))
        family=prefix[:-1] or (rel.parts[0] if rel.parts[0]in ("combos","book") else "corpus")
        t=counts[family]
        t["programs"]+=1
        done=set()
        for i,row in get(f)["list"]:
            hit=bool(row.get("hit"))
            marker=row["id"]
            t["marks"]+=1
            if hit:t["reached"]+=1
            def save(test,num,text):
                writer.writerow((test,family,str(rel)[:-2],i,marker,int(hit),style,num,text))
                flags.add(test)
                t[test+" extra "+style]+=num
            for style,text in zip(("explain","brief"),row["words"],strict=True):
                flags=set()
                sentences=Counter(clauses(text))
                for s,k in sentences.items():
                    if k>1:save("duplicate",k-1,s)
                    if any(capital.finditer(s,1)):
                        save("capital",k,s)
                    for m in tokens.finditer(s,1):
                        if m[1]=="Rust":continue
                        words[m[1]]+=k
                        examples.setdefault(m[1],s)
                for test in flags:
                    t[test+" "+style]+=1
                    if hit:t[test+" hit "+style]+=1
                    done.add((test,style))
        for test,style in done:
            t[test+" programs "+style]+=1

if __name__=="__main__":
    for family in ("","examples-","generated-"):
        scan(sys.argv[1],family)
    counts["all"]=sum(counts.values(),Counter())
    print(json.dumps(counts,sort_keys=True),file=sys.stderr)
    for key,n in words.most_common():
        print(n,key,examples[key],file=sys.stderr,sep='\t')
