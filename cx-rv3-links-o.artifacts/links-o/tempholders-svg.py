"""Remove or misattribute temporary loan statements in the physical SVG."""
from svg_replays import run

wrong = ("mutable", "shared")
end = (" ends", " continues")
leave = ("created for", "created against")
point = ("temporary value", "temporary array")
call = ("String::from", "String::new")
field = ("first field", "second field")
pair = "rv3_temporary_places"
maker = "let_ref_temporary_value"
app = "borrow_nodrop_referent"
loop = "combos/extended_temp_mut_borrow_in_loop_recreated_each_iter"
arm = "combos/enum_temp_extension_vs_match_scrutinee"
run([
    (app, 5, 17, 0, [point, wrong, "hidden", "row", "column", "lane", "role"]),
    (app, 5, 19, 0, [end, point, "lane", "hidden"]),
    (app, 5, 23, 0, [end, call, "row", "column"]),
    ("known_bugs/1131_mut_ref_to_temp_ref", 3, 46, 0, [("reference to x", "reference to y"), end, "role", "hidden"]),
    ("mut_ref_to_shared_temp_1131", 7, 4, 0, [("reference to x", "reference to y"), wrong, "column", "row"]),
    (maker, 8, 6, 2, [("make", "take"), "destination", "row", "hidden"]),
    (maker, 8, 95, 0, [("push", "len"), end, "lane", "role"]),
    (maker, 8, 11, 0, [("field name", "field other"), ("make_p", "make_s"), "column", "row", "role"]),
    (maker, 8, 77, 2, [wrong, "column", "role", "lane"]),
    (pair, 10, 15, 0, [field, leave, ("a is true", "a is false"), "hidden", "row"]),
    (pair, 10, 22, 0, [("a is false and ", ""), ("b is true", "b is false"), "lane", "column"]),
    (loop, 8, 25, 0, [point, ("On each pass, ", ""), "row", "role"]),
    (loop, 8, 42, 0, [end, ("On each pass, ", ""), "lane", "hidden"]),
    (arm, 9, 8, 0, [("Empty arm", "Text arm"), end, "row", "column"]),
    (arm, 9, 25, 0, [("Text arm", "Empty arm"), ("len", "push"), "role", "hidden"]),
    ("combos/temp_ext_tuple_field_extends_whole_tuple", 9, 11, 0, [field, end, "column", "lane"]),
    ("combos/temp_ext_survives_shadowing_of_ref", 9, 19, 0, [("r₂", "r"), leave, "column", "hidden"]),
])
