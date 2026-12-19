"""Look for compiler assertion/panic calls and affected explanations in complete renders."""
from read import *
import csv,re,multiprocessing
base=Path(os.environ['RUNDIR'])/"big"
def one(pair):
 tag,f=pair
 lines=zlib.decompress(f.with_suffix(".rustc").read_bytes()).splitlines()
 facts={};out=[]
 for line in lines:
    if not (b'_macro"' in line or b'"panic":true' in line or b'"panic_target"' in line):
        continue
    b=json.loads(line)
    bb=b["blocks"]
    for block in bb:
        diag=block.get("failure_macro")
        target=block.get("panic_target")
        if not diag and not target and not block.get("panic"):continue
        n=b["body"];at=block["end"][0]
        entry=[at];seen=set();splits=[]
        while entry:
            step=entry.pop()
            if step in seen:continue
            seen.add(step)
            for k,q in enumerate(bb):
                if q['cleanup'] or not q['real'] or [step,0] not in q['targets']:continue
                if q.get('switch'):splits.append([k,step])
                else:entry.append(k)
        facts.setdefault(n,[]).append((at,diag or "explicit",target or "other",sorted(splits)))
 if not facts and not any(x in f.name for x in ('unwind','panic','assert')):return []
 d=get(f)
 for n,s in facts.items():
    for x in s:out.append([tag,str(f.relative_to(base/tag))[:-2],n,"block",*x,"",""])
 for r in d["audit"]["records"]:
    n=r["body"]
    words=r["explain"]+" | "+r["brief"]
    kind=r['fact']['kind']
    if re.search("unwind|[Cc]leanup|diverge|panics|assertion",words) or n in facts and (r.get("arm") or re.search('branch|On this path|skips the if|panic!',words)):
        cue=r.get("cue")
        out.append([tag,str(f.relative_to(base/tag))[:-2],n,kind,r["mark"],r["witness"],r.get("arm"),str(cue),r["explain"],r["brief"]])
 return out
if __name__=="__main__":
 out=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
 with multiprocessing.Pool(int(os.getenv('JOBS',3))) as pool:
    pairs=[(tag,f) for tag in sys.argv[1:] for f in files(tag)]
    count=collections.Counter(t for t,f in pairs)
    incidents=collections.Counter()
    for records in pool.imap(one,pairs,8):
        for row in records:
            incidents[row[0],row[3] if row[3]!="block" else row[5]]+=1
            out.writerow(row)
    print(count,incidents,file=sys.stderr)
