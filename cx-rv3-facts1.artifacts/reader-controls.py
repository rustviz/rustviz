"""Negative controls through Chromium, without any producer sidecar.

Write an untouched pair and one mutation per subdirectory. Run the actual
viewer on both. A kill requires the expected diagnostic on the affected
target, not a lexical failure, an unrelated finding or a fixture assertion.
"""
from pathlib import Path
from types import SimpleNamespace
import argparse,html,json,shutil,os,re,sys,subprocess as sp,zlib
sys.path.insert(0,"scripts")
import rv3_readback as rb
import rv3_strokes as strokes

examples = {
    # issue, file, mark, text additions/replacements
    "N1": ("n1_lane","v@L9-10:branch_line:full_privilege/side1",
        "v may have been moved out on an earlier path, so you can’t read it here.",
        "v may have moved. No read here."),
    "N2": ("n2_fields","o@L5-6:line:full_privilege_uninit",
        "The second field of the Some part of o may have been moved out. You can’t use o as a whole.",
        "Possible move of the second field of the Some part of o. No whole use of o."),
    "N3-certainty": ("n3_nested","o@L5-6:line:full_privilege",
        "Part of o may have been moved out. You can’t use o as a whole. You can still read o.i.y and o.z.",
        "Possible partial move. No whole use of o. o.i.y and o.z still usable."),
    "N3-readable": ("n3_nested","o@L5-6:line:full_privilege",
        "o.i.x was moved out, so you can’t use o as a whole. You can still read o.z.",
        "o.i.x moved out. o.z still usable."),
    "N4": ("n4_column","p.n@L6:dot:owner_go_out_of_scope",
        "Rust drops p.a. p.b was moved out.", "Rust drops p.a. p.b was moved out."),
    "N5-binding": ("n5_exits","n@L17:dot:owner_go_out_of_scope",
        "When (k == 0) is false and k == 1, n goes out of scope. On paths that skipped the binding, execution leaves this scope without initializing n.",
        "When (k == 0) is false and k == 1, n leaves scope. On paths that skipped the binding, scope ends without initializing n."),
    "N5-line": ("n5_exits","n@L17:dot:owner_go_out_of_scope",
        "When (k == 0) is false and k == 1, n goes out of scope. On the return at L10 or L13, execution leaves this scope without initializing n.",
        "When (k == 0) is false and k == 1, n leaves scope. On the return at L10 or L13, scope ends without initializing n."),
    "N6": ("n6_shadow","s₂@L5:dot:staged_init",
        "When c is true, s₂ now holds a String moved from s. The value for s₂ comes from moving s.",
        "When c is true, s₂ gets a String moved from s. Move s for s₂."),
    "N7": ("n7_holder","s@L4-5:line:revoked_privilege",
        "s is mutably borrowed through mm. You can’t use s directly here.",
        "s is mutably borrowed through mm. No direct access."),
    "V1": ("a04_loop_break_value","v@L4:dot:mutable_lend+mutable_reacquire",
        "pop borrows v mutably. pop borrows v mutably (requires mut on v) until the call returns.",
        "pop borrows v mutably. pop borrows v mutably (requires mut on v) until the call returns."),
}
def on_shape(svg,id,fn):
    pattern=r'<[^<>]*\bdata-rv-id="'+re.escape(id)+r'"[^<>]*>'
    new,n=re.subn(pattern,lambda m:fn(m[0]),svg)
    assert n==1 and svg!=new,(n,id)
    return new

def mutate(tag,style,s):
    key=("data-tooltip-text","data-tooltip-brief")[style]
    target=re.compile(r'\b'+key+r'="([^"]*)"')
    assert target.search(tag), (key,tag[:170])
    return target.sub(lambda m:key+'="'+html.escape(html.escape(s))+'"',tag)

def prepare(label,file,svg,raw):
    target=stage/'in'/label/'generated'
    target.mkdir(parents=True,exist_ok=True)
    f=target/file.name
    obj={"code_panel":raw['code_panel'], "timeline_panel":svg}
    f.write_bytes(zlib.compress(json.dumps(obj).encode()))
    shutil.copyfile(file.with_suffix('.rustc'),f.with_suffix('.rustc'))

def exercise(name,stem,id,fun,expected,style=None,mode="text"):
    file=args.draw/"generated"/(stem+".rs.z")
    raw=json.loads(zlib.decompress(file.read_bytes()))
    svg=raw['timeline_panel']
    clean=stem+'-clean'
    if not (stage/'in'/clean).exists():
        prepare(clean,file,svg,raw)
    prepare(name,file,fun(svg,id),raw)
    jobs.append((name,clean,stem,id,expected,style,mode))

