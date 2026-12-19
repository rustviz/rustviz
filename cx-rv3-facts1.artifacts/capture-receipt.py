"""Break the argument link independently of the truth checks."""
from observe_case import Trial, replace, summary
from rv3_closure_moves import captured_arguments


def exercise(name, body, index, actor, recipient):
    trial = Trial(captured_arguments, name, body, index)
    (i, j, k), (cite,), _ = trial.claim
    assert index == i
    trial.detach(0)
    m = trial.d.marks[cite[0]]
    for prop, value in [("role", "call"), ("end", 3000), ("endpoints", ("wrong", None))]:
        trial.reject([(trial.d.marks, cite[0], replace(m, **{prop:value}))], prop)
    trial.wording("Inside the closure, ", "Outside the closure, ", 0)
    trial.wording("the captured "+actor+" to", "the captured another to", 0)
    trial.wording("to "+recipient+".", "to another.", 0)
    trial.wording("to "+recipient+".", "to "+recipient+". "+m.words[0], 0)
    trial.change(i,"copy_type",not trial.b.events[i]["copy_type"])
    trial.change(j,"constant",True)
    trial.change(k,"ordinal",0)
    trial.change(k,"move_out",[])
    trial.reject([(trial.b.v[1],"names",[])],"owner")
    trial.reject([(trial.d.tokens, m.handle, set())],"declaration")
    return trial


exercise("clos1_capture_events", 5, 8, "v", "drop")
exercise("closure_arg_move_captures", 11, 2, "s", "drop")
exercise("closure_whole_struct_capture", 8, 2, "p", "x in show")
exercise("shapes/v13_s45_closure_returns_local", 4, 7, "seed", "push")
exercise("shadow_closure_fate", 4, 2, "u₂", "drop")
summary()
