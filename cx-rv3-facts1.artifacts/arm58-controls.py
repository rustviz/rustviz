"""Changing only the path to a locative must lose credit for the
same operation. A verified earlier departure can carry a location."""
from observe_case import Trial,summary,replace
from rv3_inventory import loc
def prove(b):
    b.prove()

for name,owner,index,term,tag,wrong in [
    ("diverging_call_arm",4,63,"0 matches","0","1 matches"),
    ("exit_arm_local_return",3,49,"Rust matches None","None","Rust matches Some"),
    ("if_let_scrutinee_move",3,25,"Rust matches None","None","Rust matches Some"),
]:
    x=Trial(prove,name,owner,index)
    x.wording("When "+term+", ","In the "+tag+" arm, ")
    x.wording("When "+term+", ","When "+wrong+", ")
    x.wording("When "+term+", ","On this path, ")
    x.detach(0)

x=Trial(prove,"else_if_chain_diverges",5,17)
x.wording("In the _ arm, ","In the 0 arm, ")
x.wording("In the _ arm, ","When n == 0, ")
x.detach(0)
summary()
