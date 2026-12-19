"""Replay the viewer on physical method input nodes with no producer log."""
from observe_case import *
from rv3_positions import inspect,mentions,position,constructed,saved
from read import get
from links.svg_replays import words,structural
from xml.sax.saxutils import escape
import json,re,shutil,subprocess,tempfile,zlib

steps=[]
viewer=Path("rustviz-lib/src/helpers.js")
rb.args.examples=Path(__file__).parent/"method-extra"

def replace_number(text, name):
    for regex in (position,constructed,saved):
        for m in regex.finditer(text):
            if (m[2] if regex==position else m[1]).split("::")[-1]!=name:
                continue
            if regex==position and not m[1]:
                return "receiver of "+m[2],"argument 1 of "+m[2]
            if regex==constructed and not m[3]:
                return m[0],m[0]+" as argument 2"
            n=m[1] if regex==position else m[3]
            return m[0],m[0].replace("rgument "+n,"rgument 9")

def setup(tag,file,name):
    folder=base/tag
    input=next(folder.rglob(file+"*.rs.z"))
    f=input.relative_to(folder)
    raw=get(input)
    d=rb.Drawing(folder,input)
    inspect(d)
    assert not d.issues and d.stats["checked method input"]
    svg=raw["timeline_panel"]
    def put(display,mark,style,edited):
        dst=root/"in"/str(len(steps))
        target=dst/f
        target.parent.mkdir(parents=True)
        target.write_bytes(zlib.compress(json.dumps(
            dict(code_panel=raw["code_panel"],timeline_panel=edited)).encode()))
        shutil.copyfile(input.with_suffix(".rustc"),target.with_suffix(".rustc"))
        steps.append((dst,f,display,mark,style))
    put("control",None,None,svg)
    tested=0
    for m in d.marks:
        if not m.hit or not any(a[0]==name for a in mentions(m,0)):
            continue
        key="(?:"+"|".join(map(re.escape,{m.id,escape(m.id)}))+")"
        node=re.compile(r'<[^<>]*\bdata-rv-id="'+key+r'"[^<>]*>')
        tag,=node.findall(svg)
        values=[re.search(k+r'="([^"]*)"',tag) for k in ("data-tooltip-text","data-tooltip-brief")]
        pair=[v and replace_number(v[1],name) for v in values]
        if not all(pair):
            # A shared hover may contain a different node's input.
            # Change each physical copy once, including both styles.
            assert not any(pair)
            continue
        tested+=1
        for style,(old,new) in enumerate(pair):
            assert old!=new
            put("number",m.id,style,node.sub(lambda x:words(style,old,new)(x[0]),svg))
        for kind in ("lane","row","role","column"):
            if kind=="column" and m.role=="arrow":
                def endpoint(x):
                    return re.sub(r'\bdata-rv-var="[^"]*"', 'data-rv-var="misplaced"', x[0])
                edited=node.sub(endpoint,svg)
            else:
                edited=node.sub(lambda x:structural(kind)(x[0]),svg)
            assert edited!=svg,(f,kind,m.id,tag[:124])
            put(kind,m.id,None,edited)
        if m.role=="arrow":
            def change(pos,new):
                attribute=("data-rv-var","data-rv-to")[pos]
                return re.sub(r'\b'+attribute+r'="[^"]*"',lambda _:attribute+'="'+escape(new)+'"',tag)
            def arrow(kind,edited):
                altered=node.sub(lambda x:edited,svg)
                assert altered!=svg,(f,kind,m.id)
                put(kind,m.id,None,altered)
            arrow("recipient",change(1,"misplaced"))
            symbols={e.get("data-rv-var") for e in d.panel.iter()
                     if e.get("data-rv-kind")=="header" and e.get("data-rv-var")}
            for i,side in enumerate(("source","destination")):
                for wrong in sorted(symbols-set(m.symbols)):
                    arrow("other "+side,change(i,wrong))
            if all(m.endpoints):
                swapped=change(0,m.symbols[1]).replace('data-rv-to="'+escape(m.symbols[1])+'"',
                                                       'data-rv-to="'+escape(m.symbols[0])+'"')
                arrow("reversed",swapped)
    assert tested,(tag,file,name)

with tempfile.TemporaryDirectory(dir=base,prefix="method-svg-") as temp:
    root=Path(temp)
    for fixture,method in [
        ("crfix2_twophase_multirow","insert"),("downgraded_ref_into_holder","insert"),
        ("iflet_call_value_borrow_row","trim"),("1632_extend_field_loan","extend"),
        ("1689_kept_field_loans","save"),("1732_stored_loan_kinds","store"),
        ("fsm_two_phase_vec_push_enum","push"),("cxrt1_p23_vec_splice","splice"),
        ("cxrt1_p21_scan_state","scan"),("cxrt1_p25_btree_split_append","insert"),
        ("struct_literal_moves_1143","push")]:
        setup(sys.argv[1],fixture,method)
    for fixture in ("call_form","positions"):
        setup(sys.argv[2],fixture,"insert")
    for fixture in ("arg_dispatch","arg_paren","arg_saved","arg_macro_in","arg_macro_receiver",
                    "arg_nested","arg_closures","arg_macro_out"):
        setup(sys.argv[3],fixture,{"arg_dispatch":"take","arg_saved":"add"}.get(fixture,"insert"))
    if len(sys.argv)>4:
        rb.args.generated=Path(__file__).parent/"stress57-extra"
        for f in ("macro_method57","braces_method57"):
            setup(sys.argv[4],f,"insert")
    subprocess.run(["node","scripts/rv3_hovers.mjs",viewer,root/"in",root/"view"],check=True)
    rb.args.view=root/"view"
    for p in list(rb.args.view.iterdir()):
        p.rename(p.with_name("hit-"+p.name))
    failed=0
    for dst,f,display,mark,style in steps:
        d=rb.Drawing(dst,dst/f)
        inspect(d)
        if display=="control":
            assert not d.issues and d.stats["checked method input"]
        else:
            caught=[x for x in d.issues if x["reached"] and x["mark"]==mark]
            if {x["style"] for x in caught}!=({style} if style!=None else {0,1}):
                failed+=1
                print("FAILED",f,display,mark,style,[x["issue"] for x in d.issues][:3])
                continue
        counts[display,style]+=1
    print(len(steps),failed,counts)
    assert not failed
