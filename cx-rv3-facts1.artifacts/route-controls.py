"""Edit real rendered SVGs. Require a diagnostic on this exact element
and style, and none on its untouched control. Do not read the census."""
import html,json,os,re,shutil,subprocess as sp,sys,zlib
from pathlib import Path
from types import SimpleNamespace
sys.path.insert(0,"scripts")
import rv3_readback as rb

B=Path(os.environ["RUNDIR"])/"big"
source=Path("scripts/attachment-tests/routes")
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

exit_issue="condition at exit"
change("r2_label","a@L7:dot:exit_path_drop",exit_issue,
       "On each pass where i * j == 2, ","On this path, ")
change("r2_label","a@L7:dot:exit_path_drop",exit_issue,"i * j == 2","i * j == 1")
change("r2_label","b@L7:dot:exit_path_drop",exit_issue,"i * j == 2","(i * j == 2) is false")
change("r2_label","a@L8:call:pass_by_static_reference",exit_issue,"(i * j == 2) is false","i * j == 2")
change("r2_test","o@L3:dot:exit_path_drop",exit_issue,"o.is_none() is true","o.is_none() is false")
change("r2_test","o@L3:dot:exit_path_drop",exit_issue,"o.is_none()","o.is_some()")
change("r2_value","tmp@L9:dot:move",exit_issue,"i != 100","i == 100")
change("r2_value","tmp@L9:dot:move",exit_issue,"(i == n) is false","i == n")
change("r2_match","v>drop@L6:arrow:move","wildcard transfer path","In the _ arm","In the 0 arm")
change("r2_match","v@L6:dot:move","wildcard transfer path","In the _ arm","On this path")
temporary="(temporary_2)@L4:dot:acquire+temporary_drop"
for x,y in (("In the None arm","In the Some(y) arm"),("In the Some(y) arm","In the None arm"),
            ("Some(y)","Some(x)"),("In the Some(y) arm","On this path")):
    change("r2_pair",temporary,"distinct arm for loan end",x,y)
change("r2_break","tmp@L11:dot:owner_go_out_of_scope","scope on either break",
       "On either break","On this path")
change("r2_break","tmp@L11:dot:owner_go_out_of_scope","scope on either break",
       "i &amp;lt;= 100","i &amp;gt; 100")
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
    hit=next((x for x in d.issues if x["reached"] and (x["mark"],x["style"],x["issue"])==(mark,style,issue)),None)
    if hit:
        print("killed",label,stem,mark,issue,style,"hover",hit["reached"])
    else:
        errors.append((label,stem,issue,[x["issue"]for x in d.issues]))
print(len(jobs),"mutants",len(errors),"failures")
for e in errors:print("FAIL",e)
if errors:raise SystemExit(1)
