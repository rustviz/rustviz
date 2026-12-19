"""Edit real rendered SVGs. Require a diagnostic on this exact element
and style, and none on its untouched control. Do not read the census."""
import html,json,os,re,shutil,subprocess as sp,sys,zlib
from pathlib import Path
from types import SimpleNamespace
sys.path.insert(0,"scripts")
import rv3_readback as rb

B=Path(os.environ["RUNDIR"])/"big"
source=Path("scripts/attachment-tests/statics")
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

issue="static access"
for stem,mark,old,new in [
    ("same_line","A@L6:note","static A","static B"),
    ("same_line","B@L6:note","static B","static A"),
    ("same_line","C@L7:note","static C.","static A."),
    ("same_line","A@L8:note","Another","First"),
    ("shadow","ITEM@L10:note","two::ITEM","one::ITEM"),
    ("stores","LOG@L5:note","from v","from OTHER"),
    ("stores","LOG@L5:note","dropped","kept"),
    ("stores","OTHER@L6:note","static OTHER","static LOG"),
    ("update","len>n@L9:arrow:copy","borrows the static WORDS","borrows the static COUNT"),
    ("update","len>n@L9:arrow:copy","len borrows","iter borrows"),
    ("update","iter>@L10:fn:call","immutably.","mutably."),
    ("update","COUNT@L4:note","static COUNT","static WORDS"),
    ("paths","SCORE@L5:note","flag is true","flag is false"),
    ("paths","SCORE@L7:note","else branch","if branch"),
    ("paths","iter>it@L9:arrow:move","PRIMES","SCORE"),
    ("paths","len>caller@L11:arrow:copy","len borrows","iter borrows"),
    ("fields","CURRENT@L5:note","CURRENT.value","CURRENT.name"),
    ("fields","TEXT@L6:note","TEXT.name","TEXT.value"),
    ("fields","TEXT@L6:note","the value behind TEXT.name","the static TEXT"),
    ("borrow","HITS@L7:note","immutably","mutably"),
]:
    change(stem,mark,issue,old,new)
for old,new in [('data-rv-line="4"','data-rv-line="5"'),
                ('data-rv-var="COUNT"','data-rv-var="WORDS"'),
                ('y="190"','y="220"')]:
    add("update","COUNT@L4:note",issue,lambda tag:tag.replace(old,new),0)
for stem,mark,old,new in [
    ("receiver","cfg>(temporary)@L4:arrow:move","name field","desc field"),
    ("receiver","cfg>(temporary)@L4:arrow:move","len borrows","clear borrows"),
    ("receiver","cfg>(temporary_2)@L5:arrow:move","desc field","name field"),
    ("receiver","cfg>(temporary_3)@L6:arrow:move","name field","desc field"),
    ("receiver","cfg>(temporary_4)@L6:arrow:move","desc field","name field"),
    ("field_methods","joined>(temporary_2)@L6:arrow:move","field data","field text"),
    ("field_methods","joined>(temporary_2)@L6:arrow:move","first field","second field"),
    ("field_methods","joined>(temporary_3)@L7:arrow:move","second field","first field"),
    ("field_methods","pair>(temporary_4)@L8:arrow:move","pop borrows","remove borrows"),
    ("field_methods","pair>(temporary_5)@L9:arrow:move","mutably","immutably"),
]:
    change(stem,mark,"field receiver",old,new)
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
