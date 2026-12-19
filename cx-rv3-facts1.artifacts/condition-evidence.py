"""Pair the worker's mutation strings with actual Rust decisions for CP58.
The audit map locates the edited sentence, the .rustc file verifies the
decision independently. No credit is awarded here."""
from observe_case import base,rb,Body,pointer_targets
from read import get
from rv3_inventory import loc
import runpy,sys,re,csv
from pathlib import Path

updates=runpy.run_path(str(Path(__file__).parent/"after-conditions.py"))["rows"]
if len(sys.argv)>3:
    updates.extend(Path(sys.argv[3]).read_text().splitlines())
out=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
out.writerow("unit control svg program body event mark operation source rustc_discriminant switch selected_edge old new wrong".split())
for edit in updates:
    group,x,y,old,wrong,file,owner,index,order=edit.split()
    root=base/sys.argv[1]
    path=root/(file+".rs.z")
    d=rb.Drawing(root,path)
    b=Body(d,d.bodies[int(owner)],list(pointer_targets(d)))
    b.prove()
    i=int(index)
    event=b.events[i]
    marks=[d.marks[b.conclusions[k][1][int(order)][0]] for k in b.reasons[i]]
    marks=[m for m in marks if all("When Rust matches "+old+", " in txt for txt in m.words)]
    assert marks,(edit,[b.conclusions[k] for k in b.reasons[i]])
    m=marks[0]
    before="In the "+old+" arm, "
    now="When Rust matches "+old+", "
    prev=get(base/sys.argv[2]/(file+".rs.z"))
    doc=get(path)
    candidates=[]
    for r in doc["audit"]["records"]:
        if r["body"]!=b.body or not r["explain"].startswith(now) or r["explain"] not in m.words[0]:
            continue
        if not r["cue"] or "Enum" not in r["cue"]:
            continue
        if not any(s["body"]==r["body"] and s["witness"]==r["witness"] and
                   s["fact"]==r["fact"] and s["explain"].startswith(before)
                   and s["cue"]==r["cue"] for s in prev["audit"]["records"]):
            continue
        candidates.append(r)
    assert candidates,(edit,m.words)
    selected=set()
    for r in candidates:
        k,z,to=map(int,re.fullmatch(r"bb(\d+)\[(\d+)\] -> bb(\d+)\[0\]",r["arm"]).groups())
        block=b.blocks[k]
        assert block["real"] and block["end"]==[k,z] and [to,0] in block["targets"] and to not in block["invalid"]
        op,=[j for j in b.defs[block["tested"]["local"]] if b.events[j]["place"]==block["tested"]]
        step=b.events[op]
        assert step["op"]=="Discriminant"
        tag,=[v for v in step["variants"] if dict(block["switch"]).get(v["tag"],block["otherwise"])==to]
        # The unmodified Split control also tries the invented Empty.
        # Check that explicitly and separately exercise the real Leaf.
        other=wrong
        if (old,wrong)==("Split","Empty"):
            assert {v["name"] for v in step["variants"]}=={"Split","Leaf"}
            other="Leaf"
        assert tag["name"]==old and any(v["name"]==other and
            dict(block["switch"]).get(v["tag"],block["otherwise"])!=to
            for v in step["variants"]),(edit,step["variants"])
        selected.add((k,z,to,op))
    (k,z,to,op),=selected
    st=b.events[op]
    src=d.source[slice(*b.site(op)["span"])].decode()
    split=b.blocks[k]
    text=f"{st['at']} {st['place']} = Discriminant({st['input']})"
    branch=f"bb{k}[{z}] switchInt {split['switch']} otherwise bb{split['otherwise']}"
    out.writerow([group,x,y,file+".rs",b.body,i,candidates[0]["mark"],f"{event['k']} {event['at']} -> {event.get('successor')}",src,text,branch,f"{old} -> bb{to}",before,now,"When Rust matches "+wrong+", "])
print("changed pairs",len(updates),file=sys.stderr)
