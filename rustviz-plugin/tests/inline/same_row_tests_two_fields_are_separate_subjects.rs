pub struct Pair { pub y: Option<u32>, pub x: Option<String> }
pub fn check(p: Pair) {
    if let Some(b) = p.y && let Some(a) = &p.x {
        println!("{b}: {a}");
    }
}
