// vfix14a2 NC5 (ver14 P051, probes/w/S06/p051_run.rs): the break's value is a
// or b by the test inside it; this Drop-printing run shows n holds a when d
// is true and b (with a dropped) when d is false.
struct D(&'static str);
impl Drop for D { fn drop(&mut self) { println!("  drop {}", self.0); } }
fn g(c: bool, d: bool) -> &'static str {
    let n = 'outer: loop {
        let a = D("a");
        let b = D("b");
        if c { break 'outer if d { a } else { b }; }
    };
    println!("  n holds {}", n.0);
    n.0
}
fn main() { println!("d=true:"); g(true, true); println!("d=false:"); g(true, false); }
