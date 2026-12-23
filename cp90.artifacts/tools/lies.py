import json,re,subprocess,sys,os
from pathlib import Path
sys.argv=["x"]; exec(open('cp90.artifacts/tools/cl.py').read().split("for a in sys.argv")[0])
L=[
("book/c10_01_largest_generic","number_list@L13-14:line:partial_privilege",['"how":"Shared"','"how":"Mutable"'],["borrowed immutably","borrowed mutably"]),
("book/c10_01_largest_generic","number_list@L13-14:line:partial_privilege",['"line":14','"line":15'],["Until L14","Until L15"]),
("book/c10_01_largest_generic","number_list@L12-13:line:full_privilege",['"NotMut":{','"CanChange":{"through":null,'],["number_list isn’t mut, so you can’t change it.","You can read and change it."]),
("book/c13_03_fnmut_counter","inc@L6-7:line:full_privilege_uninit",['"line":6','"line":5'],["and L6 borrows","and L5 borrows"]),
("book/c4_14_partial_move_field","p@L8-9:line:full_privilege_uninit",['{"field":0}]},"text":"p.name"','{"field":1}]},"text":"p.age"'],["p.name moved","p.age moved"]),
("book/c6_04_match_moves_string","opt@L5-6:branch_line:full_privilege",['"NotMut":{','"CanChange":{"through":null,'],["opt isn’t mut, so you can’t change it.","You can read and change it."]),
("book/c13_03_fnmut_counter","inc@L6:dot",['"how":"Mutable"','"how":"Shared"'],["the mutable borrow","the immutable borrow"]),
("book/c13_08_iter_mut","v@L3:dot:borrow",['{"Call":"iter_mut"},"how":"Mutable"','{"Call":"iter_mut"},"how":"Shared"'],["iter_mut borrows v mutably","iter_mut borrows v immutably"]),
("book/c4_06_nll_shared_then_mut","s@L4-5:line:partial_privilege",[',{"place":{"local":3,"projection":[]},"text":"r2","var":"r2"}',''],["by r1 and r2","by r1"]),
("book/c10_01_largest_generic","number_list@L13:dot:borrow",['{"For":[{"place":{"local":4,"projection":[]},"text":"result","var":"result"}]}','"OnlyHere"'],["immutably for result","immutably until it returns"]),
]
def find(x):
    if isinstance(x,dict):
        if "timeline_panel" in x: return x
        for v in x.values():
            r=find(v)
            if r: return r
    return None
good=[]
for prog,mark,d,w in L:
    P=page(prog); pg=find(P); c=claims(P,{}); said=json.dumps(c[mark],sort_keys=True,separators=(",",":"),ensure_ascii=False)
    ok=d[0] in said; c=dict(c); c[mark]=json.loads(said.replace(d[0],d[1])); svg=pg["timeline_panel"]
    i=svg.find('data-rv-id="%s"'%mark); a,z=svg[:i].rfind("<"),i+svg[i:].find(">"); ok2=w[0] in svg[a:z]
    svg=svg[:a]+svg[a:z].replace(w[0],w[1])+svg[z:]
    o=Path("/tmp/w9/lie"); o.mkdir(exist_ok=True); (o/(prog.replace("/","__")+".json")).write_text(json.dumps({"timeline_panel":svg,"claims":c}))
    st=o/"stops.tsv"; subprocess.run(["python3","scripts/text_truth.py","--gate","--pages",str(o),"--stops",str(st),"--jobs","2","rustviz-plugin/tests/%s.rs"%prog],capture_output=True,text=True)
    f=[l.split("\t") for l in st.read_text().splitlines()] if st.exists() else None
    print(ok,ok2,prog,mark,w[1],"->",f and [x[2]+": "+x[4][:80] for x in f])
json.dump(L,open("/tmp/w9/lies.json","w"),ensure_ascii=False)