def inspect(name,stem,mode):
    root=stage/'in'/name
    d=rb.Drawing(root,root/'generated'/(stem+'.rs.z'))
    if mode=="paint":
        strokes.inspect(d,args.work)
    else:
        d.audit()
    return d

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('draw',type=Path)
p.add_argument('stage',type=Path)
p.add_argument('--work',type=Path,required=True)
p.add_argument('--viewer',type=Path,default=Path('rustviz-lib/src/helpers.js'))
args=p.parse_args()
stage=args.stage
stage.mkdir(parents=True,exist_ok=False)
rb.args=SimpleNamespace(view=stage/'view',work=args.work,tests=Path("rustviz-plugin/tests"),
    combos=Path("."),generated=Path("scripts/attachment-tests"),examples=Path("scripts/attachment-tests"),strokes_only=False)
rb.viewer=rb.digest(args.viewer.read_bytes())
rb.driver=rb.hashlib.sha256(Path('scripts/rv3_attachment_hir.rs').read_bytes()).digest()
rb.sysroot=sp.check_output(['rustc','--print','sysroot'],text=True).strip()
jobs=[]
for issue,(stem,id,*pair) in examples.items():
    for style,s in enumerate(pair):
        exercise(issue+("-brief" if style else "-explain"),stem,id,
                 lambda svg,k:on_shape(svg,k,lambda t:mutate(t,style,s)),issue,style)
# Exercise each arm diagnosis in both styles. Change *only* words on
# one live polygon. A lexical rejection by itself cannot kill a mutant.
for issue,mark,wrong in (
    ("wrong variant", "packet@L19-20:branch_line:full_privilege/side1",
        ("The Text part of packet was moved out, so you can’t use packet as a whole.",
         "The Text part of packet moved out. No whole use of packet.")),
    ("wrong variant field", "tree@L12-13:branch_line:full_privilege/side1",
        ("left in the Split variant of tree was moved out, so you can’t use tree as a whole.",
         "left in the Split variant of tree moved out. No whole use of tree.")),
    ("variant certainty", "packet@L18-19:branch_line:full_privilege_uninit/side1",
        ("The Text part of packet may have been moved out. You can’t use packet as a whole.",
         "Possible move of the Text part of packet. No whole use of packet."))):
    for style,s in enumerate(wrong):
        exercise(issue.replace(" ","-")+("-brief" if style else "-explain"),"variant_arms",mark,
                 lambda svg,k:on_shape(svg,k,lambda t:mutate(t,style,s)),issue,style,mode="paint")
exercise("stroke-paint","n1_lane",examples["N1"][1],
        lambda svg,k:on_shape(svg,k,lambda t:t.replace("stroke-dasharray: none","stroke-dasharray: 4 4")),"paint",mode="paint")

def uninit(svg,k):
    def flip(t):
        return t.replace('full_privilege','full_privilege_uninit').replace('stroke-dasharray: none','stroke-dasharray: 4 4')
    # Change every side of the same stroke and its state. The words stay correct.
    for end in ["/side1","/side2",""]:
        svg=on_shape(svg,k.removesuffix("/side1")+end,flip)
    return svg
exercise("stroke-state","n1_lane",examples["N1"][1],uninit,"cut exit",mode="paint")
sp.run(["node","scripts/rv3_hovers.mjs",args.viewer,stage/'in',stage/'view'],check=True)
for path in sorted((stage/'view').iterdir()):
    path.rename(path.with_name("hit-"+path.name))
failed=[]
for name,clean,stem,id,issue,style,mode in jobs:
    matches=lambda d:[x for x in d.issues if x["issue"]==issue and x["mark"].split(':')[0]==id.split(':')[0]
                        and x.get("style") in (style,None)]
    orig=inspect(clean,stem,mode)
    altered=inspect(name,stem,mode)
    bad=matches(altered)
    if matches(orig) or not bad:
        print("FAIL",name,[x["issue"] for x in matches(orig)],[x['issue'] for x in altered.issues][:10])
        failed.append(name)
    else:
        print("killed",name,bad[0]['mark'],str(bad[0]["why"])[:136])
print("killed",len(jobs)-len(failed),"of",len(jobs))
if failed:raise SystemExit(1)
