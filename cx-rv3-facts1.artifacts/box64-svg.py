"""Edit only the visible allocation or ownership words. Keep producer proofs untouched."""
import json,re,shutil,subprocess,sys,tempfile,zlib
from pathlib import Path
from xml.sax.saxutils import escape
from observe_case import rb,base,only,Body,pointer_targets,Counter
from rv3_box_layout import inspect
from links.svg_replays import structural,words

cases=[
    ("box_zst_drop_1608","b@L9-10:branch_line:full_privilege#2/side1",True,None),
    ("box_zst_drop_1608","b@L10-11:line:full_privilege",True,None),
    ("box_zst_drop_1608","old@L15-16:line:full_privilege",True,None),
    ("box_zst_drop_1608","pending@L24-25:branch_line:full_privilege#2/side2",True,None),
    ("box_zst_drop_1608","pending@L25-26:line:full_privilege",True,None),
    ("rv3_owner_lines_1852","b@b16_p2@L58-61:line:full_privilege",True,None),
    ("rv3_owner_lines_1852","b@b16_p2@L61:dot:owner_go_out_of_scope",True,(16,16)),
    ("box_contents_move_string","b@L3-5:line:full_privilege",False,None),
    ("box_contents_move_string","b@L5:dot:owner_go_out_of_scope",False,(3,50)),
    ("box_payload_whole_move_898","b1@L12-13:branch_line:full_privilege",False,None),
    ("box_contents_maybe_moved_join_921","e@L20-25:line:full_privilege",False,None)]
move=(("you still own the Box.", "You still own the Box."),
      ("it still owns its allocation.", "Allocation still owned."))
drop=(("The contents of b aren’t dropped.","No drop of b’s contents."),
      ("Rust frees the Box allocation for b without dropping its contents.","Only the Box allocation for b is freed."))


def variants(old,mark,zst,is_drop):
    yield "control",old
    def edit(fn,svg=old):
        key="(?:"+"|".join(map(re.escape,{mark,escape(mark)}))+")"
        altered,n=re.subn(r'<[^<>]*\bdata-rv-id="'+key+r'"[^<>]*>',lambda m:fn(m[0]),svg)
        assert n==1 and altered!=svg
        return altered
    positive,negative=drop if is_drop else move
    if not zst:
        positive,negative=negative,positive
    for styles in [(0,),(1,),(0,1)]:
        altered=old
        for j in styles:
            altered=edit(words(j,positive[j],negative[j]),altered)
        yield "claim "+str(styles),altered
    if not is_drop and any(x in mark for x in ["@L9-10:", "@L10-11:"]):
        before,after=("were","may have been") if "@L9-10:" in mark else ("may have been","were")
        for j in (0,1):
            yield "modality "+str(j),edit(words(j,before,after))
    if is_drop:
        for change in ("column","source","role"):
            yield change,edit(structural(change))


with tempfile.TemporaryDirectory(prefix="layout-",dir=base)as tmp:
    root=Path(tmp)
    jobs=[]
    for name,mark,zst,site in cases:
        f=base/sys.argv[1]/(name+".rs.z")
        doc=json.loads(zlib.decompress(f.read_bytes()))
        for change,svg in variants(doc["timeline_panel"],mark,zst,bool(site)):
            folder=root/"in"/str(len(jobs))
            out=folder/(name+".rs.z")
            out.parent.mkdir(parents=True)
            out.write_bytes(zlib.compress(json.dumps(dict(code_panel=doc["code_panel"],timeline_panel=svg)).encode()))
            shutil.copyfile(f.with_suffix(".rustc"),out.with_suffix(".rustc"))
            jobs.append((folder,out,mark,site,change))
    rb.args.view=root/"view"
    subprocess.run(["node","scripts/rv3_hovers.mjs","rustviz-lib/src/helpers.js",root/"in",rb.args.view],check=True)
    for p in list(rb.args.view.iterdir()):
        p.rename(p.with_name("hit-"+p.name))
    outcomes=Counter()
    for folder,out,mark,site,change in jobs:
        d=rb.Drawing(folder,out)
        m=only(t for t in d.marks if t.id==mark)
        assert m and m.hit,(out,mark,change)
        inspect(d)
        flags=[t["mark"]for t in d.issues if t["issue"]=="Box layout"]
        assert flags==([] if change=="control" else [mark]),(out,mark,change,d.issues)
        if site:
            owner,i=site
            b=Body(d,d.bodies[owner],list(pointer_targets(d)))
            b.prove()
            assert bool(b.reasons[i])==(change=="control"),(out,mark,change,b.reasons[i])
        outcomes[change]+=1
        print(out.name,mark,change,m.hit,flags)
    print("SVG trials",len(jobs),dict(outcomes))
