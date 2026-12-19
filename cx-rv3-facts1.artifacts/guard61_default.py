"""Default guard placement. Check MIR on the exact repository sources.
Use V1 raw panels only. The change log also retains all site renumberings."""
from read import get,ET,Path,os,collections,html
import subprocess,re

cases = {
 "box_payload_whole_move_898": {
    18:["switchInt(copy ((*_29).1: i32)) -> [0: bb20, otherwise: bb19]"],
    19:["falseEdge -> [real: bb22, imaginary: bb21]"],
    20:["falseEdge -> [real: bb23, imaginary: bb19]"],
    22:["_48 = &(*_29);","switchInt(move _49) -> [0: bb29, otherwise: bb28]"],
    28:["_47 = move (*_29);"],29:["goto -> bb21;"],
 },
 "match_guard_let_chain": {
    9:["switchInt(copy _7) -> [0: bb11, otherwise: bb10]"],
    10:["falseEdge -> [real: bb13, imaginary: bb12]"],
    11:["falseEdge -> [real: bb14, imaginary: bb10]"],
    13:["_18 = &_2;","::deref(move _18) -> [return: bb17"],
    17:["::last(move _16) -> [return: bb18"],
    18:["_19 = discriminant(_15);","switchInt(move _19) -> [1: bb19, otherwise: bb24]"],
    19:["falseEdge -> [real: bb20, imaginary: bb24]"],
    20:["_22 = &_1;","_21 = &(*_22);","check(move _21) -> [return: bb21"],
 },
}

def compiler(stem,out):
    src=Path("rustviz-plugin/tests")/(stem+".rs")
    subprocess.run(["rustc","--edition=2024","--crate-type=lib","--emit=mir","-Awarnings",
                    "--out-dir",out,"-Zdump-mir=renumber","-Zdump-mir-exclude-pass-number",
                    "-Zdump-mir-dir="+str(out),src],check=True)
    d=(out/(stem+".main.renumber.0.mir")).read_text()
    for block,clauses in cases[stem].items():
        code=d.split("    bb"+str(block)+": {",1)[1].split("\n    }",1)[0]
        for clause in clauses:
            assert clause in code,(stem,block,clause)
            print(stem,"bb"+str(block),clause)

def check(stem,out,first,last):
    compiler(stem,out)
    a,b=get(first),get(last)
    assert a["height"]==b["height"] and a["code_panel"]==b["code_panel"],stem
    def index(d):
        all_marks=collections.Counter()
        idx={}
        for e in ET.fromstring(d["timeline_panel"]).iter():
            if tag:=e.get("data-rv-id"):
                all_marks[tag]+=1
                idx[tag,all_marks[tag]]=e
        return idx
    old,new=index(a),index(b)
    def mark(ix,key):
        e,=[n for (k,_),n in ix.items() if k.startswith(key)]
        return e
    rules={}
    moved={}
    if stem=="box_payload_whole_move_898":
        prefix="b2@L19:dot:"
        lent,ended,one=(mark(d,prefix+x) for d,x in [
            (old,"static_lend"),(old,"static_reacquire"),(new,"static_lend+static_reacquire+move")])
        assert len(old)==len(new)+1
        assert {x[0] for x in old.keys()-new.keys()}=={e.get("data-rv-id") for e in (lent,ended)}
        assert new.keys()-old.keys()=={(one.get("data-rv-id"),1)}
        assert [(e.get("cx"),e.get("cy")) for e in (lent,ended,one)]==[("710","605"),("760","605"),("760","605")]
        tokens=lambda e:e.get("data-rv-effect").split()
        # Both old nodes carried the same move token, though bb28
        # executes this single transfer of the box contents once.
        move="Move@bb28[6]/(*_29)"
        assert tokens(lent)==["Borrow@bb22[1]/loan8",move]
        assert tokens(ended)==["BorrowEnd@bb28[4]~bb28[5]/loan8",move]
        assert sorted(tokens(lent)+tokens(ended))==sorted(tokens(one)+[move])
        def clauses(e):
            txt=html.unescape(re.sub(r"<[^>]*>","",e.get("data-tooltip-text")))
            return [s.strip().removeprefix("On the x if x.1 == 1 path: ") for s in txt.split("•") if s.strip()]
        assert clauses(lent)+clauses(ended)==clauses(one)
        rules["b2@L19-20:branch_line:full_privilege"]=("exit","observed")
        print(stem,"borrow x710 -> x760 merged. One bb28[6] move instead of two copies of its token. Explanation parts retained.")
    else:
        assert old.keys()==new.keys()
        for name,x in [("s@b4_p1",70),("words",240)]:
            for kind,attr in [("dot:static_lend","cx"),("call:pass_by_static_reference","x")]:
                key=mark(old,name+"@L7:"+kind).get("data-rv-id")
                moved[key]=(attr,str(x),str(x+50))
        arrow="words>w@L7:arrow:static_borrow"
        def curve(data):
            p,=[x.get("d") for x in mark(data,arrow).iter() if x.get("d")]
            return p
        assert curve(old).startswith("M 245.25 275 ") and curve(old).replace("M 245.25 ","M 295.25 ")==curve(new)
        for row in [7,8]:
            rules[f"s@b4_p1@L{row}-{row+1}:branch_line:full_privilege"]=("observed","exit")
        print(stem,"both dots/calls right 50px. Verified arrow path change.",curve(old),curve(new))
    rules={k+s:pair for k,pair in rules.items() for s in ["","/side1","/side2"]}
    sites=collections.Counter()
    for key in old.keys()&new.keys():
        tag,num=key
        x,y=old[key],new[key]
        assert x.tag==y.tag
        for attr in x.attrib.keys()|y.attrib.keys():
            pair=x.get(attr),y.get(attr)
            if pair[0]==pair[1]:continue
            if attr in ["data-rv-to-site","data-rv-from-site","data-rv-site"]:
                sites[attr]+=1
            elif attr=="data-rv-rule":
                assert rules.pop(tag)==pair
            else:
                assert moved.pop(tag)==(attr,*pair),(tag,attr,pair)
    assert not rules and not moved,(rules,moved)
    print(stem,"indexed timeline elements",len(old),len(new),"other changed site attributes",dict(sites))
