// Several alternatives send the very same element to the same binding.
// "x gets a String." Each element can supply x or y. Different
// possible sources have separate reasons even on the same two dots.
#![allow(unreachable_patterns)]
fn main() {
    let a = [String::from("a"), String::from("b")];
    match a {
        [x | x, y | y] | [y | y, x | x] if !x.is_empty() => drop((x, y)),
        _ => (),
    }
}
