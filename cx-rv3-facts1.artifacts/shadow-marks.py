"""Which capture names in the SVG can be traced to their exact declaration?"""
from observe_case import *
from rv3_closure_moves import fields
from rv3_contact import column
from read import files, get
import csv, re


def examine(tag):
    for path in files("hit-"+tag):
        name=path.relative_to(base/("hit-"+tag))
        counts["files"]+=1
        if not any("the captured " in w for _,row in get(path)["list"] for w in row["words"]):
            continue
        d=rb.Drawing(base/tag,base/tag/name)
        ts=list(pointer_targets(d))
        options=[]
        for raw in d.bodies.values():
            if raw["kind"]!="Closure":continue
            b=Body(d,raw,ts)
            for f in fields(b):
                options.append((b.body,f))
        for t in ts:
            m=t.m
            for style,seq in enumerate(t.words):
                for head,words in seq:
                    for match in re.finditer(r"\bthe captured (\**\w+(?:\.\w+)*)",words,re.I):
                        counts["all"]+=1
                        if not head.startswith("Inside the closure, "):
                            counts["outside"]+=1
                            continue
                        name_in_text=match[1]
                        ok=[(n,f) for n,f in options if f.binding==m.binding and
                            d.chosen.get(m.handle)==m.binding and column(f.outer,f.binding.local,m,field=True)]
                        verdict=("unresolved" if not ok else "correct" if m.column==name_in_text else "different")
                        counts[verdict]+=1
                        out.writerow([tag,name,t.target,m.role,style,m.column,name_in_text,verdict,
                                      ";".join(str((n,f.binding.body,f.binding.local,f.binding.start,f.binding.stop)) for n,f in ok),
                                      head+words])


out=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
out.writerow("suite file mark role style column name verdict bindings clause".split())
for name in sys.argv[1:]:
    for prefix in ("","examples-","generated-"):examine(prefix+name)
print(counts,file=sys.stderr)
