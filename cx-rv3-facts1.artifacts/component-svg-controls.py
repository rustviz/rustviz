"""Mutate individual pointer-reachable SVG marks in just one style.
Use only the two panels, a new viewer run and rustc's independent cuts.
Run after the full build and cuts pass, with BUILD and an unused stage.
"""
import svg_edits as s
from svg_edits import add, change, rb, re, sp, stage, viewer, B, Path, sys
from collections import Counter
rb.args.combos=Path(s.os.environ["RUNDIR"])/"dirs/task/ref/combos/programs"
rb.args.generated=B/"generated"

def change_one(stem,mark,issue,both):
    for style,(x,y) in enumerate(both):
        attr=["data-tooltip-text","data-tooltip-brief"][style]
        def update(tag):
            def edit(m):
                assert x in m[0],(stem,mark,x,m[0])
                return m[0].replace(x,y)
            return re.sub(r'\b'+attr+r'="[^"]*"',edit,tag)
        add(stem,mark,issue,update,style)

owner="rv3_owner_lines_1852"
second="b@b9_p0@L27-28:branch_line:full_privilege"
first="b@b9_p0@L26-27:branch_line:full_privilege"
change(owner,first,"moved component readable","b.1","b.0")
for suffix in ("","/bevel1","#2/side2"):
    change(owner,second+suffix,"missing certain component","b.1","b.9")
change_one(owner,second,"unnamed certain component",[
    ("b.0 and b.1 were moved out.","Part of b may have been moved out."),
    ("b.0 and b.1 moved out.","Possible partial move of b.")])
change_one(owner,second,"hedged certain component",[
    ("were moved out","may have been moved out"),
    ("moved out","may have been moved out")])
change("known_bugs/1711_struct_inner_move_chain","r@L13-15:line:full_privilege",
       "missing certain component","r.pair[0]","r.pair[2]")
change("known_bugs/1711_struct_inner_moves","p@b9_p1@L14-15:branch_line:full_privilege",
       "moved component readable","p.z","p.a[0]")
change("box_payload_whole_move_898","b1@L13-14:branch_line:full_privilege/bevel2",
       "missing certain component","b1","b2")
one="t@L3-5:branch_line:full_privilege_uninit"
source="or_pattern_if_let_different_values_else"
for suffix in ("","/side1","/bevel1"):
    change(source,one+suffix,"missing definite alternative"," or "," and ")
change(source,one,"missing definite alternative","t.1","t.2")
change_one(source,one,"missing definite alternative",[
    (" was moved out"," may have been moved out"),
    (" moved out"," may have been moved out")])
change("combos/or_pat_inside_let_chain","a@L3-5:branch_line:full_privilege_uninit/bevel1",
       "missing definite alternative","a.1","a.0")
for old,new in [("is true","is false"),("r.is_empty()","s.is_empty()")]:
    change("edition2024/progen_1906_2711_remaining_05","b@L10-12:branch_line:full_privilege",
           "wrong block exit condition",old,new)

s.root=B/("generated-"+sys.argv[1])
packet="generated/seed97001_000002"
text="packet@L19-20:branch_line:full_privilege"
pair="packet@L20-21:branch_line:full_privilege"
change(packet,text,"wrong variant","Text","Pair")
change(packet,pair,"wrong variant field","first field","second field")
change_one(packet,pair,"variant certainty",[
    (" was moved out"," may have been moved out"),
    (" moved out"," may have been moved out")])
change("generated/seed97001_001513","b@L44-45:line:full_privilege",
       "wrong block exit condition","is false","is true")
change_one("generated/seed97001_001860","b@L25-26:branch_line:full_privilege#3/side1",
       "missing certain component",[("of b were","of c were"),("of b.","of c.")])
change_one("generated/seed97001_001860","b@L21-22:branch_line:full_privilege",
       "missing certain component",[("of b were","of d were"),("of b.","of d.")])

sp.run(["node","scripts/rv3_hovers.mjs",viewer,stage/"in",stage/"view"],check=True)
for p in list((stage/'view').iterdir()):
    p.rename(p.with_name("hit-"+p.name))
def signature(x):
    return x["mark"],x.get("style"),x["issue"]
old={}
errors=[]
for stem in sorted({row[1] for row in s.jobs}):
    label=stem.replace('/','_')+'-clean'
    rb.args.strokes_only=False
    clean=s.read(label,stem)
    if clean.issues or clean.unread:
        errors.append((stem,"face control",clean.issues[:1],list(clean.unread)[:1]))
    rb.args.strokes_only=True
    control=s.read(label,stem)
    old[stem]=Counter(map(signature,control.issues))
    # Preserve every unrelated pre-existing paint/cut diagnostic on these
    # figures. A component check on an unedited control must never fire.
    for key in old[stem]:
        print("original",stem,key)
        if not (key[-1].startswith("cut ") or key[-1]=="no definition"):
            errors.append((stem,"stroke control",key))
for label,stem,mark,issue,style in s.jobs:
    d=s.read(label,stem)
    hit=next((x for x in d.issues if x["reached"] and signature(x)==(mark,style,issue)),None)
    if not hit or old[stem]-Counter(map(signature,d.issues)):
        errors.append((label,stem,issue,[signature(x) for x in d.issues]))
    else:
        print("killed",label,stem,mark,issue,style,hit["why"])
print(len(old),"originals",len(s.jobs),"mutants",len(errors),"failures")
for e in errors:print("FAIL",e)
if errors:raise SystemExit(1)
