from links.svg_replays import run

edits=[
    ("reborrows a mutably","reborrows b mutably","reborrow of a.","reborrow of b."),
    ("then borrows b immutably","then borrows a immutably","borrows b immutably","borrows a immutably"),
    ("before q changes","after q changes","After q changes","Before q changes"),
    ("the old reference in q","the new reference in q"),
    ("the new reference in q","the old reference in q"),
    ("reborrow’s lifetime continues","reborrow’s lifetime ends"),
    ("from *q","from *z"),
    "hidden","column","row","lane","role"
]
run([("known_bugs/1621_two_phase_reborrow",4,98,0,edits),
     ("nrfix2_twophase_repoint",7,21,0,edits)])
