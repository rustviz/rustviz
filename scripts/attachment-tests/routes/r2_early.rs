fn go(i: i32) -> usize {
    let s = String::from("x");
    match i {
        1 => return 7,
        2 => return 4,
        _ => s.len()
    }
}
fn main() { let _ = go(3); }
