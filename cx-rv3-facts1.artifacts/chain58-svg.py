"""Alter the distinguishing terms in real SVG. Keep the other end intact."""
from links.svg_replays import run

cases=[(f,b,i,0,[("When matching Some and v.len() &amp;gt; 1 and matching None","When Rust matches None"),
               ("matching Some","matching None"),("matching None","matching Some"),
               ("v.len() &amp;gt; 1","v.len() &amp;gt; 2"),"row","role","lane","column","hidden"]) for f,b,i in (
     ("geometry_1907/rv3_1907_1127_30_arrow_along_leg",5,49),
     ("geometry_1907/rv3_1907_1127_42_arrow_along_leg",5,48),
     ("rv3_issues/1686_e_nested_let_chains_body",3,56))]
cases.extend((f,b,i,0,[("When matching Some then None","When Rust matches None"),
               ("matching Some","matching None"),("then None","then Some"),
               "row","role","lane","column","hidden"]) for f,b,i in (
     ("edition2024/if_let_chain",5,19),
     ("edition2024/if_let_chain_else_borrows",3,31),
     ("edition2024/chain_last_use_borrow_end_1279",7,15)))
run(cases)
