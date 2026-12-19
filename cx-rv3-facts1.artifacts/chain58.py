"""Two failure exits of one let chain share an end dot. Test the
later exit when only the first or a corrupted second heading remains."""
from observe_case import Trial,summary
from rv3_link_branch_ends import branch_ends
from rv3_end_origins import at_edge
from rv3_paths import outcomes

names=[("geometry_1907/rv3_1907_1127_30_arrow_along_leg",5,49),
       ("geometry_1907/rv3_1907_1127_42_arrow_along_leg",5,48),
       ("rv3_issues/1686_e_nested_let_chains_body",3,56),
       ("edition2024/if_let_chain",5,19),
       ("edition2024/if_let_chain_else_borrows",3,31),
       ("edition2024/chain_last_use_borrow_end_1279",7,15)]

for name,owner,index in names:
    a=Trial(branch_ends,name,owner,index)
    b=a.b
    ids,refs,why=a.claim
    (target,x,y),=refs
    m=a.d.marks[target]
    assert ids==(index,) and x==y==[1,1]
    earlier="When Rust matches None, "
    pair=name.startswith("edition2024/")
    selected=("When matching Some then None, " if pair else
              "When matching Some and v.len() > 1 and matching None, ")
    for style,s in enumerate(m.words):
        assert s.startswith(earlier) and s.count(selected)==1
        slot=b.by_target[target].words[style]
        check=at_edge(b,index)
        assert check(m,slot,1,1) and not check(m,slot,0,1)
        assert not check(m,[(earlier,slot[1][1])],0,1)
    a.wording(selected,earlier)
    a.wording(selected,"When matching None, ")
    a.wording(selected,"When matching Some and matching Some, ")
    if not pair:
        a.wording("v.len() > 1","v.len() > 2")
    a.wording("matching Some","matching None")
    a.wording("then None" if pair else "matching None","then Some" if pair else "matching Some")
    a.change(index,"imaginary",True)
    a.detach(0)
    ends=b.events[index]
    k=ends["at"][0]
    issue,=[i for i in b.kind["Borrow"] if b.events[i]["loan"]==ends["loan"]]
    prior,=[c for c in outcomes(b,k) if c[:2]==("variant","Some")]
    print(name,ends,issue,b.events[issue]["at"],prior,b.site(prior[4])["span"],b.site(index)["span"],m.words)
    a.reject([(b.blocks[prior[2]],"switch",[])],"lost prior decision")
    tests=a.d.hir["test"]
    a.reject([(a.d.hir,"test",[t for t in tests if t[10:12]!=tuple(b.site(prior[4])["span"])])],
             "lost HIR test of earlier binding")
summary()
