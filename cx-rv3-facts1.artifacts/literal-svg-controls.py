"""Edit real rendered SVGs. Require a diagnostic on this exact element
and style, and none on its untouched control. Do not read the census."""
import html,json,os,re,shutil,subprocess as sp,sys,zlib
from pathlib import Path
from types import SimpleNamespace
sys.path.insert(0,"scripts")
import rv3_readback as rb

B=Path(os.environ["RUNDIR"])/"big"
source=Path("scripts/attachment-tests/products")
root=B/sys.argv[1]
stage=B/sys.argv[2]
stage.mkdir(exist_ok=False)
viewer=Path("rustviz-lib/src/helpers.js")
rb.args=SimpleNamespace(view=stage/'view',work=B/'inspect',tests=Path('rustviz-plugin/tests'),
    combos=Path('.'),generated=source,examples=source,strokes_only=False)
rb.viewer=rb.digest(viewer.read_bytes())
rb.driver=rb.hashlib.sha256(Path('scripts/rv3_attachment_hir.rs').read_bytes()).digest()
rb.sysroot=sp.check_output(['rustc','--print','sysroot'],text=True).strip()

def setup(name,stem,mark,fn):
    f=root/'generated'/(stem+'.rs.z')
    raw=json.loads(zlib.decompress(f.read_bytes()))
    data={k:raw[k]for k in ("code_panel","timeline_panel")}
    if mark:
        svg=data["timeline_panel"]
        changed,n=re.subn(r'<[^<>]*\bdata-rv-id="'+re.escape(mark)+r'"[^<>]*>',lambda m:fn(m[0]),svg)
        assert n==1 and changed!=svg,(stem,mark)
        data["timeline_panel"]=changed
    target=stage/'in'/name/'generated'/f.name
    target.parent.mkdir(parents=True,exist_ok=True)
    target.write_bytes(zlib.compress(json.dumps(data).encode()))
    shutil.copyfile(f.with_suffix('.rustc'),target.with_suffix('.rustc'))

def read(name,stem):
    home=stage/'in'/name
    d=rb.Drawing(home,home/'generated'/(stem+'.rs.z'))
    d.audit()
    return d

jobs=[]
def add(stem,mark,issue,fn,style=None):
    clean=stem+"-clean"
    if not (stage/'in'/clean).exists():
        setup(clean,stem,None,None)
    label=str(len(jobs)).zfill(2)
    setup(label,stem,mark,fn)
    jobs.append((label,stem,mark,issue,style))
def change(stem,mark,issue,x,y):
    for style,key in enumerate(["data-tooltip-text","data-tooltip-brief"]):
        def edit(tag):
            def rewrite(attr):
                assert x in attr[0], (mark,x,attr[0])
                return attr[0].replace(x,y)
            return re.sub(r'\b'+key+r'="[^"]*"',rewrite,tag)
        add(stem,mark,issue,edit,style)

for stem,mark,old,new in [
    ("places","(temporary_3)@L10:dot:acquire+move","Field right","Field left"),
    ("places","record>(temporary_2)@L10:arrow:move","second field","first field"),
    ("places","(temporary_2)>c@L12:arrow:move","None arm","Some arm"),
    ("places","(temporary_3)@L10:dot:acquire+move","field right of the result","field left of the result"),
    ("places","x>(temporary)@L6:arrow:move","field left","field right"),
    ("places","x@L6:dot:move","field left","field right"),
    ("places","(temporary)@L6:dot:acquire+branch","Record","Other"),
    ("places","(temporary_2)>b@L11:arrow:move","Some arm","None arm"),
    ("places","(temporary_2)>b@L11:arrow:move","first field","second field"),
    ("places","(temporary_2)@L11:dot:move","Some arm","None arm"),
    ("places","(temporary_2)@L11:dot:move","whole temporary","whole binding"),
    ("places","(temporary_2)@L11:dot:move","first field","third field"),
    ("slots","a>(temporary)@L6:arrow:move","element 0","element 1"),
    ("slots","b@L6:dot:move","element 1","element 2"),
    ("slots","c>(temporary)@L6:arrow:move","from c","from a"),
    ("slots","(temporary)@L6:dot:acquire+temporary_drop","3 elements","4 elements"),
    ("slots","(temporary_2)>s@L10:arrow:move","second field","first field"),
    ("slots","y>(temporary_2)@L10:arrow:move","tuple","array"),
    ("arms","(temporary_2)@L5:dot:acquire+move","third field","second field"),
    ("arms","(temporary)>c@L8:arrow:move","third field","first field"),
]:
    change(stem,mark,"literal field",old,new)
sp.run(["node","scripts/rv3_hovers.mjs",viewer,stage/"in",stage/"view"],check=True)
for p in list((stage/'view').iterdir()):
    p.rename(p.with_name("hit-"+p.name))
errors=[]
for stem in sorted({row[1] for row in jobs}):
    good=read(stem+'-clean',stem)
    if good.issues or good.unread:
        errors.append((stem,"control",good.issues[:1],list(good.unread)[:1]))
for label,stem,mark,issue,style in jobs:
    d=read(label,stem)
    hit=next((x for x in d.issues if x.get("reached") and (x.get("mark"),x.get("style"),x["issue"])==(mark,style,issue)),None)
    if hit:
        print("killed",label,stem,mark,issue,style,"hover",hit["reached"])
    else:
        errors.append((label,stem,issue,[x["issue"]for x in d.issues]))
print(len(jobs),"mutants",len(errors),"failures")
for e in errors:print("FAIL",e)
if errors:raise SystemExit(1)
