// vfix14a2 NC7 (ver14 P003, probes/w/S01/p3_m105.rs): in the else branch r
// can refer to a, b or c, never t: moving t there compiles.
fn see(_: &String) {}
fn nested_lenders(a: String, b: String, c: String, t: String, outer: bool, inner: bool, change: bool) {
    let mut r = if outer {
        if inner { &a } else { &b }
    } else {
        &c
    };
    if change {
        r = &t;
        see(r);
    } else {
        let moved = t; // t is not borrowed here
        see(r);
        drop(moved);
    }
}
fn main() {}
