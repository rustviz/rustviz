from svg_replays import run

run([
    ("bkfix3_review", 17, 8, 0,
     [("captured names", "captured values"), ("Inside the closure", "Outside the closure"),
      "hidden", "lane", "row", "role", "column"]),
    ("closure_borrow_mut", 4, 0, 0, [("push_str", "push")]),
    ("borrow_wording_review_1909", 42, 1, 0, [("set", "get")]),
    ("closure_capture_through_ref", 4, 6, 0, [("captured *r", "captured r")]),
    ("closure_capture_drops_1148", 6, 2, 0, [("value behind the captured r", "captured *r")]),
    ("boxed_closure_borrow_1104", 19, 5, 0, [("captured *r", "captured r")]),
    ("closure_value_not_resource", 10, 2, 0, [("push(2)", "push(3)")]),
    ("combos/closure_captures_whole_array_even_when_indexing_one", 4, 2, 0,
     [("captured *first", "captured *second")]),
])
