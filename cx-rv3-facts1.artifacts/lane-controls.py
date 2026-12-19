"""Edit real rendered SVGs. Require a diagnostic on this exact element
and style, and none on its untouched control. Do not read the census."""
import html,json,os,re,shutil,subprocess as sp,sys,zlib
from pathlib import Path
from types import SimpleNamespace
sys.path.insert(0,"scripts")
import rv3_readback as rb
import rv3_lane_fields as lanes

B=Path(os.environ["RUNDIR"])/"big"
source=Path("scripts/attachment-tests/review29")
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
def pair(stem,mark,issue,explain,brief):
    for style,text in enumerate((explain,brief)):
        key=("data-tooltip-text","data-tooltip-brief")[style]
        add(stem,mark,issue,lambda t:re.sub(r'\b'+key+r'="[^"]*"',key+'="'+html.escape(html.escape(text))+'"',t),style)

m='p@L6-7:branch_line:full_privilege'
pair("r0",m,"moved field readable",
     "p.a may have been moved out. You can’t use p as a whole.",
     "Possible move of p.a. No whole use of p.")
pair("r0_two",m,"readable field missing",
     "p.a may have been moved out. You can’t use p as a whole. You can still read p.b.",
     "Possible move of p.a. No whole use of p. p.b still usable.")
pair("r0_tuple","t@L6-7:branch_line:full_privilege","moved field readable",
     "t.0 was moved out, so you can’t use t as a whole.", "t.0 moved out. No whole use of t.")
pair("r0_whole","p@L5-6:branch_line:full_privilege","moved field readable",
     "p.b was moved out, so you can’t use p as a whole.", "p.b moved out. No whole use of p.")
pair("r0_enum","e@L4-5:branch_line:full_privilege_uninit","field from another arm",
     "The second field of A(…) in e may have been moved out. You can’t use e as a whole.",
     "Possible move of the second field of A(…) in e. No whole use of e.")
pair("r0_enum","e@L6-7:line:full_privilege_uninit","missing variant field at merge",
     "The first field of A(…) in e may have been moved out. You can’t use e as a whole.",
     "Possible move of the first field of A(…) in e. No whole use of e.")
for stem,line in [("r1","7-8"),("r1_short","5-6")]:
    pair(stem,"o@L"+line+":branch_line:full_privilege_uninit","unexplained restriction",
         "This line tracks o in the 1 arm.","This line tracks o in the 1 arm.")
pair("r3","p@L8-9:line:full_privilege","moved field not named",
     "p.b may have been moved out. You can’t use p as a whole. You can still read p.c.",
     "Possible move of p.b. No whole use of p. p.c still usable.")
pair("r3_variant","s@L10-11:line:full_privilege_uninit","missing variant at merge",
     "label in the Square variant of s may have been moved out. You can’t use s as a whole.",
     "Possible move of label in the Square variant of s. No whole use of s.")
# Either the handle alone or the entire lane can be wrong.
add("r0",m,"different arm in stroke handle",lambda t:t.replace(";g=23.1;",";g=23.0;"))
add("r0",m,"moved field readable",lambda t:t.replace(";g=23.1;",";g=23.0;")
    .replace('data-rv-leg="23.1"','data-rv-leg="23.0"'),0)
pair("r0","p@L7-8:branch_line:full_privilege","whole still readable",
     "p.a may have been moved out. You can’t use p as a whole.",
     "Possible move of p.a. No whole use of p.")
pair("r0",m,"hedged arm move",
     "p.b may have been moved out. You can’t use p as a whole. You can still read p.a.",
     "Possible move of p.b. No whole use of p. p.a still usable.")
pair("r3","p@L8-9:line:full_privilege","alternative moves stated together",
     "p.a and p.b may have been moved out. You can’t use p as a whole. You can still read p.c.",
     "Possible move of p.a and p.b. No whole use of p. p.c still usable.")
pair("r3_variant","s@L10-11:line:full_privilege_uninit","unknown moved variant field",
     "side in the Square variant of s or the Circle part of s may have been moved out.",
     "Possible move of side in the Square variant of s or the Circle part of s.")

sp.run(["node","scripts/rv3_hovers.mjs",viewer,stage/"in",stage/"view"],check=True)
for p in list((stage/'view').iterdir()):
    p.rename(p.with_name("hit-"+p.name))
errors=[]
with (stage/"probes.tsv").open('w') as out:
    def probe(d,m,leg,name,got,taken):
        print(d.name,m.id,m.line,m.lane,*[m.binding.body,m.binding.local,m.binding.start],
              name,got,taken,*m.words,sep="\t",file=out)
    for stem in sorted({row[1] for row in jobs}):
        good=read(stem+'-clean',stem)
        if good.issues or good.unread:
            errors.append((stem,"control",good.issues[:1],list(good.unread)[:1]))
        lanes.inspect(good,probe)
for label,stem,mark,issue,style in jobs:
    d=read(label,stem)
    hit=next((x for x in d.issues if (x["mark"],x["style"],x["issue"])==(mark,style,issue)),None)
    if hit:
        print("killed",label,stem,mark,issue,style,"hover",hit["reached"])
    else:
        errors.append((label,stem,issue,[x["issue"]for x in d.issues]))
print(len(jobs),"mutants",len(errors),"failures")
for e in errors:print("FAIL",e)
if errors:raise SystemExit(1)
