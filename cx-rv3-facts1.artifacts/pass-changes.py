"""Describe all CP58 changes, including any lost hovers and type notes.

Read independently archived SVG, compiler dumps, source panels and
annotation reports. The body, witness, fact and component identity must
agree before comparing changed sentences.
"""
from read import *
from concurrent.futures import ProcessPoolExecutor
from collections import Counter,defaultdict
import csv,runpy,re
library=runpy.run_path(str(Path(__file__).parent/"path-changes.py"))
items=library['items']
old,new,basename=sys.argv[1:4]
B=library['B']
normal=library['normal']
cue=library['cue']
common=library['common']
label=library['label']

def inputs(task):
    return library['compare_file'](task)

def pair(job):
    suite,name=job
    prefix=suite+'-' if suite in ('generated','examples') else ''
    a,z=[get(B/(prefix+v)/(name+'.z')) for v in (old,new)]
    left,right=map(library['records'],(a,z))
    rows=[]
    for key in dict.fromkeys([*left,*right]):
        for p,q in library['pair'](left.get(key,[]),right.get(key,[])):
            rows.append((key,p,q))
    return suite,name,rows

def condition(text):
    def converted(m):
        verb="When" if m[1]=="In" else "when"
        chosen=m[2]
        return verb+" "+(chosen+" matches" if chosen.isdecimal() else "Rust matches "+chosen)+", "
    return re.sub(r"\b([Ii]n) the (\w+) arm, ",converted,text)

def explain(name,k,p,q):
    kind=k[1]
    if not q:
        assert p and kind=="CopyBehavior" and name in (
           "box_payload_whole_move_898.rs", "generated/seed97001_001489.rs"),(name,k)
        return {"Copy note moved to an earlier transfer of the same type"}
    if not p:
        assert kind=="CopyBehavior" and cue(q) in ("All","SourceArm"),(name,k)
        return {"state Copy status on a transfer with a named condition"}
    why=set()
    if normal(p["mark"])!=normal(q["mark"]):
        assert kind=="StorageEnd" and "continue_after_moving_outer" in name
        why.add("scope end at continue leaves the fallthrough mark")
    if (p.get("witness")!=q.get("witness")):
        assert kind=="StorageEnd"
        why.add("separate the storage ends by pass or exit")
    if kind=="Caption/Related":
        def root(s):
            return re.sub(r"^(?:When the .+? arm runs|In the .+? arm|On this path), ","",s)
        for style in ("explain","brief"):
            if name=="generated/seed97001_000179.rs" and p[style].startswith("When o.is_some() is false and matching None, "):
                # L40-55 tests the same o in the else branch. No intervening write.
                assert q[style]==p[style].replace("When o.is_some() is false and matching None, ","In the None arm, ",1)
                why.add("use the local None arm of o instead of repeating its outer is_some failure")
            else:
                assert (condition(p[style])==q[style]
                        or root(p[style]).lower()==root(q[style]).lower()
                        or p[style].startswith("On this path, ") and
                        q[style].endswith(p[style].removeprefix("On this path, "))),(name,p[style],q[style])
        why.add("carry the arm condition to the related mark")
    elif not all(common(p,s).lower()==common(q,s).lower() for s in ("explain","brief")):
        if name=="match_ref_binding_borrows.rs" and kind in ("Store","End","LastUse"):
            assert q["mark"].startswith("t@L8:dot:")
            why.add("name both formatting borrows and their common end together")
        elif kind=="End":
            def endpoint(s):
                return s.lower().replace("created for ","for ").replace(
                    "ends when the call in println! returns.","ends on return in println!.")
            assert all(endpoint(common(p,s))==endpoint(common(q,s)) for s in ("explain","brief")),(name,k)
            why.add("adjust the length of the same formatter return clause")
        elif kind=="Consumed":
            assert common(p,"brief")==common(q,"brief")
            assert common(p,"explain").endswith("a new value.") and common(q,"explain").endswith("until reassignment.")
            why.add("compact the reassignment condition")
        elif kind in ("Store","Handoff"):
            assert name=="generated/seed97001_002509.rs"
            a,b=(p,q) if kind=="Store" else (q,p)
            assert common(a,"explain")==common(b,"explain")+" This write runs no destructor for s2."
            assert common(a,"brief")==common(b,"brief")+" No destructor for s2."
            why.add("attach the no-destructor clause to the handoff on the same assignment")
        elif kind=="Result":
            start=re.fullmatch(r"(.*?, )(\w+) receives unwrap’s mutable reference, with next’s result moved into unwrap\.",p["explain"])
            if start:
                first,item=start.groups()
                assert p["brief"]==f"{first}{item} gets unwrap’s result (move next’s result to unwrap)."
                assert q["brief"]==q["explain"]==f"{first}next borrows IterMut mutably until returning. Move next’s result into unwrap for {item}’s mutable reference."
                why.add("restore the omitted borrow of the iterator")
            else:
                assert name=="generated/seed97001_002571.rs",name
                for mode in ("explain","brief"):
                    assert "next borrows the IterMut iterator mutably until it returns." in p[mode]
                    assert q[mode].endswith("next borrows IterMut mutably until returning. Move next’s result into unwrap for m’s mutable reference.")
            why.add("keep the iterator’s borrow as well as the move into unwrap")
        else:
            raise AssertionError((name,kind,p["explain"],q["explain"]))
    l=label(q)
    if kind=="Result" and p["cue"]==q["cue"] and p["arm"]==q["arm"] and label(p)==l:
        assert why
    elif cue(q) in ("Enum","Pattern"):
        assert p["arm"]==q["arm"] and p["cue"]==q["cue"],(name,k)
        if label(p)!=l:
            assert condition(label(p))==l,(name,k,label(p),l)
            why.add("describe the tested outcome without claiming a location in an arm")
        else:
            assert l and any(q[s].startswith(l)!=p[s].startswith(l) for s in ("explain","brief")),(name,k,l)
            why.add("repeat the local heading after separating a conditional occurrence")
    elif cue(q)=="SourceArm":
        if " arm runs, " in l:
            why.add("condition on the selected arm for a later operation")
        else:
            why.add("identify the selected source pattern")
    elif cue(q)=="PassExits":
        why.add("name both exclusions before the update")
    elif cue(q)=="Frontier":
        why.add("distinguish which loop exits at this boundary")
    elif cue(q)=="CallTest":
        why.add("name the tested call and its outcome")
    elif cue(q)=="All":
        if "the loop on L" in l:
            why.add("distinguish repeated iterator tests by loop")
        elif "each pass" in l:
            why.add("state when the operation runs during a pass")
        elif " or " in l:
            why.add("name the short-circuit alternatives")
        else:
            why.add("give the selected pattern and tests")
    elif cue(q)=="-" and kind=="Caption/Related":
        pass
    else:
        raise AssertionError((name,cue(q),l))
    return why
