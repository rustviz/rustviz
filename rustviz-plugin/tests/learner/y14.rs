fn bump(s: &mut String, k: bool) -> usize {
    let r = &mut *s;
    if k {
        r.push('a');
        return 0;
    }
    s.push('b');
    s.len()
}
fn main() {
    let mut s = String::new();
    println!("{} {}", bump(&mut s, true), bump(&mut s, false));
}
