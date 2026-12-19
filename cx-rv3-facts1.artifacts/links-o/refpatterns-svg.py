"""Damage the pattern projection, recipient, selected edge and physical targets."""
from svg_replays import run

run([
    ("aggregate_hold_end_1941", 26, 9, 0, [
        ("data[0]", "data[1]"), ("mutable", "immutable"), "source", "destination", "row", "role", "hidden"]),
    ("aggregate_hold_end_1941", 26, 11, 1, [
        ("mutable reference", "immutable reference"), "column", "row", "role", "hidden"]),
    ("combos/enum_mixed_ref_mut_and_move_fields", 9, 5, 0, [
        ("header in", "payload in"), ("Packet arm", "Other arm"), "source", "destination", "lane", "hidden"]),
    ("match_ref_mut_guard_last_use", 3, 9, 1, [
        ("Some arm", "None arm"), ("mutable reference", "immutable reference"), "row", "lane", "column", "hidden"]),
    ("combos/list_iterative_drop_mem_replace", 12, 15, 0, [
        ("second field", "first field"), ("On each pass", "After the loop"), "source", "destination", "row"]),
    ("rv3_1957_shared_payload_swap", 24, 26, 0, [
        ("One then Some", "Some then One"), ("One part", "Empty part"), "source", "destination", "row", "hidden"]),
    ("shapes/cr_n18_nested_enum", 3, 11, 0, [
        ("Ok part", "Err part"), ("Some part", "None part"), "source", "destination", "lane", "hidden"]),
    ("shapes/cr_n18b_nested_payload_call", 4, 36, 1, [
        ("Some then Ok", "Some then Err"), ("mutable reference", "immutable reference"), "column", "lane", "hidden"]),
    ("combos/slice_pat_at_rest_mut_split", 3, 20, 0, [
        ("last 1", "last 2"), ("first 1", "first 2"), "source", "destination", "hidden", "lane", "row"]),
    ("combos/slice_pat_at_rest_mut_split", 3, 22, 0, [
        ("last element", "first element"), ("2+ elements", "1+ elements"), "source", "destination", "hidden"]),
    ("combos/slice_pat_in_loop_reborrows_mut_windows", 3, 18, 0, [
        ("starting at 1", "starting at 2"), "source", "destination", "hidden", "lane"]),
    ("nfix1_neon_p36_element_receiver", 3, 65, 0, [
        ("[1]", "[0]"), ("2 elements", "3 elements"), "lane", "source", "destination", "role", "row"]),
    ("crfix2_slice_from_end", 3, 17, 1, [
        ("2+ elements", "3+ elements"), "hidden", "role", "column", "row"]),
    ("crfix2_slice_from_end", 4, 19, 0, [
        ("element 2", "element 1"), ("from the end", "from the start"), "lane", "hidden", "source", "destination"]),
])
