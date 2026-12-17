fn f(k: u8) -> usize {
    let s = String::from("a");
    let n = match k {
        0 => return s.len(),
        1 => 1,
        _ => { drop(s); return 2; }
    };
    n + s.len()
}
fn main() { f(1); }
