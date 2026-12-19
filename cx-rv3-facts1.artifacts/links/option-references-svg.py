"""Edit the loss, binding, transfer arrow and resolved method segment."""
from svg_replays import run

a = "cond_holder_local_ref_1475"
b = "cond_holder_moved_1464"
c = "same_name_bindings_1400"
d = "shapes/v13b_f03_option_mut_juggle"
run([
    (a, 3, 38, 0, [("Some part of y1", "Some part of y2"), "hidden", "lane", "row"]),
    (a, 3, 39, 1, [("Some arm", "None arm"), ("mutable reference", "immutable reference"), "role", "column"]),
    (a, 3, 143, (0, [706]), [("Some part of y2", "Some part of y1"), "destination", "lane"], 706),
    (b, 3, 35, 0, [("use km as a whole", "use kc as a whole"), "column", "hidden"]),
    (b, 3, 131, 1, [("moved from", "copied from"), "row", "role"]),
    (b, 3, 224, 1, [("Some part of ki", "Some part of kc"), "hidden", "column"]),
    (c, 3, 30, 1, [("Some part of o", "Some part of p"), "lane", "row", "column"]),
    (c, 3, 31, (1, [532]), ["role", "source"], 532),
    (c, 3, 60, 0, [("Some arm", "None arm"), "row", "role"]),
    (c, 5, 76, 1, [("Some part of p", "Some part of o"), "hidden", "column"]),
    (d, 3, 58, 1, [("Some part of old", "Some part of taken"), "hidden", "role"]),
    (d, 3, 82, 0, [("Some part of taken", "Some part of old"), "lane", "row"]),
])
