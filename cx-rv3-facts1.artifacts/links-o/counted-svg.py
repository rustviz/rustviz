"""Real SVG edits for counted loan ends (PYTHONPATH=$A:$A/links:$O/links-o)."""
from svg_replays import run

run([
    ("borrow_through_aggregate_1340", 52, 455, 0, [("borrow of s8", "borrow of s7"), "hidden", "column", "row", "role", "lane"]),
    ("borrow_through_aggregate_1340", 52, 457, 0, [("immutable borrow of s8 ends here. The immutable borrow of s8 ends here. The",
                                                     "immutable borrow of s8 ends here. The",
                                                     "immutable borrow of s8 ends. The immutable borrow of s8 ends. The",
                                                     "immutable borrow of s8 ends. The")]),
    ("alias_d_other", 5, 99, 0, [("The immutable borrow of b ends when eq returns.", "",
                                  "The immutable borrow of b ends on return from eq.", ""), "row"]),
    ("alias_d_later", 9, 117, 0, [("immutable borrow of s", "mutable borrow of s")]),
])
