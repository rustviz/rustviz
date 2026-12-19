"""Mutate to the real sibling as well as the original imaginary one."""
from observe_case import Trial,summary
from links.svg_replays import run
def prove(b):
    b.prove()
f="combos/btree_prune_one_child_drop_flag"
a=Trial(prove,f,16,22)
a.wording("When Rust matches Split","When Rust matches Leaf")
summary()
run([(f,16,22,0,[("When Rust matches Split","When Rust matches Leaf")])])
