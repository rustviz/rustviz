"""Change path, columns and geometry in the actual SVG, run the viewer again."""
from links.svg_replays import run

trials=[]
for name,owner,index,term,tag,wrong in [
    ("diverging_call_arm",4,63,"0 matches","0","1 matches"),
    ("exit_arm_local_return",3,49,"Rust matches None","None","Rust matches Some"),
    ("if_let_scrutinee_move",3,25,"Rust matches None","None","Rust matches Some"),
]:
    lead="When "+term
    trials.append((name,owner,index,0,[(lead,"In the "+tag+" arm"),
        (lead,"When "+wrong),(lead,"On this path"),"column","role","row","lane","hidden"]))
trials.append(("else_if_chain_diverges",5,17,0,[("In the _ arm","In the 0 arm"),
                                               ("In the _ arm","When n == 0"),
                                               "column","row","lane","hidden"]))
run(trials)
