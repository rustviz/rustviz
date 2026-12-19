"""Inventory only, not a path rule. Select English conjunctions of two
tests mentioning the same name, so we can check their timing in MIR."""
from read import *
import re,csv
from collections import Counter
sys.path.insert(0,"scripts")
from rv3_words import clauses
root=Path(os.environ["RUNDIR"])/"big"
w=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
w.writerow("suite file element mark reached style cue words".split())
test=re.compile(r'^(When |In the (?:if )?)([^,]*?) (?:and|then) (.*?)(?:,| branch,)')
def tokens(s):
    return set(re.findall(r'\b[^\W\d]\w*\b',s))-set("the branch first second matches in on this if matching same is or when that true false test succeeds fails an has comparison result of slice a".split())|({"a"}if re.search(r'\ba\s*(?:[=<>!]|\bis\b)',s)else set())
n=Counter()
c=Counter()
for prefix in ("","generated-","examples-"):
    for f in files("hit-"+prefix+sys.argv[1]):
        rel=f.relative_to(root/("hit-"+prefix+sys.argv[1]))
        family=prefix[:-1] or (rel.parts[0] if rel.parts[0]in ("combos","book") else "corpus")
        n[family]+=1
        for i,m in get(f)["list"]:
            for j,t in enumerate(m["words"]):
                for s in clauses(t):
                    q=test.search(s)
                    if q and tokens(q[2]) & tokens(q[3]):
                        w.writerow([family,str(rel)[:-2],i,m['id'],int(bool(m.get('hit'))),j,q[0],s])
                        c[q[0]]+=1
print(n,sum(n.values()),len(c),sum(c.values()),file=sys.stderr)
for k,t in c.most_common():print(t,k,file=sys.stderr)
