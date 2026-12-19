from svg_replays import run

arm = "nfix1_mixed_mut_header"
chains = "edition2024/chain_block_moves_ref_1262"
shared = "edition2024/shared_name_in_chain_969"
owners = "same_name_plain_owners_share"
loop = "loop_break_several_values"
ref = "rv3_issues/1751_ref_moved_one_arm_read_other"
loss = ("You can’t use", "You can use", "Unusable", "Usable")
later = ("until you assign", "after you assign", "until reassigned", "after reassignment")
leg = ("When c is true", "In the else branch")
path = ("Some", "None")
mutable = ("mutable reference", "immutable reference")
run([
    ("arrow_heads_1316", 13, 5, 2, [("L35", "L34"), ("0 arm", "1 arm"), "row"]),
    ("loop_break_join_1296", 6, 9, 2, [("d is true", "d is false"), ("L51", "L50"), "role"]),
    (loop, 3, 10, 0, [leg, loss, "lane"]),
    (loop, 3, 10, 1, [leg, ("from a", "from b"), "source"]),
    (loop, 3, 10, 2, [leg, ("moving a", "moving b", "move a", "move b"), "hidden"]),
    (loop, 3, 12, 2, [("L13", "L12"), ("moving b", "moving a", "move b", "move a"), "column"]),
    (arm, 3, 18, 0, [path, ("label₂", "label"), loss]),
    (arm, 3, 24, 1, [("None", "Some"), ("label₂", "label"), "destination"]),
    (arm, 3, 25, 2, [("L15", "L14"), ("label₂", "label"), "lane"]),
    (arm, 3, 25, 0, [later, loss]),
    ("p4_owner_segments", 8, 18, 2, [mutable, ("L22", "L21"), "lane"]),
    (ref, 3, 18, 0, [leg, loss, later]),
    (ref, 3, 19, 1, [("r20 to next20", "next20 to r20"), "source"]),
    (owners, 13, 1, 2, [("moved from x", "moved from z"), "row"]),
    (owners, 13, 7, 1, [("x to y", "y to x"), "destination"]),
    (chains, 4, 12, 0, [loss, path, "lane"]),
    (chains, 4, 13, 1, [path, ("r to wr", "wr to r"), "source"]),
    (chains, 5, 13, 2, [path, mutable, "column"]),
    ("edition2024/chain_multiline_split_1291", 11, 12, 0, [loss, path, "hidden"]),
    (shared, 3, 6, 2, [path, ("moved from s", "moved from t"), "column"]),
    (shared, 3, 37, 0, [loss, path, "lane"]),
    (shared, 4, 70, 1, [("b to w", "a to w"), "role"]),
])