if __name__=="__main__":
    with ProcessPoolExecutor(int(os.getenv("JOBS",3))) as pool:
        data=list(pool.map(pair,items,chunksize=4))
        if os.getenv("CHECK_INPUTS","1")=="1":
            changed=set()
            for prefix in ("","examples-","generated-"):
                left,right=[[f.relative_to(B/(prefix+v)) for f in files(prefix+v)] for v in (old,new)]
                assert left==right and left
                for path,test in zip(left,pool.map(inputs,[(prefix,r) for r in left],chunksize=10),strict=True):
                    if test:changed.add(str(path)[:-2])
                print("maps, raw exports, code panels checked",prefix or "main",len(left),file=sys.stderr)
            assert changed=={name for _,name in items}

    counts=Counter()
    types=Counter()
    table=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
    table.writerow("suite program changed_targets removed_dots moved_ends changed_reachable_before changed_reachable_after reason".split())
    with (B/(basename+"-effects.tsv")).open("w") as f:
        w=csv.writer(f,delimiter="\t",lineterminator="\n")
        w.writerow("program body witness kind before_mark after_mark before_arm after_arm before_label after_label cue reason before_explain after_explain before_brief after_brief".split())
        for s,name,rows in data:
            why=set()
            moved=set()
            for k,p,q in rows:
                tags=explain(name,k,p,q)
                why.update(tags)
                if p and q and normal(p["mark"])!=normal(q["mark"]):
                    moved.add((k[0][0],k[0][1]))
                if not q:
                    assert any(b and j[1]=="CopyBehavior" and p["explain"]==b["explain"] and
                               p["brief"]==p["fact"]["subject"]["name"]+" has a non-Copy type." and
                               b["brief"]==b["fact"]["subject"]["name"]+" has a non-Copy type." and
                               p["body"]==b["body"] for j,a,b in rows),(name,k)
                before,after=p or {},q or {}
                w.writerow([name,k[0][0],k[0][1],k[1],before.get("mark"),after.get("mark"),
                            before.get("arm"),after.get("arm"),label(before),label(after),
                            json.dumps(after.get("cue"),ensure_ascii=False,separators=(",",":")),
                            " / ".join(sorted(tags)),before.get("explain"),after.get("explain"),before.get("brief"),after.get("brief")])
                types[k[1]]+=1
            marks=items[s,name]
            assert why and not any(m["change"]=="removed" for m in marks),name
            counts[s,"programs"]+=1
            counts[s,"marks"]+=len(marks)
            table.writerow([s,name,len(marks),0,len(moved),*[sum(int(m[a]) for m in marks)
                         for a in ("old_hit","hit")]," / ".join(sorted(why))])
    print(dict(counts),dict(types),file=sys.stderr)
