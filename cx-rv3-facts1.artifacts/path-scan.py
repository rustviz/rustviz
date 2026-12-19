"""Locate vague captions on actual hover targets, then attribute each
one to candidate compiler evidence. A proof hit twice counts once per hover.
The two ends of one arrow are two targets. Counts are not proof of error."""
from read import *
import csv,runpy
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
lib=runpy.run_path(str(Path(__file__).parent/"panic-delta.py"))
tag,seq=sys.argv[1:3]
B=lib["B"]
phrase="On this path, "

def scan(args):
    pre,rel=args
    fam=pre[:-1] or (rel.parts[0] if rel.parts[0] in ("book","combos") else "corpus")
    hits=get(B/("hit-"+pre+tag)/rel)
    total=Counter(programs=1,targets=sum(bool(h.get("hit")) for j,h in hits["list"]))
    rows=[]
    if any(phrase in w for j,h in hits["list"] for w in h["words"]):
        doc=get(B/(pre+tag)/rel)
        rec=doc["audit"]["records"]
        total["records"]=sum(phrase in r["explain"] for r in rec)
        import hashlib
        assert hashlib.sha256(doc['timeline_panel'].encode()).hexdigest()==hits['hash']
        path=[r for r in rec if phrase in r["explain"] or phrase in r["brief"]]
        for slot,m in hits["list"]:
            if not m.get("hit"):continue
            x,y=(words.count(phrase) for words in m["words"])
            if not (x or y):continue
            total.update(hits=1,repeated=int(max(x,y)>1),Explain=x,Brief=y)
            origins={}
            # Diagnostic grouping only, never give coverage credit here.
            # Give both local and potential shared origins for coincident marks.
            for o in path:
                if o["mark"]!=m["id"] and not (
                    o["explain"] in m["words"][0] and o["brief"] in m["words"][1]):continue
                r=lib["proof"](o,rec)
                cue=r["cue"]
                origins[o["id"]]=[r["body"],r["fact"]["kind"],
                     list(cue)[0] if isinstance(cue,dict) else cue or "-",
                     r["arm"] or "-",r["witness"],o["explain"],o["mark"]==m["id"]]
            if not origins:total["no matching origin"]+=1
            rows.append([fam,str(rel)[:-2],slot,m["id"],x,y,*m["words"],
                         json.dumps(list(origins.values()),ensure_ascii=False)])
    total["figures_hits"]=int(bool(total["hits"]))
    total["figures_repeated"]=int(bool(total["repeated"]))
    return fam,total,rows

if __name__=="__main__":
    counts={}
    work=[]
    for pre in (sys.argv[3:] or ["","examples-","generated-"]):
        dirs=[prefix+pre+tag for prefix in ("","hit-")]
        a,b=[[p.relative_to(B/d) for p in files(d)] for d in dirs]
        assert a and a==b
        work.extend((pre,p) for p in a)
    with ProcessPoolExecutor(int(os.environ.get("JOBS",3))) as pool,open(seq,"w") as f:
        out=csv.writer(f,delimiter="\t",lineterminator="\n")
        out.writerow("suite program target mark Explain Brief text short origins".split())
        for family,total,rows in pool.map(scan,work,chunksize=12):
            counts.setdefault(family,Counter()).update(total)
            out.writerows(rows)
    counts["all"]=sum(counts.values(),Counter())
    for k,v in counts.items():print(k,json.dumps(v,sort_keys=True))
