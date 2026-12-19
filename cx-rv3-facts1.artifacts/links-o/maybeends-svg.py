"""Challenge possibility, placement and lender identity independently by style."""
from svg_replays import run

local = "cond_holder_local_ref_1475"
moved = "cond_holder_moved_1464"
guard = ("matches None", "matches Some")
predict = ("When Rust matches None", "This reaches None at runtime")
arm = ("In the None arm", "In the Some arm")
actual = ("possible ", "definite ")
hold = ("created for r", "created for q")
end = ("stops tracking", "continues to track", "ends.", "continues.")
other = ("of s1", "of s2")
run([
    (local, 3, 34, 0, [guard, end, hold, other, actual, "row", "lane", "column", "role", "hidden"]),
    (local, 3, 140, 0, [predict, hold, actual, "lane", "row"]),
    (local, 3, 240, 0, [arm, hold, actual, "lane", "column", "row"]),
    (local, 4, 28, 0, [guard, ("immutable", "mutable"), actual, "role", "lane"]),
    (moved, 3, 31, 0, [end, ("of m2", "of m1"), guard, actual, "hidden", "lane"]),
    ("assign_branch_reborrow_holder_1482", 4, 27, 0, [("r2", "r1"), end, guard, "column", "row"]),
    ("branch_holder_lenders_1404", 9, 238, 0, [arm, actual, "row", "lane", "role"]),
    ("holder_return_clear_of_leg_1476", 6, 100, 0, [arm, end, actual, "column", "hidden"]),
    ("ctor_cond_holder_1457", 3, 89, 0, [guard, predict, actual, "lane", "row"]),
])
