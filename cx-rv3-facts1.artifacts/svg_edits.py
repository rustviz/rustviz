"""Edit real rendered SVGs. Require a diagnostic on this exact element
and style, and none on its untouched control. Do not read the census."""
import html,json,os,re,shutil,subprocess as sp,sys,zlib
from pathlib import Path
from types import SimpleNamespace
sys.path.insert(0,"scripts")
import rv3_readback as rb

B=Path(os.environ["RUNDIR"])/"big"
source=Path('rustviz-plugin/tests')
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
    f=root/(stem+'.rs.z')
    raw=json.loads(zlib.decompress(f.read_bytes()))
    data={k:raw[k]for k in ("code_panel","timeline_panel")}
    if mark:
        svg=data["timeline_panel"]
        changed,n=re.subn(r'<[^<>]*\bdata-rv-id="'+re.escape(mark)+r'"[^<>]*>',lambda m:fn(m[0]),svg)
        assert n==1 and changed!=svg,(stem,mark)
        data["timeline_panel"]=changed
    target=stage/'in'/name/(stem+'.rs.z')
    target.parent.mkdir(parents=True,exist_ok=True)
    target.write_bytes(zlib.compress(json.dumps(data).encode()))
    shutil.copyfile(f.with_suffix('.rustc'),target.with_suffix('.rustc'))

def read(name,stem):
    home=stage/'in'/name
    d=rb.Drawing(home,home/(stem+'.rs.z'))
    d.audit()
    return d

jobs=[]
def add(stem,mark,issue,fn,style=None):
    clean=stem.replace("/","_")+"-clean"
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

def run():
    sp.run(["node","scripts/rv3_hovers.mjs",viewer,stage/"in",stage/"view"],check=True)
    for p in list((stage/'view').iterdir()):
        p.rename(p.with_name("hit-"+p.name))
    errors=[]
    for stem in sorted({row[1] for row in jobs}):
        good=read(stem.replace('/','_')+'-clean',stem)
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
