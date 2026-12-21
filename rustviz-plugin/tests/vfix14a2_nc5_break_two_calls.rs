// vfix14a2 NC5 (ver14 P070, probes/w/S09/p070_break.rs): three breaks on one
// row; only the one that ran gives w its value (n=1 prints "w = one" and
// drops a).
struct S(&'static str);
impl Drop for S { fn drop(&mut self) { println!("drop {}", self.0); } }
fn break_two_calls(n: usize, a: S) {
    let w = loop {
        match n { 0 => break a, 1 => break S("one"), _ => break S("many") }
    };
    println!("w = {}", w.0);
}
fn main() {
    for n in 0..3 { println!("n={n}"); break_two_calls(n, S("a")); }
}
