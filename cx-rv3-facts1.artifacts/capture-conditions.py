"""A precisely named Boolean must be the switch operand even for a
non-capture operation like returning the result of a constructor."""
from observe_case import Trial, summary
from rv3_returns import returns
from links.svg_replays import run

file = "rv3_closure_call_results"
edits = []
for body in (20, 24, 26):
    a = Trial(returns, file, body, 8)
    a.wording("the captured ok", "the captured s", 0)
    a.wording("is true", "is false", 0)
    a.change(6,"place",dict(local=1, projection=[dict(field=0)]))
    a.change(6,"copy_type",False)
    a.change(7,"ordinal",1)
    a.change(7,"op","Call")
    a.change(5,"type","usize")
    a.reject([(a.b.v[1],"names",[])], "field name")
    a.reject([(a.b.blocks[1],"switch",[["0",2]])], "wrong leg")
    a.reject([(a.b.blocks[1],"tested",dict(local=1,projection=[]))], "other test")
    a.detach(0)
    edits.append((file, body, 8, 0, [("the captured ok","the captured s"),
                                      ("is true", "is false"), "hidden", "row"]))
summary()
run(edits)
