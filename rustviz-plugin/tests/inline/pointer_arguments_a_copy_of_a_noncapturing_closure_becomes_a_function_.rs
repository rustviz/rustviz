static BASE: usize = 10;
const STEP: usize = 2;
fn apply_ptr(f: fn(usize) -> usize, x: usize) -> usize { f(x) }
fn main() {
    let c = |x| x + BASE + STEP;
    let _ = apply_ptr(c, 5);
}
