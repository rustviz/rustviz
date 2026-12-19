"""Change only public SVG attributes or words. Dispatch the viewer
again before reconstructing iteration conditions and assignment paths."""
from pass_cases import *
from links.svg_replays import words, structural
from read import get
from xml.sax.saxutils import escape
import html,json,re,shutil,subprocess,tempfile,zlib

viewer=Path("rustviz-lib/src/helpers.js")
jobs=[]


def prepare(source,d,m,head,wrong):
    raw=get(source)
    svg=raw["timeline_panel"]
    key="(?:"+"|".join(map(re.escape,{m.id,escape(m.id)}))+")"
    node=re.compile(r'<[^<>]*\bdata-rv-id="'+key+r'"[^<>]*>')
    part,=node.findall(svg)
    def edit(label,fn=None,style=None):
        altered=svg
        if fn:
            changed=fn(part)
            assert changed!=part,(m.id,label)
            altered=node.sub(lambda match:changed,svg)
        root=scratch/"in"/str(len(jobs))
        f=root/source.relative_to(base/source.relative_to(base).parts[0])
        f.parent.mkdir(parents=True)
        f.write_bytes(zlib.compress(json.dumps(dict(code_panel=raw["code_panel"],timeline_panel=altered)).encode()))
        shutil.copyfile(source.with_suffix(".rustc"),f.with_suffix(".rustc"))
        jobs.append((root,f,m.id,label,style,totals(d),
                     {tuple(r) for r in d.receipts if r[0]==m.id and r[2]==head}))
    edit("control")
    for replacement in wrong:
        for style in [0,1,None]:
            def damage(tag):
                for k in range(2):
                    if style is None or style==k:
                        tag=words(k,escape(html.escape(head)),escape(html.escape(replacement)))(tag)
                return tag
            edit("word",damage,style)
    for name in ("row","role","lane","source","hidden"):
        edit(name,structural(name))
    edit("destination",structural("destination")) if m.role=="arrow" else edit("column",structural("column"))
    if m.lane and (m.id in d.tips or m.id in d.stroke_lanes):
        edit("no-lane",structural("no-lane"))
        if m.lane.endswith(".1") and "g="+m.lane+";" in part:
            edit("swap real lanes",lambda s:s.replace("g="+m.lane+";","g="+m.lane[:-1]+"0;"))


with tempfile.TemporaryDirectory(dir=base,prefix="pass-svg-") as folder:
    scratch=Path(folder)
    for f,d,i,head,wrong in cases(sys.argv[1:]):
        prepare(f,d,d.marks[i],head,wrong)
    subprocess.run(["node","scripts/rv3_hovers.mjs",viewer,scratch/"in",scratch/"view"],check=True)
    rb.args.view=scratch/"view"
    for entry in list(rb.args.view.iterdir()):
        entry.rename(entry.with_name("hit-"+entry.name))
    errors=[]
    for root,f,key,label,style,expected,receipts in jobs:
        source_for(f)
        d=rb.Drawing(root,f)
        inspect(d)
        seen={x["style"] for x in d.issues}
        lost=bool(receipts-set(d.receipts))
        named={x["style"] for x in d.issues if x["mark"]==key}
        if label=="control":
            good=not seen and totals(d)==expected and any(expected) and not lost
        elif label=="word":
            good=style in seen if style is not None else seen.issuperset((0,1))
        elif label=="hidden":
            good=lost and not any(m.id==key and m.hit for m in d.marks)
        else:
            good=lost or named.issuperset((0,1))
        if not good:
            errors.append((d.name,key,label,style,seen,expected,totals(d)))
        counts[label,style]+=1
    print(len(jobs),len(errors),dict(counts))
    for e in errors:print("FAILED",e)
    assert not errors
