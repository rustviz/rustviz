import os,re,subprocess
T=os.environ["TMPDIR"]; P="rustviz-lib/tests/truth_known.tsv"
old={tuple(l.split("\t")[:3]):l.split("\t")[3] for l in subprocess.run(["git","show","HEAD:"+P],capture_output=True,text=True).stdout.splitlines() if l and l[0]!="#"}
def cause(form,s,w):
    if "rustc makes no borrow" in w: return "a guard that only copies or moves is told as a borrow" if s.startswith("This line") else "a reference is copied, no borrow of what it points to"
    for p,c in ((r"gives back keeps","the result keeps the borrow, the text says it is over when the call returns"),(r"gives back doesn.t keep","the result keeps nothing, the text says it does"),(r"behind the loop","the borrow goes on behind the loop"),(r"isn't named","one of several holders is left out"),(r"doesn't get this borrow","told of another call than the one that borrows"),(r"ends on L|ended before|still in force|goes on behind","another end than rustc’s"),(r"holds no|no borrow of|gets no|keeps the borrow","a holder that doesn’t hold this borrow"),(r"moved|E0382|on some of the ways|without the condition|with the condition|didn't","true of some ways only"),(r"refuses it for","“can’t use h” names another line than the one rustc refuses it for"),(r"accepts","told unusable, rustc accepts it"),(r"closure takes","another part than the closure takes")):
        if re.search(p,w): return c
    return "single case"
rows=[]
for l in open(T+"/findings.tsv").read().splitlines():
    f=l.split("\t"); rows.append((f[0],f[1],f[2],old.get(tuple(f[:3])) or cause(f[0],f[3],f[4]),f[3],f[4]))
head="""# What the pages say and rustc contradicts today: form, program, mark, cause. See truth.rs.
# Written 2026-12-23 at ff16597d, when the check learned to decide every borrow. The list only
# shrinks: an entry whose claim is true again must be taken off. Of the Book only the two
# programs in truth.rs stand here. TRUTH_FINDINGS=<file> writes all findings with the page's
# sentence and rustc's answer.
"""
open(P,"w").write(head+"".join("\t".join(r)+"\n" for r in sorted({r[:4] for r in rows})))
import collections
for k,v in collections.Counter(r[3] for r in {r[:4] for r in rows}).most_common(): print(v,k)
for r in rows:
    if r[3]=="single case": print(r[4:],r[1])
