"""Corrupt the success sequence between launch and failure on the real mark."""
from links.svg_replays import run
cases=[]
for i,outer in [(4,"take"),(36,"put"),(69,"eat")]:
    dest="_b in "+outer
    cases.append(("call_arg_before_try_1195",10,i,0,[
        (dest,"_a in "+outer),(dest,"_b in other"),
        ("value extracted","copy extracted","success payload","error payload"),
        ("old location empty","old location full","Old location empty","Old location full"),
        ("prepared success","prepared error","success value goes","error value goes"),
        ("this moves the success","Other event. This moves the success",
         "move the success","Other event. Move the success"),
    ]))
run(cases)
