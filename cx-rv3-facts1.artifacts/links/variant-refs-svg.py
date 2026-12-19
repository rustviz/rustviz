"""The correct parent, slot, giving branch, endpoint and binding row."""
from svg_replays import run

a = 'aggregate_reborrow_1657'
b = 'arm_binding_value_1327'
c = 'cond_holder_moved_1464'
d = 'ctor_cond_assign_holder_1470'
e = 'ctor_cond_holder_1457'
f = 'ctor_cond_ref_value_1472'
g = 'holder_tuple_literal_1459'
h = 'holds_all_literal_arg'
i = 'known_bugs/1662_arm_loan_kinds'
j = 'known_bugs/1823_shared_ref_of_mut_kinds'
k = 'known_bugs/1823_shared_ref_of_mut_siblings'
m = 'rv3_issues/1823_branch_mixed_kinds'
n = 'tuple_elem_holder_1454'
run([
    (a, 8, 14, 1, [('first of the Some', 'second of the Some'), 'hidden', 'row']),
    (a, 8, 17, 3, [('*s', 's'), 'lane', 'role']),
    (b, 9, 14, 1, [('Some payload of the Some', 'Some'), 'column']),
    (c, 3, 123, 0, [('When c is true', 'When c is false'), 'hidden', 'lane']),
    (c, 3, 123, 3, [('L23', 'L22'), ('m2', 'm1'), 'row']),
    (d, 10, 26, 3, [('In the else branch', 'On this path'), 'role']),
    (d, 11, 78, 4, [('w.n', 'w.o'), 'column', 'row']),
    (d, 11, 75, 1, [('w.o', 'w.n'), 'hidden', 'column']),
    (d, 12, 29, 3, [('x.o', 'x.n'), 'row', 'lane']),
    (e, 3, 18, 1, [('Some payload of k', 'Some payload of q'), 'role', 'hidden']),
    (f, 4, 15, 1, [('copy of r0', 'copy of s2'), 'column', 'lane']),
    (g, 5, 73, 1, [('Ok payload', 'Err payload'), ('first field', 'second field'), 'hidden']),
    (g, 5, 79, 3, [('second field', 'first field'), 'column', 'role']),
    (h, 3, 19, 3, [('Element 1', 'Element 0', 'element 1', 'element 0'), 'lane', 'row']),
    (i, 6, 25, 1, [('L34', 'L33'), 'hidden', 'row']),
    (j, 8, 13, 1, [('copy of rd', 'copy of e'), 'role']),
    (k, 19, 31, 3, [('In the else branch', 'On this path'), 'column']),
    (m, 3, 25, 3, [('Some payload', 'None payload'), 'row', 'lane']),
    (n, 3, 23, 1, [('u.0', 'u.1'), 'role', 'hidden']),
    (n, 3, 29, 4, [('u.1', 'u.0'), 'lane', 'column']),
])
