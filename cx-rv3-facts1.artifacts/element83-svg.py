"""Only for the confirmed two-carrier interpretation of the conditional replacement.

The value and the destruction are on a dot. The intermediate call
must reach the same pointer with its independently matching branch.
Mutate one carrier at a time.
"""
from links.svg_replays import run

arm = 'element_write_in_arm'
arms = 'known_bugs/1642_projected_branch_writes'
other = 'known_bugs/1686_pattern_else_lender'
source = ('String::from', 'String::new')
move = ('moved', 'copied')
switch = ('c is true', 'c is false')
scope = ('When c is true, ', '')
cause = ('old element', 'new element')
which = ('[0]', '[1]')

run([
    (arm, 3, 91, 3, [switch, scope, source, which, cause, 'lane', 'hidden']),
    (arm, 3, 138, 3, [switch, scope, source, which, cause, 'row', 'column']),
    (arm, 3, 311, 3, [("else branch", "then branch"), source, ("[1]", "[0]"), "no-lane"]),
    (arms, 5, 261, 3, [("Some arm", "None arm"), move, ("from value", "from values"), which, "column"]),
    (arms, 5, 129, 3, [("matches None", "matches Some"), source, which, "row"]),
    (other, 3, 64, 3, [("matches None", "matches Some"), move, ("from s", "from v"), which, "role"]),
    # These changes affect only the call.
    (arm, 3, 301, 4, [switch, scope, which, "column", "hidden"]),
    (arms, 5, 108, 4, [("Some arm", "None arm"), which, "row", "role"]),
    (other, 3, 101, 4, [("matches None", "matches Some"), which, "column", "hidden"]),
])

