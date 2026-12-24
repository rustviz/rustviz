// The first element has left a even when the second returns early.
// "a moves to bag" on completion. The early return drops the first
// element, not bag. No array inside the macro is a written variable.
fn collect(early: bool) -> Option<Vec<String>> {
    let a = String::new();
    let bag = vec![a, if early { return None } else { String::new() }];
    Some(bag)
}
fn main() {}
