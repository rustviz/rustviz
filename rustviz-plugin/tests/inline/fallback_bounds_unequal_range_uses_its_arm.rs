fn choose(b:u16) -> Scope {
    let n;
    match b {
        0..=302 => n = Scope(0),
        303..=65535 => n = Scope(1),
    }
    n
}
struct Scope(u8);
impl Drop for Scope { fn drop(&mut self) {} }
