"""The independent reader must reject an edit at the physical target."""
from svg_edits import change,run,rb,B
rb.args.combos=B.parent/"dirs/task/ref/combos/programs"
rb.args.generated=B/'generated'
issue="loan end by origin"
f="known_bugs/1686_nested_chain"
for mark,variant,other in [("v@L7:dot:static_reacquire+static_lend","Some","None"),
                           ("v@L7:dot:static_reacquire","None","Some")]:
    change(f,mark,issue,"first returns","last returns")
    change(f,mark,issue,"last returns","first returns")
    change(f,mark,issue,"first returns "+variant,"first returns "+other)
    change(f,mark,issue,"last returns "+variant,"last returns "+other)
change(f,"x2>v@L7:arrow:static_die",issue,"first returns","last returns")
change(f,"y2>v@L7:arrow:static_die",issue,"last returns Some","last returns None")
g="combos/option_box_or_pat_with_guard_on_pair"
mark="pair.0@L5:dot:static_reacquire+move"
for old,new in [
    ("for a ends","for b ends"),("pair.0 for a ends","pair.1 for a ends"),
    ("both tests match Some","both tests match None"),("on both paths","on one path")]:
    change(g,mark,issue,old,new)
change(g,"pair.1@L4:dot:static_reacquire+move+branch_join",issue,"for b ends","for a ends")
run()
