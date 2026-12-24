"""Did the inserted operation require a different sort of capture?

Repeat each changed question alone. Check the type of the exact field
in the original closure and in the insertion. For controls use a shared
read of the same field and a copy at every indicated point.
"""
from pathlib import Path
from collections import Counter
import json, os, re, sys, subprocess

old, new = map(Path,sys.argv[1:3])
operations = {"mut":"__mutb(&mut {});", "assign":"{} = __mk();", "read":"__read(&{});", "move":"__take({});"}
helpers = """fn __read<T: ?Sized>(_: &T) {}
fn __mutb<T: ?Sized>(_: &mut T) {}
fn __take<T>(_: T) {}
fn __mk<T>() -> T { loop {} }"""


def questions(root):
    result=set()
    for line in open(root/"exact.jsonl"):
        what,why,prog,row,label,op,result_code,_,body,*rest=json.loads(line)
        if what!="state" or why in ("different body","different declaration"):
            continue
        result.add((prog,row,label,body,op,result_code))
    return result


def measure(file,row,field,op):
    lines=Path(file).read_text().splitlines()
    if op:
        lines[row-1]=operations[op].format(field)+" "+lines[row-1]
    rustc=Path(os.environ["TC"])/"bin"/"rustc"
    text="\n".join(lines)+"\n"+helpers+"\n"
    result=subprocess.run([rustc,"-","--edition=2024","--crate-type=lib","--emit=mir",
                           "-Zmir-opt-level=0","-Awarnings","-o","-"],
                          text=True,input=text,capture_output=True,timeout=60)
    assert result.returncode==0,result.stderr
    token=field.replace(".","__")
    matches=[line.strip() for line in result.stdout.splitlines() if "debug "+token+" =>" in line]
    assert len(matches)==1,(file,field,matches)
    capture=matches[0]
    return dict(debug=capture,mutable="&mut u32" in capture,shared="&u32" in capture)


if __name__=="__main__":
    changes=sorted(questions(new)-questions(old))
    records=[]
    for file,row,name,body,op,answer in changes:
        assert answer=="accepted" and op in ("mut","assign")
        base=measure(file,row,name,None)
        changed=measure(file,row,name,op)
        controls=[measure(file,row,name,s)for s in ("read","move")]
        records.append(dict(file=file,row=row,field=name,body=body,op=op,
                            before=base,after=changed,controls=controls))
    (new/"capture-changes.json").write_text(json.dumps(records,indent=2)+"\n")
    print(new.name,"changed probes",len(records),Counter(
        (r["before"]["shared"],r["after"]["mutable"],sum(c["shared"] for c in r["controls"])) for r in records))
