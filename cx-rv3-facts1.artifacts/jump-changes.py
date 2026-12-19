"""Match every changed panel, including those with only a proof index change.

Run after jump-delta.py, which checks the distinct compiler sites. Also
count the clauses remaining after parsing the leading conditions, within
each fixture and style. Never use this comparison as a coverage rule.
"""
from read import *
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
import csv,re,hashlib
sys.path.insert(0,"scripts")
from rv3_observe import statement,clauses

B=Path(os.environ["RUNDIR"])/"big"
old,new,delta=sys.argv[1:4]
rows=defaultdict(list)
for t in csv.DictReader(open(delta),delimiter="\t"):
    rows[t["program"]].append(t)

def skeleton(panel,removed):
    for e in ET.fromstring(panel).iter():
        attrs=dict(e.attrib)
        ident=attrs.pop("data-rv-id", "")
        if ident in removed:
            assert e.tag.endswith("}circle") and not len(e) and ":dot:scope_end#occ-" in ident
            removed.remove(ident)
            continue
        ident=re.sub(r"(#occ-\d+-)\d+$",r"\1",ident)
        for k in ("data-rv-proofs","data-tooltip-text","data-tooltip-brief"):
            attrs.pop(k,None)
        groups=attrs.pop("class","").split()
        yield e.tag, ident, tuple(x for x in groups if x not in ("tooltip-trigger","fn-trigger")), attrs, (e.text or "").strip()
    assert not removed

def changes(data):
    counts=Counter(t["change"] for t in data)
    notes=[]
    if counts["newly worded"]:
        notes.append("Make the exit explicit on an existing mark")
    if counts["removed"]:
        notes.append("Retire the redundant synthetic scope dot after moving its clauses")
    if counts["silenced"]:
        notes.append("Move the last clause off the lexical dot, preserving the dot")
    if any(t["details"] for t in data):
        notes.append("Attach the same event to its proven exit")
    if any("On the break at L" in t["explain"] or "On the continue at L" in t["explain"] for t in data):
        notes.append("Name the jump row on the available column")
    if counts["words"]:
        notes.append("Distinguish passes or remove a clause now on the jump")
    for style in ("explain","brief"):
        diff=Counter()
        def add(words,n):
            for w in clauses(words):
                _,s=statement(w)
                diff[s[:1].lower()+s[1:]]+=n
        for t in data:
            add(t["old_"+style],-1)
            add(t[style],1)
        for s,n in (-diff).items():
            if s.endswith(" goes out of scope on both paths."):
                successor=s.partition(" goes out")[0]+(" goes out of scope." if style=="explain" else " leaves scope.")
                assert diff[successor]>=2*n
                notes.append("Split the two-path sentence by arrival")
            elif s.endswith(" until reassignment."):
                assert diff[s.replace("until reassignment.","until you assign it a new value.")]>=n
                notes.append("Spell out reassignment")
            elif s.startswith("rust checks a drop flag and drops "):
                pair={"initialized.":"it still holds a value.","it still holds a value.":"initialized."}
                prefix,_,end=s.rpartition(" only if ")
                assert diff[prefix+" only if "+pair[end]]>=n
                notes.append("Use the matching drop-flag wording at the new site")
            else:
                raise AssertionError((data[0]["program"],s,diff))
        if diff["this write runs no destructor for w."]>0:
            notes.append("Restore the no-destructor clause after drop(w) on L64")
    return counts,". ".join(dict.fromkeys(notes))+"."

def check(arg):
    prefix,f=arg
    suite=prefix[:-1] or (f.parts[0] if f.parts[0] in ("book","combos") else "corpus")
    name=str(f)[:-2]
    before,after=docs=[get(B/(prefix+build)/f) for build in (old,new)]
    assert before["code_panel"]==after["code_panel"]
    surfaces=[d["timeline_panel"] for d in docs]
    data=rows.get(name,[])
    if surfaces[0]==surfaces[1]:
        assert not data
        return suite,None
    hashes=[hashlib.sha256(s.encode()).hexdigest() for s in surfaces]
    observed=[get(B/("hit-"+prefix+build)/f) for build in (old,new)]
    assert hashes==[h["hash"] for h in observed]
    removed={t["mark"] for t in data if t["change"]=="removed"}
    assert list(skeleton(surfaces[0],removed))==list(skeleton(surfaces[1],set())),name
    if data:
        assert {t["suite"] for t in data}=={suite}
        counts,reason=changes(data)
    else:
        assert observed[0]["list"]==observed[1]["list"]
        clean=[re.sub(r' data-rv-proofs="[^"]*"', '', s) for s in surfaces]
        assert clean[0]==clean[1],name
        counts=Counter({"proof references":1})
        reason="Proof references renumbered during exit planning. Same words and hits."
    return suite,[suite,name,reason,*[counts[k] for k in kinds],*hashes]

kinds=["words","newly worded","removed","silenced","proof references"]
if __name__=="__main__":
    out=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
    out.writerow(["suite","file","reason",*kinds,old,new])
    stats=Counter()
    pairs=[]
    for pre in ("","examples-","generated-"):
        a,b=([f.relative_to(B/(pre+v)) for f in files(pre+v)]for v in (old,new))
        assert a==b and a
        pairs.extend((pre,f)for f in a)
    seen=set()
    with ProcessPoolExecutor(int(os.getenv("JOBS",4))) as pool:
        for suite,line in pool.map(check,pairs,chunksize=4):
            stats[suite,"inputs"]+=1
            if line:
                stats[suite,"changed"]+=1
                if line[-3]:
                    stats[suite,"only references"]+=1
                else:
                    seen.add(line[1])
                out.writerow(line)
    assert seen==set(rows)
    print(stats,file=sys.stderr)
