from links.svg_replays import run
cases=[]
for name,body,n,holder,place,header in (
    ("box_payload_whole_move_898",4,171,"for x","*b2","On this path"),
    ("rv3_call_holder_review",33,87,"for r","the Right part of definitely","When Rust matches Right"),
):
    cases.append((name,body,n,0,["hidden","lane","role","column","row","source",
        (header,"In the other arm"),("both paths","only one path"),("prevent","allow"),
        (holder,"for another"),(place,"unrelated")]))
run(cases)
