"""Exercise the exact two differences from the workers' older publications."""
from links.svg_replays import run

run([
    ("shadow_match_arm",3,42,0,[("for n","for m"),("Some part of opt","Some part of other"),"column","row","role","lane","hidden"]),
    ("shadow_match_arm",3,42,1,[(" ends"," starts")]),
    ("shadow_match_arm",3,42,2,[("false","true"),(" ends"," starts"),"column","row","role","lane","hidden"]),
    ("vfix5_chain_operand_conditions",22,26,0,[("check","wrong"),(" ends"," starts"),"column","row","lane","role","hidden"])
])
