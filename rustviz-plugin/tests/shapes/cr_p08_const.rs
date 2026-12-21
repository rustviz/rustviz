// shape: misc: a const fn in an array length, a static and a string literal.
// Found by crtri (probes/src/p08_const.rs); class CR29.
const N: usize = 2;
const fn twice(x: usize) -> usize { x * 2 }
static GREETING: &str = "hi";
fn main() {
    let a = [0u8; twice(N)];
    let g = GREETING;
    let s: &'static str = "lit";
    println!("{:?} {} {}", a, g, s);
}
