fn choose(b:u8) -> Scope {
    let n;
    match b {
        0..=127 => n = Scope(0),
        128..=255 => n = Scope(1),
    }
    n
}
struct Scope(u8);
impl Drop for Scope { fn drop(&mut self) {} }
