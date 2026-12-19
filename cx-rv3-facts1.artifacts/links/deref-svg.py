from svg_replays import run

run([
    ("box_deref_reborrow_holders", 7, 12, 0, [("to str.", "to usize."), ("Deref on s", "Deref on b"),
                                               "hidden", "row", "lane", "column", "role"]),
    ("aggregate_operand_loans_1657", 25, 5, 1, [("Deref on *s", "Deref on s")]),
    ("branch_destructure_lenders_1405", 6, 22, 0, [("c is true", "c is false")]),
    ("assign_field_of_method_result", 5, 12, 0, [("last_mut", "first_mut"), "hidden", "row", "lane"], 9),
    ("rv3_issues/1686_e_nested_let_chains_body", 3, 42, (0, [44]),
     [("v.len() &amp;gt; 1", "v.len() &amp;gt; 2")], 61),
    ("lifetime_inside_arg_1084", 5, 9, (0, [235]), [("*names", "names")], 235),
    ("alias_d_later", 9, 21, (0, [39]), [("c in two", "e in two"), ("d in two", "c in two")], 39),
    ("alias_d_later", 9, 48, (0, [39]), [("d in two", "e in two")], 39),
    ("edition2024/chain_assigns_ref_lenders_1068", 6, 53, (0, [408]), [("x in longest", "y in longest")], 408),
    ("combos/disjoint_fields_through_nested_box_vs_custom_deref", 20, 23, (0, [50]),
     [("reached through *rb", "reached through *ra")], 50),
])
